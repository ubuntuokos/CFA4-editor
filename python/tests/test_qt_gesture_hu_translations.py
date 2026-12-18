"""Hungarian wording of the gesture UI (GESZTUS-FORDITASOK.md, groups A and B).

Group A: the corrected catalog rows. Group B: what the engine and the window send as English words
(direction, button name, role, hand source, warnings, the action hint) is shown in the user's
language, and shows unchanged when no row exists. The engine does not change.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.gesture_hud import GestureLayer, _lines, button_label, gesture_word, warning_text  # noqa: E402
from cfa4_qt.i18n import TR, fmt, tr  # noqa: E402
from cfa4_qt.panels.gesture_settings import _combo_suffix, _evdev_mark_text  # noqa: E402

V14 = (
    "V-14: middle-button emulation is active on this mouse ({devices}): the system turns a primary + secondary "
    "rocker or two-button combination into a middle click. Switch it off in System Settings ▸ Mouse, or use an "
    "extra button"
)


@pytest.fixture()
def hu() -> Any:
    TR.set_language("hu")
    yield TR
    TR.set_language("en")


def test_group_a_corrected_rows(hu: Any) -> None:
    assert tr("Start") == "Indítás"
    assert tr("Minimum time") == "Legkisebb idő" and tr("Minimum length") == "Legkisebb hossz"
    assert tr("Swapped") == "Felcserélve" and tr("Not swapped") == "Nincs felcserélve"
    assert tr("Wheel up") == "Görgő fel" and tr("Wheel left") == "Görgő balra"
    assert fmt("after {gesture}", gesture="L") == "L után"
    # Shift and Release are contextual: the effect parameter "Shift" and the audio "Release" keep their words
    assert gesture_word("modifier", "Shift") == "Shift" and tr("Shift") == "Eltolás"
    assert gesture_word("state", "Release") == "Felengedés" and tr("Release") == "Lecsengés"
    assert gesture_word("state", "Press") == tr("Press") == "Lenyomás"


def test_english_shows_the_engine_words_unchanged() -> None:
    TR.set_language("en")
    assert _lines({"direction": "up-left"}) == ["up-left"]
    assert button_label("learned button 2") == "learned button 2"
    assert warning_text("anything else") == "anything else"
    assert _combo_suffix({"trigger": "hold"}) == " · hold"
    assert _combo_suffix({"trigger": "rocker", "activation": "release"}) == " · rocker (release)"


def test_group_b_words_in_hungarian(hu: Any) -> None:
    assert _lines({"direction": "down-right", "cancelled": False}) == ["jobbra le"]
    assert [button_label(x) for x in ("left button", "learned button 3", "my own name")] == [
        "bal gomb",
        "tanult gomb 3",
        "my own name",
    ]
    assert _combo_suffix({"trigger": "hold"}) == " · tartás"
    assert _combo_suffix({"trigger": "rocker", "activation": "release"}) == " · billentés (felengedés)"
    assert _combo_suffix({"trigger": "wheel", "wheel": "up", "gesture": "L"}) == " · Görgő fel L után"
    assert _combo_suffix({"trigger": "area", "area": "add"}) == " · terület Hozzáadás a kijelöléshez"
    mark = {"evdevName": "Mouse", "pairedQt": 1, "logicalRole": "primary", "handSource": "calibration"}
    assert _evdev_mark_text(mark) == "evdev Mouse → Qt 1 · elsődleges · kalibrálás"
    # an unknown value is shown as the engine wrote it
    assert gesture_word("direction", "sideways") == "sideways"


def test_group_b_warnings_keep_their_filled_in_values(hu: Any) -> None:
    out = warning_text(V14.format(devices="Logitech G502, Razer"))
    assert out.startswith("V-14: a középső gomb emulációja be van kapcsolva ezen az egéren (Logitech G502, Razer):")
    wheel = (
        "V-12: the wheel without a gesture button zooms the Timeline in the GUI. Only the stroke editor sends it; "
        "the window keeps the GUI's wheel"
    )
    out = warning_text(wheel)
    assert "az idővonalat nagyítja vagy kicsinyíti" in out and "{" not in out
    out = warning_text(
        "assignment of gesture g-7 is disabled: command is not playback, playhead, window or a V-19 gesture command"
    )
    assert out.startswith("A(z) g-7 gesztus hozzárendelése le van tiltva")
    assert (
        warning_text("gesture template t is disabled: more than 64 points")
        == "A(z) t gesztussablon le van tiltva: több mint 64 pont."
    )
    assert warning_text("evdev is stored and is not opened; the Qt path stays").startswith("Az evdev tárolva van")
    assert warning_text("a warning without a row") == "a warning without a row"


class _Engine:
    def execute(self, command: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        if on_reply is not None:
            on_reply({"armed": False, "hudFrame": {"show": False}}, None)
        return 0


def test_hud_shows_the_command_name_not_its_id(hu: Any) -> None:
    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    calls: list[int] = []

    class Window(QtWidgets.QWidget):
        def surface_commands(self) -> list[tuple[str, str]]:
            calls.append(1)
            return [("playback.toggle", "Lejátszás/szünet")]

    window = Window()
    layer = GestureLayer(window, _Engine())
    try:
        layer.show_frame({"show": True, "direction": "right", "hint": "playback.toggle"})
        assert layer.hud._frame is not None and layer.hud._frame["hint"] == "Lejátszás/szünet"
        assert _lines(layer.hud._frame) == ["jobbra", "Lejátszás/szünet"]
        # a command without a name shows its id; the list is read once per language
        layer.show_frame({"show": True, "hint": "no.such.command"})
        assert layer.hud._frame is not None and layer.hud._frame["hint"] == "no.such.command"
        assert len(calls) == 1
    finally:
        window.close()
        window.deleteLater()
        app.processEvents()
