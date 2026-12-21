"""The Export window's password row (CFA4-NYILT-TITKOSITAS-001 E1b, Qt6 part): the password stays out of
``params()`` and the control channel, reaches the engine only through a private file that is removed
afterwards, and the row is off for the formats that write a set of files."""

from __future__ import annotations

import os
import stat
from collections.abc import Iterator

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
from cfa4_qt import control
from cfa4_qt.panels.export_encryption import EncryptionRows, wipe
from PySide6 import QtWidgets

HOSTS: list[QtWidgets.QWidget] = []  # keep the parents alive


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])  # type: ignore[misc]


def rows(app: QtWidgets.QApplication) -> EncryptionRows:
    host = QtWidgets.QWidget()
    HOSTS.append(host)
    return EncryptionRows(host)


def test_the_row_is_off_until_a_single_file_format_allows_it(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    assert not r.enable.isEnabled() and not r.password.isEnabled()
    r.sync(True)
    assert r.enable.isEnabled() and not r.password.isEnabled()
    r.enable.setChecked(True)
    assert r.password.isEnabled() and r.confirm.isEnabled() and r.active()
    r.sync(False)  # HLS, DCP, IMF, a disc folder
    assert not r.enable.isChecked() and not r.active() and not r.password.isEnabled()


def test_the_password_is_checked_before_queueing(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    r.sync(True)
    assert r.problem() == ""  # off: nothing to check
    r.enable.setChecked(True)
    assert r.problem() == "Enter a password."
    r.password.setText("one phrase")
    r.confirm.setText("another phrase")
    assert r.problem() == "The passwords do not match."
    r.confirm.setText("one phrase")
    assert r.problem() == ""
    assert r.weak()  # shorter than 12
    r.password.setText("a much longer passphrase")
    assert not r.weak()


def test_the_password_file_is_private_and_wiped(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    r.sync(True)
    r.enable.setChecked(True)
    r.password.setText("tuned phrase 123")
    path = r.write_file()
    try:
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
        assert path.read_bytes() == b"tuned phrase 123\n"
    finally:
        wipe(path)
    assert not path.exists()
    r.clear()
    assert r.password.text() == "" and r.confirm.text() == ""


def test_the_control_channel_never_shows_or_sets_a_password(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    r.sync(True)
    r.enable.setChecked(True)
    r.password.setText("tuned phrase 123")
    assert control.label_of(r.password) == ""
    visible = QtWidgets.QLineEdit()
    visible.setText("plain")
    assert control.label_of(visible) == "plain"

    class Dialog(QtWidgets.QDialog):
        pre = "export"
        params: dict[str, object] = {}

    d = Dialog()
    r.password.setParent(d)
    r.password.setObjectName("export.encryptPassword")
    with pytest.raises(control.ControlError, match="password field"):
        control.set_dialog_field(d, "encryptPassword", "x")
    assert r.password.text() == "tuned phrase 123"


class FakeEngine:
    """Records the engine commands the dialog sends and answers none of them by itself."""

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, object], object, object]] = []

    def __getattr__(self, _name: str) -> object:
        return lambda *_a, **_k: None

    def execute(
        self, cmd: str, params: dict[str, object], on_reply: object = None, on_error: object = None, **_k: object
    ) -> None:
        self.calls.append((cmd, dict(params), on_reply, on_error))


def test_the_queued_export_gets_a_private_password_file_that_is_removed(app: QtWidgets.QApplication) -> None:
    from pathlib import Path

    from cfa4_qt.panels.export import ExportDialog

    engine = FakeEngine()
    d = ExportDialog(engine)  # type: ignore[arg-type]
    d.formats = {"h264": {"extension": "mp4"}}
    d.format.addItem("H.264", "h264")
    d.format.setCurrentIndex(d.format.count() - 1)
    d._format_changed()
    assert d.encryption.enable.isEnabled()
    d.path.setText("/tmp/cfa4-test-export.mp4")
    d.encryption.enable.setChecked(True)
    d.encryption.password.setText("a long enough phrase")
    d.encryption.confirm.setText("a long enough phrase")
    assert not any("ncrypt" in key or "assword" in key for key in d.params()), "the password is not an export parameter"

    d._enqueue(False)
    resolve = engine.calls[-1]
    assert resolve[0] == "export.resolve" and "encryptionPasswordFile" not in resolve[1]
    resolve[2]({"settings": {"path": "/tmp/cfa4-test-export.mp4", "format": "h264"}}, None)  # type: ignore[operator]
    add = engine.calls[-1]
    assert add[0] == "export.queue.add"
    pw_file = Path(str(add[1]["encryptionPasswordFile"]))
    assert pw_file.read_bytes() == b"a long enough phrase\n"
    assert stat.S_IMODE(pw_file.stat().st_mode) == 0o600
    add[2]({}, None)  # type: ignore[operator]
    assert not pw_file.exists()
    assert d.encryption.password.text() == "" and d.encryption.confirm.text() == ""


def test_a_mismatch_is_refused_before_anything_is_sent(app: QtWidgets.QApplication) -> None:
    from cfa4_qt.panels.export import ExportDialog

    engine = FakeEngine()
    d = ExportDialog(engine)  # type: ignore[arg-type]
    d.formats = {"h264": {"extension": "mp4"}}
    d.format.addItem("H.264", "h264")
    d.format.setCurrentIndex(d.format.count() - 1)
    d._format_changed()
    d.path.setText("/tmp/cfa4-test-export.mp4")
    d.encryption.enable.setChecked(True)
    d.encryption.password.setText("one")
    d.encryption.confirm.setText("two")
    before = len(engine.calls)
    d._enqueue(False)
    assert all(c[0] != "export.queue.add" for c in engine.calls[before:])
    assert d.summary.text() == "The passwords do not match."
