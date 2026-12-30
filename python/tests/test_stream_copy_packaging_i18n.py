"""SCE-001 P7c.3: the Stream Copy panel texts are translated in every finished language of the package.

The check script is the one ``packaging/linux/package.sh`` runs against the staged Qt GUI; here it
runs against the checkout, and a synthetic gap proves that it notices a missing line.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path
from types import ModuleType

import pytest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "packaging" / "linux" / "check_stream_copy_i18n.py"


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("check_stream_copy_i18n", SCRIPT)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_panel_texts_are_found() -> None:
    texts = _load().panel_texts(ROOT / "python" / "cfa4_qt" / "stream_copy_dialog.py")
    assert len(texts) >= 40


def test_every_finished_language_has_every_panel_text() -> None:
    assert _load().missing_texts() == {}


def test_a_missing_line_is_noticed(monkeypatch: pytest.MonkeyPatch) -> None:
    mod = _load()
    real = mod.panel_texts
    monkeypatch.setattr(mod, "panel_texts", lambda src: real(src) | {"A text nobody translated (P7c.3 test)"})
    bad = mod.missing_texts()
    assert bad and all("A text nobody translated (P7c.3 test)" in v for v in bad.values())
