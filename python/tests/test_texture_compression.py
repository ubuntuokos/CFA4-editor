"""The Texture Compression dialog (CFA4-TECH-INTEL-TSNC-001, R13): statuses, errors, automation ids."""

from __future__ import annotations

import os
from typing import Any

import pytest

pytest.importorskip("PySide6")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from cfa4_qt.texture_compression import STATUS, TextureCompressionDialog, split_list, status_text  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

_app = QApplication.instance() or QApplication([])


class Engine:
    """A stand-in for the engine: records the commands, answers from a table or fails."""

    def __init__(self, replies: dict[str, Any] | None = None, error: str | None = None) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.replies = replies or {}
        self.error = error

    def last(self) -> tuple[str, dict[str, Any]]:
        return self.calls[-1]

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if self.error is not None:
            on_error(self.error)
        else:
            on_reply(self.replies.get(command), None)


BACKENDS = {
    "backends": [
        {"id": "ktx2", "status": "SUPPORTED", "version": "4.3", "licence": {"spdx": "Apache-2.0"}},
        {"id": "nntc", "status": "EXPERIMENTAL", "missingRequiredFeatures": ["shader-f16"]},
        {"id": "tsnc", "status": "BLOCKED_RUNTIME"},
        {"id": "rtxntc", "status": "BLOCKED_LICENSE"},
        {"id": "new", "status": "SOMETHING_NEW"},
    ]
}


def test_every_status_the_engine_knows_has_a_text_and_an_unknown_one_is_shown_as_it_is() -> None:
    assert set(STATUS) == {
        "SUPPORTED",
        "SUPPORTED_WITH_LIMITATIONS",
        "EXPERIMENTAL",
        "UNSUPPORTED",
        "BLOCKED_LICENSE",
        "BLOCKED_RUNTIME",
    }
    assert status_text("SOMETHING_NEW") == "SOMETHING_NEW"
    assert status_text(None) == ""
    assert split_list(" a, ,b ,, c") == ["a", "b", "c"]


def test_the_backend_view_shows_each_status_and_the_missing_features() -> None:
    engine = Engine({"texture.backends": BACKENDS})
    dialog = TextureCompressionDialog(engine.execute)
    dialog.refresh()
    assert engine.calls == [("texture.backends", {})]
    assert set(dialog.backend_labels) == {"ktx2", "nntc", "tsnc", "rtxntc", "new"}
    assert dialog.backend_labels["ktx2"].text().startswith(status_text("SUPPORTED"))
    assert "shader-f16" in dialog.backend_labels["nntc"].text()
    assert dialog.backend_labels["rtxntc"].text() == status_text("BLOCKED_LICENSE")
    assert dialog.findChild(type(dialog.error), "textureCompression.ktx2.status") is not None


def test_the_controls_send_the_commands_with_their_values() -> None:
    engine = Engine(
        {
            "texture.backends": BACKENDS,
            "texture.encode": {"job": 7},
            "texture.validate": {
                "valid": False,
                "problems": [{"file": "a.ktx2", "problem": "hash mismatch"}],
                "files": 1,
            },
        }
    )
    dialog = TextureCompressionDialog(engine.execute)
    dialog.vendor.setCurrentIndex(dialog.vendor.findData("amd"))
    dialog.features.setText("shader-f16, x")
    dialog.check.click()
    assert engine.last() == ("texture.capabilities", {"vendor": "amd", "features": ["shader-f16", "x"]})
    dialog.template.setText("/t/m.json")
    dialog.sources.setText("a.png, b.png")
    dialog.store.setText("/s")
    dialog.staging.setText("/w")
    dialog.start.click()
    assert engine.last() == (
        "texture.encode",
        {"templatePath": "/t/m.json", "sources": ["a.png", "b.png"], "store": "/s", "staging": "/w"},
    )
    assert dialog.job == 7 and dialog.cancel.isEnabled()
    dialog.cancel.click()
    assert engine.last() == ("texture.cancel", {"job": 7})
    dialog.manifest.setText("/s/m.json")
    dialog.validate_button.click()
    assert engine.last() == ("texture.validate", {"manifest": "/s/m.json"})
    assert "hash mismatch" in dialog.validation.text()


def test_an_engine_error_is_shown_and_the_dialog_keeps_working() -> None:
    engine = Engine(error="no engine")
    dialog = TextureCompressionDialog(engine.execute)
    dialog.show()
    dialog.refresh()
    dialog.start.click()
    dialog.validate_button.click()
    assert dialog.error.isVisible() and "no engine" in dialog.error.text()
    assert dialog.job is None and not dialog.cancel.isEnabled()


@pytest.mark.parametrize(
    "junk",
    [
        None,
        5,
        "x",
        [],
        {"backends": 3},
        {"backends": [1, None, "x"]},
        {"job": True},
        {"job": "7"},
        {"problems": 4},
        {"backends": [{"id": "x", "missingRequiredFeatures": 5, "licence": 3}]},
    ],
)
def test_hostile_replies_never_break_the_views(junk: Any) -> None:
    dialog = TextureCompressionDialog(Engine().execute)
    dialog.set_backends(junk)
    dialog.set_started(junk)
    dialog.set_validation(junk)
    assert dialog.job is None
