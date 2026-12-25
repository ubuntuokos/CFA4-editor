"""Every engine error code of Stream Copy has a translated text in the Qt panel (SCE-001 P7d).

No Qt import for the code list: the codes are read from the engine's source, so a new
`CopyErrorCode` without a text fails here. The dialog module needs PySide6, so the mapping is read
as source text and the translation check uses the catalogs directly.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest
from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
DIALOG = (ROOT / "python" / "cfa4_qt" / "stream_copy_dialog.py").read_text(encoding="utf-8")
MOD = (ROOT / "crates" / "export" / "src" / "copy" / "mod.rs").read_text(encoding="utf-8")
PARTIAL = {"en", "en-gb", "en-au"}


def _engine_codes() -> set[str]:
    body = MOD.split("pub fn code(self)", 1)[1].split("}", 1)[0]
    return set(re.findall(r'=> "([A-Z_]+)"', body))


def _texts() -> dict[str, str]:
    return dict(re.findall(r'"([A-Z_]+)": N_\("((?:[^"\\]|\\.)*)"\)', DIALOG))


def test_every_engine_error_code_has_a_text() -> None:
    codes = _engine_codes()
    assert len(codes) >= 14
    assert codes == set(_texts())


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - PARTIAL))
def test_every_error_text_is_translated(code: str) -> None:
    tr = Translator(code)
    missing = sorted(t for t in _texts().values() if not tr.has(t))
    assert not missing, missing
