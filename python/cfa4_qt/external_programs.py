"""Settings ▸ External Programs (CFA4-SETTINGS-PAGES-001 P5): start the chosen program on a file.

The engine picks the program per file (``edit.editOriginal`` → ``programs``). The program gets
the path as its one argument, without a shell, so nothing in a file name runs as a command.
"""

from __future__ import annotations

import os
import shutil
from pathlib import Path

from PySide6.QtCore import QProcess


def resolve(program: str) -> str:
    """The executable a setting names: an absolute (or ``~``) path that is executable, else a
    name found in ``PATH``; "" when neither."""
    program = program.strip()
    if not program:
        return ""
    if os.sep in program or program.startswith("~"):
        p = Path(program).expanduser()
        return str(p) if p.is_file() and os.access(p, os.X_OK) else ""
    return shutil.which(program) or ""


def launch(program: str, path: str) -> bool:
    """Start ``program`` on ``path`` (detached). False when the program is not found or would
    not start; the caller then falls back to the system's default application."""
    exe = resolve(program)
    if not exe or not path:
        return False
    ok, _pid = QProcess.startDetached(exe, [path])
    return bool(ok)
