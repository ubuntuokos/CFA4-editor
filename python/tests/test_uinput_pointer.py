"""CFA4-CONTROL-SURFACE-GESTURE-001 MG7 E8: the local, optional virtual-mouse test (plan 3.11,
9.7, chapter 5 P12; decisions 6/13, 6/24; owner decision D12).

The end-to-end test runs only with ``CFA4_UINPUT=1`` and a writable ``/dev/uinput`` (István's
machine); everywhere else, the box and GitHub CI included, it is skipped, never failed. It makes
the virtual mouse, then runs the ignored Rust test ``uinput_reader`` of ``cfa4-surface``, which
reads the node with the product's L5 reader (``CFA4_UINPUT_NODE``), and presses buttons once the
reader says it is ready.

The ioctl numbers are checked against the ``asm-generic/ioctl.h`` encoding on every run.
"""

from __future__ import annotations

import os
import struct
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import uinput_mouse as um  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def _ioc(direction: int, type_: str, nr: int, size: int) -> int:
    return direction << 30 | size << 16 | ord(type_) << 8 | nr


def test_the_ioctl_numbers_and_layouts_follow_the_v6_12_encoding() -> None:
    """Plan 9.7: the numbers the helper uses are the asm-generic encoding of uinput.h."""
    none, write, read = 0, 1, 2
    assert um.UI_DEV_CREATE == _ioc(none, "U", 1, 0)
    assert um.UI_DEV_DESTROY == _ioc(none, "U", 2, 0)
    assert um.UI_DEV_SETUP == _ioc(write, "U", 3, struct.calcsize(um.SETUP_FORMAT))
    assert um.UI_SET_EVBIT == _ioc(write, "U", 100, 4)
    assert um.UI_SET_KEYBIT == _ioc(write, "U", 101, 4)
    assert um.UI_SET_RELBIT == _ioc(write, "U", 102, 4)
    assert um.UI_GET_VERSION == _ioc(read, "U", 45, 4)
    assert um.UI_GET_SYSNAME_64 == _ioc(read, "U", 44, 64)
    assert struct.calcsize(um.SETUP_FORMAT) == 92 and struct.calcsize(um.EVENT_FORMAT) == 24
    assert len(um.TEST_NAME) < um.UINPUT_MAX_NAME_SIZE
    assert um.BTN_TRIGGER_HAPPY1 > 0x120 and um.BTN_TRIGGER_HAPPY1 in um.KEYS


@pytest.mark.skipif(os.environ.get("CFA4_UINPUT") != "1", reason="local, optional: set CFA4_UINPUT=1 (MG7 P12, D12)")
def test_the_l5_reader_reads_a_virtual_mouse() -> None:
    """P12: the L5 reader sees the virtual mouse's presses with their codes, the >0x120 one too."""
    if not os.access("/dev/uinput", os.W_OK):
        pytest.skip("/dev/uinput is missing or not writable (P12: ls -l /dev/uinput)")
    build = subprocess.run(
        ["cargo", "test", "-p", "cfa4-surface", "--test", "uinput_reader", "--no-run"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    assert build.returncode == 0, build.stderr[-4000:]
    try:
        mouse = um.UinputMouse().__enter__()
    except um.UinputUnavailable as e:
        pytest.skip(str(e))
    try:
        env = dict(os.environ, CFA4_UINPUT_NODE=mouse.event_node)
        proc = subprocess.Popen(
            ["cargo", "test", "-q", "-p", "cfa4-surface", "--test", "uinput_reader", "--", "--ignored", "--nocapture"],
            cwd=ROOT,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        lines: list[str] = []
        assert proc.stdout is not None
        for line in proc.stdout:
            lines.append(line)
            if "CFA4_UINPUT_READY" in line:
                break
        for code in (um.BTN_LEFT, um.BTN_SIDE, um.BTN_TRIGGER_HAPPY1):
            mouse.click(code)
        out, _ = proc.communicate(timeout=60)
        lines.append(out)
        text = "".join(lines)
        if "CFA4_UINPUT_SKIP" in text:
            pytest.skip(text[-2000:])
        assert proc.returncode == 0, text[-4000:]
        assert "CFA4_UINPUT_OK" in text, text[-4000:]
    finally:
        mouse.close()
