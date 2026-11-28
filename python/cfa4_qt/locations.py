"""Settings ▸ Locations (CFA4-SETTINGS-PAGES-001 P1) for the Qt file dialogs.

The engine stores the choices (``locations.*``); the main window loads them with ``prefs.get``
at start and after Settings OK (:func:`update`). "Last folder used" is window state, not a
setting, so it stays in QSettings (``locations/last/<kind>``) and is written by :func:`remember`.
A fixed folder that does not exist is ignored: the caller's own start folder is used instead.
"""

from __future__ import annotations

import os
import tempfile
from pathlib import Path
from typing import Any

from PySide6.QtCore import QSettings

KINDS = ("projects", "import", "export")
_prefs: dict[str, Any] = {}
_store: list[QSettings] = []


def update(value: Any) -> None:
    """Take the engine's ``locations`` preference group."""
    _prefs.clear()
    if isinstance(value, dict):
        _prefs.update(value)


def use_settings(settings: QSettings) -> None:
    """Keep "last folder used" in the main window's QSettings (tests pass their own)."""
    _store[:] = [settings]


def _settings() -> QSettings:
    if not _store:
        _store.append(QSettings("CFA4", "CFA4-Qt"))
    return _store[0]


def _text(key: str) -> str:
    v = _prefs.get(key)
    return v.strip() if isinstance(v, str) else ""


def _existing(folder: str) -> str:
    if not folder:
        return ""
    p = Path(folder).expanduser()
    return str(p) if p.is_dir() else ""


def videos_dir() -> Path:
    """The XDG Videos folder, else the home directory."""
    videos = Path(os.environ.get("XDG_VIDEOS_DIR") or Path.home() / "Videos").expanduser()
    return videos if videos.is_dir() else Path.home()


def last(kind: str) -> str:
    v = _settings().value(f"locations/last/{kind}", "")
    return _existing(v if isinstance(v, str) else "")


def remember(kind: str, path: str) -> None:
    """Note the folder of a file (or a folder) chosen in a ``kind`` dialog."""
    if kind not in KINDS or not path:
        return
    p = Path(path).expanduser()
    folder = p if p.is_dir() else p.parent
    if str(folder) and folder.is_dir():
        _settings().setValue(f"locations/last/{kind}", str(folder))


def start_dir(kind: str, fallback: str = "") -> str:
    """Where a ``kind`` dialog starts: the fixed folder or the last folder used, by the setting;
    else ``fallback``. Projects without either start in the Videos folder."""
    mode = _text(f"{kind}Mode")
    if mode == "fixed":
        fixed = _existing(_text(kind)) or (str(videos_dir()) if kind == "projects" and not _text(kind) else "")
        if fixed:
            return fixed
    elif mode == "recent" or not mode:
        recent = last(kind)
        if recent:
            return recent
    return fallback


def export_dir(project_path: str | None) -> Path:
    """The Export dialog's default folder: Next to the project (else Videos), the last export
    folder, or the fixed folder, by Settings ▸ Locations ▸ Export to."""
    mode = _text("exportMode") or "nextToProject"
    if mode == "fixed" and (fixed := _existing(_text("export"))):
        return Path(fixed)
    if mode == "recent" and (recent := last("export")):
        return Path(recent)
    if project_path:
        parent = Path(project_path).expanduser().parent
        if parent.is_dir():
            return parent
    return videos_dir()


def temp_dir() -> Path:
    """Settings ▸ Locations ▸ Temporary files when it exists, else the system temporary folder."""
    chosen = _existing(_text("temp"))
    return Path(chosen) if chosen else Path(tempfile.gettempdir())
