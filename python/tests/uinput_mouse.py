"""Local, optional test helper: a virtual mouse through the kernel's user-level input device.

CFA4-CONTROL-SURFACE-GESTURE-001 MG7 plan 3.11 and 9.7 (decisions 6/13, 6/24; owner decision
D12). The product never uses this (GDR-23; guard: crates/surface/tests/product_source_has_no_uinput.rs);
only tests under python/tests/ do. Standard library only (fcntl, struct, os).

The ioctl numbers and structure layouts are the Linux v6.12 uapi values for x86_64 (plan 9.7,
checked with gcc against the v6.12 headers). Every failure raises ``UinputUnavailable`` so
the caller can skip the test instead of failing it.
"""

from __future__ import annotations

import fcntl
import os
import platform
import struct
import time

UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502
UI_DEV_SETUP = 0x405C5503
UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_SET_RELBIT = 0x40045566
UI_GET_VERSION = 0x8004552D
UI_GET_SYSNAME_64 = 0x8040552C

UINPUT_VERSION = 5
UINPUT_MAX_NAME_SIZE = 80
EV_SYN, EV_KEY, EV_REL = 0, 1, 2
SYN_REPORT = 0
REL_X, REL_Y, REL_WHEEL = 0, 1, 8
BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE = 0x110, 0x111, 0x112, 0x113
BTN_EXTRA, BTN_FORWARD, BTN_BACK, BTN_TASK = 0x114, 0x115, 0x116, 0x117
BTN_TRIGGER_HAPPY1 = 0x2C0
BUS_VIRTUAL = 6

TEST_ID = (BUS_VIRTUAL, 0xCFA4, 0x0001, 1)  # a test value only, not an allocated id
TEST_NAME = b"cfa4-uinput-test-mouse"
SETUP_FORMAT = "<HHHH80sI"  # struct uinput_setup, 92 bytes
EVENT_FORMAT = "<qqHHi"  # struct input_event, 24 bytes
KEYS = tuple(range(BTN_LEFT, BTN_TASK + 1)) + (BTN_TRIGGER_HAPPY1,)

assert struct.calcsize(SETUP_FORMAT) == 92 and (UI_DEV_SETUP >> 16) & 0x3FFF == 92
assert struct.calcsize(EVENT_FORMAT) == 24


class UinputUnavailable(RuntimeError):
    """The virtual mouse cannot be made here (no node, no write access, other architecture)."""


class UinputMouse:
    """The virtual mouse of plan 9.7, in the decision 6/24 order; use it as a context manager."""

    def __init__(self, dev: str = "/dev/uinput", wait_s: float = 2.0) -> None:
        self.dev, self.wait_s = dev, wait_s
        self.fd: int | None = None
        self.sysname = ""
        self.event_node = ""

    def __enter__(self) -> UinputMouse:
        if platform.machine() != "x86_64":
            raise UinputUnavailable(f"the ioctl values are for x86_64, not {platform.machine()} (plan 9.7)")
        try:
            self.fd = os.open(self.dev, os.O_WRONLY | os.O_NONBLOCK)  # (1)
        except OSError as e:
            raise UinputUnavailable(f"cannot open {self.dev}: {e}") from e
        try:
            version = struct.unpack("<I", fcntl.ioctl(self.fd, UI_GET_VERSION, b"\0" * 4))[0]  # (2)
            if version < UINPUT_VERSION:
                raise UinputUnavailable(f"uinput version {version} < {UINPUT_VERSION}")
            for ev in (EV_KEY, EV_REL):  # (3)
                fcntl.ioctl(self.fd, UI_SET_EVBIT, ev)
            for key in KEYS:  # (4)
                fcntl.ioctl(self.fd, UI_SET_KEYBIT, key)
            for rel in (REL_X, REL_Y, REL_WHEEL):
                fcntl.ioctl(self.fd, UI_SET_RELBIT, rel)
            fcntl.ioctl(self.fd, UI_DEV_SETUP, struct.pack(SETUP_FORMAT, *TEST_ID, TEST_NAME, 0))  # (5)
            fcntl.ioctl(self.fd, UI_DEV_CREATE)  # (6)
            raw = fcntl.ioctl(self.fd, UI_GET_SYSNAME_64, b"\0" * 64)  # (7)
            self.sysname = raw.split(b"\0", 1)[0].decode()
            self.event_node = self._wait_for_node()
        except UinputUnavailable:
            self.close()
            raise
        except OSError as e:
            self.close()
            raise UinputUnavailable(f"uinput ioctl failed: {e}") from e
        return self

    def _wait_for_node(self) -> str:
        sys_dir = f"/sys/devices/virtual/input/{self.sysname}"
        deadline = time.monotonic() + self.wait_s
        while time.monotonic() < deadline:
            try:
                events = sorted(n for n in os.listdir(sys_dir) if n.startswith("event"))
            except OSError:
                events = []
            for name in events:
                node = f"/dev/input/{name}"
                if os.access(node, os.R_OK):
                    return node
            time.sleep(0.05)
        raise UinputUnavailable(f"no readable /dev/input node for {sys_dir} within {self.wait_s} s (udev, permissions)")

    def _write(self, type_: int, code: int, value: int) -> None:
        assert self.fd is not None
        os.write(self.fd, struct.pack(EVENT_FORMAT, 0, 0, type_, code, value))

    def button(self, code: int, down: bool) -> None:
        """One button change and its report (step 8)."""
        self._write(EV_KEY, code, 1 if down else 0)
        self._write(EV_SYN, SYN_REPORT, 0)

    def click(self, code: int, hold_s: float = 0.02) -> None:
        self.button(code, True)
        time.sleep(hold_s)
        self.button(code, False)

    def close(self) -> None:
        if self.fd is not None:  # (9)
            try:
                fcntl.ioctl(self.fd, UI_DEV_DESTROY)
            except OSError:
                pass
            os.close(self.fd)
            self.fd = None

    def __exit__(self, *exc: object) -> None:
        self.close()
