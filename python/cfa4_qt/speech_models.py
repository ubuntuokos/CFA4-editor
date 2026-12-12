"""What Transcribe does with the engine's speech-model record (gaps.md G19). No Qt: tested in the
plain Python job; the dialog is :mod:`cfa4_qt.speech_model_dialog`."""

from __future__ import annotations

from typing import Any

from .i18n import fmt


def _models(record: Any) -> list[dict[str, Any]]:
    models = record.get("models") if isinstance(record, dict) else None
    return [m for m in models or [] if isinstance(m, dict) and isinstance(m.get("id"), str)]


def plan_transcribe(record: Any) -> tuple[str, dict[str, Any] | None]:
    """What Transcribe does with the engine's ``transcript.models`` reply.

    ``("run", model)``: transcribe now (``model`` is None when the build has no speech-to-text, so
    the engine itself explains why); ``("download", model)``: the default model must be downloaded
    first, after the user accepted its licence.
    """
    if not isinstance(record, dict) or record.get("available") is not True:
        return "run", None
    models = _models(record)
    default = str(record.get("default") or "")
    installed = [m for m in models if m.get("installed") is True]
    if installed:
        return "run", next((m for m in installed if m["id"] == default), installed[0])
    wanted = next((m for m in models if m["id"] == default), models[0] if models else None)
    return ("download", wanted) if wanted is not None else ("run", None)


def describe(model: dict[str, Any]) -> str:
    """The licence line of the dialog (the same sentence as the Remove Silence dialog's)."""
    size = model.get("size")
    mb = f"{size / 1_000_000:.1f}" if isinstance(size, int) and not isinstance(size, bool) and size >= 0 else "?"
    return fmt(
        "The speech model ({mb} MB, {licence}) is not downloaded: read the licence, accept it, download it.",
        mb=mb,
        licence=str(model.get("license") or "?"),
    )
