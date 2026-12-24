"""CFA4 Qt 6 GUI: Media QC profile picker and editor (docs/media-qc.md, plan chapter 9.6).

The editor keeps the profile as TOML and sends it to ``qc.profiles.save``; the engine owns the rules.
These tests run without the engine (a recording stand-in); the last one needs the real engine."""

from __future__ import annotations

import os
import tomllib
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import locate_engine
from cfa4_qt.i18n import tr
from cfa4_qt.panels import qc as qcmod
from cfa4_qt.panels import qc_profiles as qp

ROOT = Path(__file__).resolve().parents[2]
PROFILES = sorted((ROOT / "crates" / "qc" / "profiles").glob("*.toml"))


@pytest.fixture(scope="module")
def app() -> Any:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture(autouse=True)
def no_modal_dialogs(monkeypatch: pytest.MonkeyPatch) -> None:
    def refuse(self: Any, *_args: Any, **_kwargs: Any) -> None:
        raise AssertionError(f"modal dialog opened: {type(self).__name__} {self.objectName()!r}")

    monkeypatch.setattr(QtWidgets.QDialog, "exec", refuse)
    monkeypatch.setattr(QtWidgets.QMessageBox, "exec", refuse)


class Engine:
    running = True

    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any], Any, Any]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append((command, dict(params or {}), on_reply, on_error))
        return 0

    def last(self, command: str) -> tuple[str, dict[str, Any], Any, Any]:
        return [s for s in self.sent if s[0] == command][-1]


def listing(*extra: dict[str, Any]) -> list[dict[str, Any]]:
    rows = [{"id": p.stem, "title": p.stem, "source": "builtin", "description": ""} for p in PROFILES]
    return rows + list(extra)


def got(source: str, text: str, pid: str) -> dict[str, Any]:
    return {"id": pid, "source": source, "toml": text, "version": 1}


def test_dump_toml_round_trips_every_built_in_profile() -> None:
    assert len(PROFILES) >= 6
    for path in PROFILES:
        doc = tomllib.loads(path.read_text(encoding="utf-8"))
        assert tomllib.loads(qp.dump_toml(doc)) == doc, path.name


def test_picker_groups_the_profiles_and_names_the_selection(app: Any) -> None:
    engine = Engine()
    picker = qp.ProfilePicker(engine)  # type: ignore[arg-type]
    mine = {"id": "my-ffv1", "title": "My FFV1", "source": "user", "description": "own limits"}
    seen: list[str] = []
    picker.changed.connect(seen.append)
    picker.fill(listing(mine), "archive-ffv1-mkv")
    assert picker.current_id() == "archive-ffv1-mkv"
    assert picker.summary.text() != ""
    texts = [picker.combo.itemText(i) for i in range(picker.combo.count())]
    assert texts[0] == tr("Built-in") and tr("Own") in texts
    assert texts.index(tr("Own")) > texts.index(qp.builtin_title("mezzanine", ""))
    picker.set_current("my-ffv1")
    assert picker.current_id() == "my-ffv1" and picker.summary.text() == "own limits"
    assert seen[-1] == "my-ffv1"
    picker.fill(listing(), "my-ffv1")  # the own profile was deleted: a built-in one is selected
    assert picker.current_id() in picker.profiles


def test_quality_check_sends_the_chosen_profile(app: Any) -> None:
    engine = Engine()
    dlg = qcmod.QcDialog(engine)  # type: ignore[arg-type]
    try:
        dlg.profile_picker.fill(listing(), "mezzanine")
        dlg.media = "/tmp/a.mov"
        dlg.run_check()
        assert engine.last("qc.run")[1] == {"path": "/tmp/a.mov", "profile": "mezzanine"}
    finally:
        dlg.deleteLater()


def test_editing_a_built_in_profile_saves_a_copy_under_a_new_id(app: Any) -> None:
    engine = Engine()
    ed = qp.QcProfileEditor(engine)  # type: ignore[arg-type]
    text = (ROOT / "crates" / "qc" / "profiles" / "archive-ffv1-mkv.toml").read_text(encoding="utf-8")
    saved: list[str] = []
    ed.saved.connect(saved.append)
    ed.load(got("builtin", text, "archive-ffv1-mkv"))
    assert ed.f_id.edit.text() == "my-archive-ffv1-mkv" and not ed.f_id.edit.isReadOnly()
    assert not ed.delete_button.isEnabled()
    assert ed.f_vdepth.passing.lo.edit.text() == "10"
    ed.f_vdepth.passing.lo.edit.setText("12")
    ed.f_container.edit.setText("Matroska, WebM")
    ed.save()
    cmd, params, on_reply, _err = engine.last("qc.profiles.save")
    assert cmd == "qc.profiles.save"
    doc = tomllib.loads(params["toml"])
    assert doc["id"] == "my-archive-ffv1-mkv" and doc["version"] == 1
    assert doc["target"]["video"]["bit_depth"]["pass"] == {"min": 12}
    assert doc["target"]["video"]["bit_depth"]["accept"] == {"min": 8}
    assert doc["target"]["container"]["allow"] == ["Matroska", "WebM"]
    # what was not touched is kept as it was
    orig = tomllib.loads(text)
    assert doc["tolerance"] == orig["tolerance"] and doc["checks"] == orig["checks"]
    assert doc["target"]["audio"] == orig["target"]["audio"]
    on_reply({"result": {"id": "my-archive-ffv1-mkv", "version": 1}})
    assert saved == ["my-archive-ffv1-mkv"]
    assert engine.last("qc.profiles.get")[1] == {"id": "my-archive-ffv1-mkv"}
    ed.deleteLater()


def test_an_untouched_profile_is_saved_unchanged_apart_from_its_name(app: Any) -> None:
    for path in PROFILES:
        engine = Engine()
        ed = qp.QcProfileEditor(engine)  # type: ignore[arg-type]
        text = path.read_text(encoding="utf-8")
        ed.load(got("builtin", text, path.stem))
        ed.save()
        doc = tomllib.loads(engine.last("qc.profiles.save")[1]["toml"])
        orig = tomllib.loads(text)
        orig.update(id="my-" + path.stem, title="My " + orig["title"], version=1)
        assert doc == orig, path.name
        ed.deleteLater()


def test_an_invalid_value_is_marked_next_to_its_field_and_nothing_is_sent(app: Any) -> None:
    engine = Engine()
    ed = qp.QcProfileEditor(engine)  # type: ignore[arg-type]
    ed.load(got("builtin", (ROOT / "crates" / "qc" / "profiles" / "mezzanine.toml").read_text(encoding="utf-8"), "mezzanine"))
    ed.f_frames.edit.setText("many")
    ed.f_peak.edit.setText("-1,5x")
    ed.save()
    assert [s for s in engine.sent if s[0] == "qc.profiles.save"] == []
    assert ed.f_frames.error.text() == ed.f_peak.error.text() == tr("Not a valid value"), "every bad field is marked at once"
    assert ed.message.text() != ""
    ed.f_frames.edit.setText("0")  # the mark goes away when the value is edited
    assert ed.f_frames.error.text() == ""
    ed.f_peak.edit.setText("-1,5")  # decimal comma is read
    ed.save()
    doc = tomllib.loads(engine.last("qc.profiles.save")[1]["toml"])
    assert doc["target"]["loudness"]["true_peak_max"] == -1.5
    ed.deleteLater()


def test_an_engine_refusal_is_shown_and_the_editor_keeps_running(app: Any) -> None:
    engine = Engine()
    ed = qp.QcProfileEditor(engine)  # type: ignore[arg-type]
    ed.load(got("builtin", (ROOT / "crates" / "qc" / "profiles" / "mezzanine.toml").read_text(encoding="utf-8"), "mezzanine"))
    ed.f_id.edit.setText("../x")
    ed.save()
    _c, _p, _ok, on_error = engine.last("qc.profiles.save")
    on_error({"message": "invalid profile id `../x`"})
    assert "invalid profile id" in ed.message.text()
    assert ed.save_button.isEnabled()
    ed.deleteLater()


def test_an_own_profile_keeps_its_id_and_can_be_deleted(app: Any) -> None:
    engine = Engine()
    ed = qp.QcProfileEditor(engine)  # type: ignore[arg-type]
    base = tomllib.loads((ROOT / "crates" / "qc" / "profiles" / "custom-blank.toml").read_text(encoding="utf-8"))
    base.update(id="mine", version=3, title="Mine")
    gone: list[str] = []
    ed.deleted.connect(gone.append)
    ed.load(got("user", qp.dump_toml(base), "mine"))
    assert ed.f_id.edit.isReadOnly() and ed.delete_button.isEnabled()
    assert ed.version_label.text() == "3"
    ed.save()
    assert tomllib.loads(engine.last("qc.profiles.save")[1]["toml"])["version"] == 3  # the engine raises it
    ed.delete()
    engine.last("qc.profiles.delete")[2]({"result": {"deleted": "mine"}})
    assert gone == ["mine"]
    ed.deleteLater()


@pytest.mark.skipif(locate_engine() is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_copy_edit_save_and_use(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Copy a built-in set, change a limit, save: the engine lists it as an own profile with the
    new limit, and its version rises on the second save."""
    from PySide6.QtCore import QThread

    from cfa4_qt.engine import EngineClient

    binary = locate_engine()
    assert binary is not None
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    engine = EngineClient(binary)
    engine.start()
    try:

        def ask(command: str, params: dict[str, Any]) -> Any:
            box: dict[str, Any] = {}

            def ok(reply: Any, _blob: bytes | None = None) -> None:
                box["reply"] = reply

            def fail(error: Any) -> None:
                box["reply"] = {"error": error}

            engine.execute(command, params, on_reply=ok, on_error=fail)
            for _ in range(2000):
                app.processEvents()
                if "reply" in box:
                    break
                QThread.msleep(5)
            return box.get("reply")

        r = ask("qc.profiles.duplicate", {"from": "archive-ffv1-mkv", "id": "my-ffv1"})
        assert r and r["result"]["source"] == "user"
        g = ask("qc.profiles.get", {"id": "my-ffv1"})["result"]
        edited = g["toml"].replace("min = 10", "min = 12")
        assert ask("qc.profiles.save", {"toml": edited})["result"]["version"] == 2
        listed = ask("qc.profiles.list", {})["result"]["profiles"]
        assert any(p["id"] == "my-ffv1" and p["source"] == "user" for p in listed)
    finally:
        engine.stop()
