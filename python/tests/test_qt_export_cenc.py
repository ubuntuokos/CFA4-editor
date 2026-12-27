"""The Export window's CENC row (CFA4-NYILT-TITKOSITAS-001 E2b, Qt6 part): off until an H.264 or
H.265 single file allows it, a key file is required, and the queued export carries only the path."""

from __future__ import annotations

import os
from collections.abc import Iterator

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
from cfa4_qt.panels.export_cenc import CencRows
from PySide6 import QtWidgets

HOSTS: list[QtWidgets.QWidget] = []  # keep the parents alive


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])  # type: ignore[misc]


def rows(app: QtWidgets.QApplication) -> CencRows:
    host = QtWidgets.QWidget()
    HOSTS.append(host)
    return CencRows(host)


def test_the_row_is_off_until_h26x_allows_it(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    assert not r.enable.isEnabled() and not r.active()
    r.sync(True)
    assert r.enable.isEnabled() and not r.key_file.isEnabled()
    r.enable.setChecked(True)
    assert r.key_file.isEnabled() and r.browse.isEnabled() and r.active()
    r.sync(False)  # another format, a package, a disc folder
    assert not r.enable.isChecked() and not r.active() and not r.key_file.isEnabled()


def test_a_key_file_is_required_before_queueing(app: QtWidgets.QApplication) -> None:
    r = rows(app)
    r.sync(True)
    assert r.problem() == "" and r.path() == ""  # off: nothing to check
    r.enable.setChecked(True)
    assert r.problem() == "Choose a key file."
    r.key_file.setText("  /tmp/movie.key  ")
    assert r.problem() == "" and r.path() == "/tmp/movie.key"


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, object], object, object]] = []

    def __getattr__(self, _name: str) -> object:
        return lambda *_a, **_k: None

    def execute(
        self, cmd: str, params: dict[str, object], on_reply: object = None, on_error: object = None, **_k: object
    ) -> None:
        self.calls.append((cmd, dict(params), on_reply, on_error))


def dialog() -> object:
    from cfa4_qt.panels.export import ExportDialog

    d = ExportDialog(FakeEngine())  # type: ignore[arg-type]
    d.formats = {"h264": {"extension": "mp4"}}
    d.format.addItem("H.264", "h264")
    d.format.setCurrentIndex(d.format.count() - 1)
    d._format_changed()
    d.path.setText("/tmp/cfa4-test-export.mp4")
    return d


def test_the_queued_export_carries_the_key_file_path(app: QtWidgets.QApplication) -> None:
    d = dialog()
    engine = d.engine  # type: ignore[attr-defined]
    assert d.cenc.enable.isEnabled()  # type: ignore[attr-defined]
    d.cenc.enable.setChecked(True)  # type: ignore[attr-defined]
    d.cenc.key_file.setText("/tmp/cfa4-test.key")  # type: ignore[attr-defined]
    d._enqueue(False)  # type: ignore[attr-defined]
    resolve = engine.calls[-1]
    resolve[2]({"settings": {"path": "/tmp/cfa4-test-export.mp4", "format": "h264"}}, None)
    add = engine.calls[-1]
    assert add[0] == "export.queue.add" and add[1]["cencKeyFile"] == "/tmp/cfa4-test.key"


def test_a_missing_key_file_is_refused_before_anything_is_sent(app: QtWidgets.QApplication) -> None:
    d = dialog()
    engine = d.engine  # type: ignore[attr-defined]
    d.cenc.enable.setChecked(True)  # type: ignore[attr-defined]
    before = len(engine.calls)
    d._enqueue(False)  # type: ignore[attr-defined]
    assert all(c[0] != "export.queue.add" for c in engine.calls[before:])
    assert d.summary.text() == "Choose a key file."  # type: ignore[attr-defined]
