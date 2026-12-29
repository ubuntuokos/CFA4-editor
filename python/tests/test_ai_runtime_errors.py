"""AC-16: ``aiRuntime.*`` error codes become translated sentences; the English engine text is not shown."""

from __future__ import annotations

from cfa4_qt import ai_runtime_errors as e
from cfa4_qt.i18n import LANGUAGES, Translator

# every error kind of cfa4-ai-service (crates/ai-service/src/api.rs, server.rs) and of the engine
SERVICE_KINDS = [
    "runtime_unavailable", "startup_failed", "model_incompatible", "model_integrity", "license_required",
    "resource_rejected", "device_unavailable", "invalid_request", "timeout", "cancelled", "engine_crashed",
    "adapter_incompatible", "security_rejected", "internal", "busy", "bad_request", "unauthorised",
    "method_not_allowed", "not_found",
]  # fmt: skip
ENGINE_KINDS = ["NOT_INSTALLED", "NOT_RUNNING", "EXPERT_CONFIRM", "START_FAILED", "UNREACHABLE", "UNREADABLE"]


def test_the_code_is_read_from_the_engine_message() -> None:
    assert e.error_code("AI_RUNTIME_LICENSE_REQUIRED: license acceptance required: m") == "LICENSE_REQUIRED"
    assert e.error_code("unknown command `aiRuntime.start`") is None
    assert e.error_code("AI_RUNTIME_bad: x") is None


def test_a_known_code_gives_its_sentence_and_never_the_english_engine_text() -> None:
    text = e.error_text("AI_RUNTIME_LICENSE_REQUIRED: license acceptance required: model-x")
    assert text == e.LICENSE and "model-x" not in text


def test_every_service_and_engine_kind_has_an_intended_sentence() -> None:
    for kind in [*ENGINE_KINDS, *(k.upper() for k in SERVICE_KINDS)]:
        sentence = e.error_text(f"AI_RUNTIME_{kind}: x")
        assert sentence, kind
    # the kinds with a dedicated sentence are not the generic one
    for kind in ["NOT_INSTALLED", "NOT_RUNNING", "EXPERT_CONFIRM", "START_FAILED", "MODEL_INTEGRITY", "LICENSE_REQUIRED", "RESOURCE_REJECTED", "SECURITY_REJECTED", "MODEL_INCOMPATIBLE"]:
        assert e.SENTENCES[kind] != e.GENERIC, kind


def test_an_unknown_or_missing_code_gets_the_generic_sentence() -> None:
    assert e.error_text("AI_RUNTIME_UNKNOWN: x") == e.GENERIC
    assert e.error_text("unknown command") == e.GENERIC
    assert e.error_text(None) == e.GENERIC


def test_the_sentences_are_translated_in_a_non_english_catalog() -> None:
    de = Translator("de")
    for source in set(e.SENTENCES.values()) | {e.GENERIC}:
        assert de.has(source) is True, source
    assert "de" in LANGUAGES
