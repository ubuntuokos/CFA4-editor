"""Where the file dialogs start (Settings ▸ General ▸ Locations) and the external programs
(Settings ▸ System ▸ External Programs); CFA4-SETTINGS-PAGES-001 P1 and P5.

The engine owns the preferences (``locations.*``); this module keeps the last copy the window read
and answers the synchronous question every file dialog asks: *which folder do I start in?*
The "last used folder" is window state, so it stays in QSettings and not in the preferences.
A pinned folder that is gone is never an error: the dialog starts in its own folder and the
settings page says so under the field.
"""

from __future__ import annotations

import os
import shutil
from pathlib import Path
from typing import Any

from PySide6.QtCore import QSettings, QStandardPaths

from .i18n import tr

# dialog kind -> (mode key, folder key) inside the ``locations`` preferences
KINDS: dict[str, tuple[str, str]] = {
    "projects": ("projectsMode", "projects"),
    "import": ("importMode", "import"),
    "export": ("exportMode", "export"),
}

# what "Find in PATH" looks for on each External Programs field, in order
PROGRAM_CANDIDATES: dict[str, tuple[str, ...]] = {
    "imageEditor": ("gimp", "krita", "mypaint"),
    "audioEditor": ("audacity", "ardour8", "ardour"),
    "animationEditor": ("synfigstudio", "pencil2d"),
    "blender": ("blender",),
}

_prefs: dict[str, Any] = {}


def set_prefs(value: Any) -> None:
    """Take the engine's ``locations`` preferences (anything else is ignored)."""
    global _prefs
    _prefs = value if isinstance(value, dict) else {}


def _settings() -> QSettings:
    return QSettings("CFA4", "CFA4-Qt")


def _text(key: str) -> str:
    v = _prefs.get(key)
    return v.strip() if isinstance(v, str) else ""


def pinned_folder(kind: str) -> str:
    """The pinned folder of ``kind`` when that mode is on, else ``""``. An empty pinned folder is
    the user's Videos folder (projects, import, export)."""
    modes = KINDS.get(kind)
    if modes is None or _text(modes[0]) != "pinned":
        return ""
    folder = _text(modes[1]) or QStandardPaths.writableLocation(QStandardPaths.StandardLocation.MoviesLocation)
    return folder if folder and Path(folder).is_dir() else ""


def start_dir(kind: str, current: str | None = None, settings: QSettings | None = None) -> str:
    """The folder a ``kind`` dialog starts in. ``current`` is the file or folder the dialog would
    otherwise start from (the open project, say). A pinned folder wins; with "last used" the last
    folder chosen in a ``kind`` dialog, then ``current``'s folder; ``""`` leaves it to the dialog."""
    modes = KINDS.get(kind)
    if modes is None:
        return ""
    pinned = pinned_folder(kind)
    if pinned:
        return pinned
    mode = _text(modes[0])
    beside = str(Path(current).parent) if current and not Path(current).is_dir() else (current or "")
    if mode == "besideProject":
        return beside if beside and Path(beside).is_dir() else ""
    last = str((settings or _settings()).value(f"locations/last_{kind}", "", str) or "")
    if last and Path(last).is_dir():
        return last
    return beside if beside and Path(beside).is_dir() else ""


def start_path(kind: str, file_name: str = "", current: str | None = None, settings: QSettings | None = None) -> str:
    """``start_dir`` joined with a suggested ``file_name`` (a Save dialog's start); without a
    folder just the name."""
    folder = start_dir(kind, current, settings)
    if folder and file_name:
        return str(Path(folder) / file_name)
    return folder or file_name


def remember(kind: str, chosen: str, settings: QSettings | None = None) -> None:
    """Note the folder of a file (or the folder) the user chose, for "last used"."""
    if kind not in KINDS or not chosen:
        return
    p = Path(chosen)
    folder = p if p.is_dir() else p.parent
    if folder.is_dir():
        (settings or _settings()).setValue(f"locations/last_{kind}", str(folder))


def folder_note(text: str) -> str:
    """The line under a folder field: why a typed folder is not used, or ``""``."""
    text = text.strip()
    if text and not Path(text).expanduser().is_dir():
        return tr("This folder does not exist; the dialog starts in its own folder.")
    return ""


def refresh_folder_note(label: Any, text: str) -> None:
    label.setText(folder_note(text))
    label.setVisible(bool(label.text()))


def find_program(hint: str) -> str:
    """The full path of the first program in the ``PATH`` for an External Programs field key
    (``imageEditor``) or a program name; ``""`` when there is none."""
    key = hint.rsplit(".", 1)[-1]
    names = PROGRAM_CANDIDATES.get(key, (hint,)) if hint else ()
    for name in names:
        if name and "/" not in name:
            found = shutil.which(name)
            if found:
                return found
    return ""


def program_status(text: str) -> str:
    """Beside an External Programs field: ``Found`` / ``Not found`` for a typed program, nothing
    for the system default (an empty field)."""
    text = text.strip()
    if not text:
        return ""
    found = text if "/" in text and os.access(text, os.X_OK) and Path(text).is_file() else shutil.which(text) if "/" not in text else None
    return tr("Found") if found else tr("Not found")
