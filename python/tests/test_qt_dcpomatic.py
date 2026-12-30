"""DCPOM-4 (plan CFA4-DCPOMATIC-001 phase 4): the DCP-o-matic engine of the Export window, the
Publish and Create KDM windows and their menu items.

The pure helpers are tested without an engine. Against the real Rust engine (when it is built) the
engine is started with ``CFA4_DCPOMATIC_BIN_DIR`` pointing at fake DCP-o-matic tools (shell
scripts that write what the real ones write), and File ▸ Export ▸ DCP with DCP-o-matic… makes a
DCP from the demo sequence through the export queue: the master is rendered, the fake tools make
the DCP, and the working folder is gone afterwards (the plan's acceptance: "a Qt test runs a
fake-tool DCP through the real engine from the queue"). The real DCP-o-matic runs in
``.github/workflows/dcpomatic.yml``.
"""

from __future__ import annotations

import os
import stat
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import EngineClient, locate_engine
from cfa4_qt.panels.dcpomatic_kdm import describe
from cfa4_qt.panels.dcpomatic_rows import human_bytes, space_text, unavailable_reason

REAL = locate_engine()


@pytest.fixture(scope="module")
def app() -> Any:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture(autouse=True)
def no_modal_dialogs(monkeypatch: pytest.MonkeyPatch) -> None:
    def refuse(self: Any, *_args: Any, **_kwargs: Any) -> None:
        raise AssertionError(f"modal dialog opened: {type(self).__name__} {self.objectName()!r}")

    monkeypatch.setattr(QtWidgets.QDialog, "exec", refuse)
    monkeypatch.setattr(QtWidgets.QMessageBox, "exec", refuse)
    # the Publish window starts with a file chooser: never a real one in a test
    monkeypatch.setattr(QtWidgets.QFileDialog, "getOpenFileName", lambda *_a, **_k: ("", ""))


def wait_until(app: Any, predicate: Any, timeout_ms: int = 10_000) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while not predicate():
        if timer.elapsed() > timeout_ms:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


# ----- helpers without an engine -----


def test_unavailable_reason_says_why_and_where() -> None:
    assert unavailable_reason({"available": True, "version": "2.18.51"}) == ""
    why = unavailable_reason({"available": False, "dir": "/usr/lib/cfa4/dcpomatic", "error": "dcpomatic2_cli is missing"})
    assert "/usr/lib/cfa4/dcpomatic" in why and "dcpomatic2_cli is missing" in why
    assert unavailable_reason(None)
    # CFA4-DCPOMATIC-002 K5 (D6): no private folder at all is a package without DCP-o-matic, not damage
    other = unavailable_reason({"available": False, "notInThisPackage": True, "dir": "/usr/lib/cfa4/dcpomatic", "error": "x"})
    assert ".deb" in other and "damaged" not in other and "/usr/lib" not in other
    assert unavailable_reason("garbage")


def test_space_line_and_sizes_as_the_engine_writes_them() -> None:
    assert human_bytes(1_200_000_000) == "1.2 GB"
    assert human_bytes(350_000_000) == "350 MB"
    assert human_bytes(12) == "1 KB"
    assert human_bytes(-5) == "1 KB"
    line = space_text({"neededBytes": 2_000_000_000, "freeBytes": 1_000_000_000, "enough": False})
    assert "2.0 GB" in line and "1.0 GB" in line and "not enough" in line
    assert "not enough" not in space_text({"neededBytes": 1, "freeBytes": 9, "enough": True})
    assert space_text(None) == "" and space_text({"neededBytes": True}) == ""


def test_frame_rate_warning_only_when_dcpomatic_drops_frames() -> None:
    # CFA4-DCPOMATIC-002 K2: DCP-o-matic makes 24..60 fps DCPs; 96/100/120 fps lose every second frame
    from cfa4_qt.panels.dcpomatic_rows import frame_rate_text

    line = frame_rate_text({"source": 120.0, "dcp": 60})
    assert "60 fps" in line and "120 fps" in line
    assert "100 fps" in frame_rate_text({"source": 100, "dcp": 50})
    for same in ({"source": 24.0, "dcp": 24}, {"source": 23.976, "dcp": 24}, {"source": 59.94, "dcp": 60}):
        assert frame_rate_text(same) == "", same
    for broken in (None, "x", {"source": True, "dcp": 24}, {"source": 120.0, "dcp": 0}, {"source": 120.0}):
        assert frame_rate_text(broken) == "", broken


def test_kdm_reply_lists_the_files_never_a_key() -> None:
    text = describe({"kdms": ["/k/a.xml", "/k/b.xml"]})
    assert text.splitlines()[1:] == ["/k/a.xml", "/k/b.xml"]
    assert describe(None).startswith("0")


def test_rows_become_the_engines_dcpomatic_object(app: Any) -> None:
    from cfa4_qt.panels.dcpomatic_rows import DcpomaticRows

    host = QtWidgets.QWidget()
    form = QtWidgets.QFormLayout(host)
    rows = DcpomaticRows(host, "t")
    rows.add_to(form)
    assert rows.params() == {"standard": "smpte", "encrypt": False}
    rows.standard.setCurrentIndex(rows.standard.findData("interop"))
    rows.audio_channels.setCurrentIndex(rows.audio_channels.findData(8))
    rows.bit_rate.setValue(200)
    rows.encrypt.setChecked(True)
    assert rows.params() == {"standard": "interop", "encrypt": True, "audioChannels": 8, "videoBitRateMbps": 200}
    assert form.isRowVisible(rows.encrypt_note), "an encrypted DCP says to keep the film folder"
    rows.encrypt.setChecked(False)
    assert not form.isRowVisible(rows.encrypt_note)
    for w in rows.widgets():
        assert w.objectName().startswith("t.dcpomatic."), w.objectName()


def test_publish_window_builds_the_make_dcp_request(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.panels.dcpomatic_publish import PublishDcpDialog

    class Engine:
        def __init__(self) -> None:
            self.calls: list[tuple[str, dict[str, Any]]] = []

        def execute(self, cid: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
            self.calls.append((cid, params))

    e = Engine()
    dlg = PublishDcpDialog(e)
    dlg.content.setText(str(tmp_path / "left.mov"))
    assert dlg.folder.text() == str(tmp_path) and dlg.name.text() == "left", "the file fills the folder and the name"
    dlg.three_d.setChecked(True)
    dlg.right_eye.setText(str(tmp_path / "right.mov"))
    dlg.container.setCurrentIndex(dlg.container.findData("1.78"))
    dlg.fps.setCurrentIndex(dlg.fps.findData(25))
    dlg.subtitles.setText(str(tmp_path / "en.srt"))
    # CFA4-DCPOMATIC-002 K3, D5: no sound language, no request (DCP-o-matic would mark it en-US)
    dlg.make()
    assert e.calls == [] and "en-US" in dlg.status.text()
    assert dlg.audio_language.objectName() == "publish.audioLanguage" and dlg.subtitle_language.objectName() == "publish.subtitleLanguage"
    dlg.audio_language.setCurrentText("hu-HU")
    assert "subtitleLanguage" not in dlg.params(), "unset: the engine takes the sound language"
    dlg.subtitle_language.setCurrentText(" en-GB ")
    dlg.make()
    cid, p = e.calls[-1]
    assert cid == "dcpomatic.makeDcp"
    assert p["content"] == [{"path": str(tmp_path / "left.mov"), "eye": "left"}, {"path": str(tmp_path / "right.mov"), "eye": "right"}]
    assert p["output"] == str(tmp_path / "left") and p["threeD"] is True
    assert (p["container"], p["fps"], p["subtitles"], p["standard"]) == ("1.78", 25, [str(tmp_path / "en.srt")], "smpte")
    assert (p["audioLanguage"], p["subtitleLanguage"]) == ("hu-HU", "en-GB")
    # a job's progress and its end, as jobs.list reports them
    dlg._started({"job": 7, "filmDir": str(tmp_path / "left")}, None)
    dlg._show_jobs([{"id": 7, "progress": 0.5, "status": "DCP-o-matic: making the DCP, 0 %", "finished": False}], None)
    assert dlg.progress.value() == 500 and dlg.cancel_button.isEnabled()
    dlg.cancel()
    assert e.calls[-1] == ("jobs.cancel", {"job": 7})
    dlg._show_jobs([{"id": 7, "progress": 1.0, "finished": True, "result": {"path": str(tmp_path / "left/DCP")}}], None)
    assert dlg.job is None and not dlg.cancel_button.isEnabled() and str(tmp_path / "left/DCP") in dlg.status.text()


def test_create_kdm_window_builds_the_make_kdm_request(app: Any) -> None:
    from cfa4_qt.panels.dcpomatic_kdm import CreateKdmDialog

    class Engine:
        calls: list[tuple[str, dict[str, Any]]] = []

        def execute(self, cid: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
            self.calls.append((cid, params))
            if on_reply is not None and cid == "dcpomatic.makeKdm":
                on_reply({"kdms": ["/k/one.xml"]}, None)

    e = Engine()
    dlg = CreateKdmDialog(e)
    dlg.create_kdms()
    assert not e.calls, "nothing runs without the film folder, the certificate and the KDM folder"
    dlg.film.setText("/f/Film")
    dlg.certificate.setText("/c/projector.pem")
    dlg.output.setText("/k")
    dlg.cinema.setText("Uránia")
    dlg.trusted.setText("/c/a.pem; /c/b.pem")
    dlg.valid_count.setValue(3)
    dlg.no_forensic_audio.setChecked(True)
    dlg.create_kdms()
    cid, p = e.calls[-1]
    assert cid == "dcpomatic.makeKdm"
    assert p == {
        "film": "/f/Film", "certificate": "/c/projector.pem", "output": "/k", "validFor": {"count": 3, "unit": "days"},
        "formulation": "modifiedTransitional1", "disableForensicMarkingPicture": False, "disableForensicMarkingAudio": True,
        "cinema": "Uránia", "trustedDevices": ["/c/a.pem", "/c/b.pem"],
    }
    assert "/k/one.xml" in dlg.report.toPlainText()
    dlg.from_now.setChecked(False)
    assert "validFrom" in dlg.params()


# ----- against the real engine, with fake DCP-o-matic tools -----


def _script(path: Path, body: str) -> None:
    path.write_text("#!/bin/sh\n" + body + "\n", encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def fake_dcpomatic(d: Path) -> Path:
    """Fake DCP-o-matic 2.18.51 tools in ``d``: create writes the film folder, the CLI the DCP."""
    d.mkdir(parents=True, exist_ok=True)
    _script(
        d / "dcpomatic2_create",
        f"""printf '%s\\n' "$@" > '{d}/create.args'
out=""; prev=""
for a in "$@"; do if [ "$prev" = "--output" ]; then out="$a"; fi; prev="$a"; done
mkdir -p "$out" && echo '<Metadata><Playlist><Content><Text><Use>1</Use></Text></Content></Playlist></Metadata>' > "$out/metadata.xml\"""",
    )
    _script(
        d / "dcpomatic2_cli",
        f"""if [ "$1" = "--version" ]; then echo "dcpomatic version 2.18.51 0123abcd"; exit 0; fi
printf '%s\\n' "$@" > '{d}/cli.args'
for a in "$@"; do film="$a"; done
printf 'Transcoding; 1 of 1: 42%%; 20.0 fps\\n'
mkdir -p "$film/Film_FTR_F_51_2K_SMPTE_OV" && touch "$film/Film_FTR_F_51_2K_SMPTE_OV/ASSETMAP.xml\"""",
    )
    _script(d / "dcpomatic2_openssl", "exit 0")
    _script(d / "dcpomatic2_kdm_cli", "exit 0")
    return d


def _start(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, tools: Path | None) -> Any:
    from cfa4_qt.main_window import MainWindow

    if tools is not None:
        monkeypatch.setenv("CFA4_DCPOMATIC_BIN_DIR", str(tools))
    else:
        monkeypatch.setenv("CFA4_DCPOMATIC_BIN_DIR", str(tmp_path / "no-dcpomatic"))
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()
    assert wait_until(app, lambda: win.sequence is not None and "dcpomatic.status" in win.registry.commands, 60_000)
    return win, engine


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_makes_a_dcp_with_dcpomatic_from_the_queue(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    tools = fake_dcpomatic(tmp_path / "tools")
    win, engine = _start(app, tmp_path, monkeypatch, tools)
    try:
        menu = win.menuBar().findChild(QtWidgets.QMenu, "menu.File.Export")
        assert menu is not None
        item = next(a for a in menu.actions() if a.objectName() == "qt.file.export.dcpomatic")
        assert wait_until(app, item.isEnabled, 10_000), item.toolTip()
        publish = win.findChild(QtWidgets.QMenu, "menu.Tools.Video.Publish")
        assert publish is not None
        names = [a.objectName() for a in publish.actions()]
        assert names == ["tools.video.publish.dcpomatic", "tools.video.publish.createKdm"]
        assert wait_until(app, lambda: all(a.isEnabled() for a in publish.actions()), 10_000)

        item.trigger()
        dlg = win.export_dialog
        assert dlg is not None and dlg.isVisible()
        assert wait_until(app, lambda: dlg.format.currentData() == "dcp" and dlg.dcpomatic.chosen(), 20_000)
        rows = dlg.dcpomatic.rows
        assert not rows.standard.isHidden() and rows.standard.objectName() == "export.dcpomatic.standard"
        assert not dlg.dcp_stereo.isEnabled() and not dlg.dcp_immersive.isEnabled(), "CFA4-only DCP rows are greyed"
        # CFA4-DCPOMATIC-002 K1: no headphone (binaural) mix for a cinema, whatever the row said
        assert not dlg.rows.binaural.isEnabled()
        dlg.rows.binaural.setChecked(True)
        dlg._touch("binaural")
        assert dlg.params()["settings"]["audio"]["binaural"] is None
        dlg.rows.binaural.setChecked(False)
        rows.standard.setCurrentIndex(rows.standard.findData("interop"))
        dlg.range.setCurrentIndex(dlg.range.findData("custom"))
        dlg.start.setValue(0.0)
        dlg.end.setValue(0.4)
        film = tmp_path / "out" / "Film"
        (tmp_path / "out").mkdir()
        dlg.path.setText(str(film))
        # CFA4-DCPOMATIC-002 K3: the package language row is on, and required
        assert dlg.dcp_language.isEnabled()
        dlg.dcp_language.setCurrentText("")
        assert wait_until(app, lambda: not dlg.export_button.isEnabled(), 20_000)
        dlg.dcp_language.setCurrentText("hu-HU")
        assert wait_until(app, lambda: "DCP-o-matic" in dlg.summary.text() and dlg.export_button.isEnabled(), 20_000), dlg.summary.text()
        dlg.export_button.click()

        def done() -> bool:
            return dlg.table.rowCount() == 1 and (dlg.table.item(0, 2) is not None) and "Done" in " ".join(
                (dlg.table.item(0, c).text() if dlg.table.item(0, c) else "") for c in range(dlg.table.columnCount())
            )

        assert wait_until(app, lambda: (film / "Film_FTR_F_51_2K_SMPTE_OV" / "ASSETMAP.xml").exists(), 120_000)
        assert wait_until(app, done, 30_000), [dlg.table.item(0, c).text() for c in range(dlg.table.columnCount()) if dlg.table.item(0, c)]
        create = (tools / "create.args").read_text(encoding="utf-8").splitlines()
        assert create[create.index("--standard") + 1] == "interop"
        assert create[create.index("--output") + 1] == str(film)
        master = Path(create[-1])
        assert master.name == "master.mov" and master.parent.parent == film.parent
        assert not master.parent.exists(), "the working folder with the master is removed"
        assert "make-dcp" in (tools / "cli.args").read_text(encoding="utf-8")
        assert "<AudioLanguage>hu-HU</AudioLanguage>" in (film / "metadata.xml").read_text(encoding="utf-8")
    finally:
        engine.stop()
        win.close()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_without_dcpomatic_greys_the_choice_and_says_why(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    win, engine = _start(app, tmp_path, monkeypatch, None)
    try:
        menu = win.menuBar().findChild(QtWidgets.QMenu, "menu.File.Export")
        item = next(a for a in menu.actions() if a.objectName() == "qt.file.export.dcpomatic")
        assert wait_until(app, lambda: "no-dcpomatic" in item.toolTip(), 10_000), item.toolTip()
        assert not item.isEnabled()
        win.open_export()
        dlg = win.export_dialog
        dlg.format.setCurrentIndex(dlg.format.findData("dcp"))
        part = dlg.dcpomatic
        assert wait_until(app, lambda: part.status is not None, 10_000)
        model = part.engine.model()
        assert not model.item(part.engine.findData("dcpomatic")).isEnabled()
        assert "no-dcpomatic" in part.engine.toolTip()
        assert not part.choose() and part.engine.currentData() == "cfa4"
    finally:
        engine.stop()
        win.close()
