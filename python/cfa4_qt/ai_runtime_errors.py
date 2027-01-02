"""Local inference runtime errors as translated sentences (CFA4-MAGNITUDE-RUNTIME-ADOPTION-001, AC-16).

The engine's ``aiRuntime.*`` commands fail with ``AI_RUNTIME_<KIND>: <English text>``; the kind is
stable (the ``kind`` of the ``cfa4-ai-service`` error, or one of the engine's own: ``NOT_INSTALLED``,
``NOT_RUNNING``, ``EXPERT_CONFIRM``, ``START_FAILED``, ``UNREACHABLE``, ``UNREADABLE``). The user
sees the sentence chosen by the kind, in the interface language; the English text is only for the
diagnostics export, the CLI, the control channel and the MCP, so it is logged here, never shown.
An unknown or missing code gets the generic sentence. No Qt import.
"""

from __future__ import annotations

import logging
import re

from .i18n import N_, tr

log = logging.getLogger(__name__)

CODE = re.compile(r"^AI_RUNTIME_([A-Z_]{1,40}):")

NOT_INSTALLED = N_("The local inference runtime is not installed.")
NOT_RUNNING = N_("The local inference runtime is not running. Turn it on first.")
EXPERT_CONFIRM = N_("Confirm the expert-use warning first.")
NO_ANSWER = N_("The inference engine did not answer or has stopped. Turn the runtime off and on again.")
MODEL_UNSUPPORTED = N_("The runtime does not support this model or this engine version.")
MODEL_FILES = N_("The model files are missing or have changed. Check the model in the Model Manager.")
LICENSE = N_("The license of this model has not been accepted yet. Accept it in the Model Manager.")
RESOURCES = N_("There is not enough memory, or the device is busy or unavailable. Try again later or choose a smaller model.")
SECURITY = N_("The security policy refused the request.")
API_NO_MODEL = N_("Load the local language model first.")
API_NO_GPU = N_("The local API needs the model on a supported graphics card.")
GENERIC = N_("The runtime could not complete the request. The details are in the diagnostics export.")

# error code (after ``AI_RUNTIME_``) -> sentence; anything else is GENERIC
SENTENCES: dict[str, str] = {
    "NOT_INSTALLED": NOT_INSTALLED,
    "RUNTIME_UNAVAILABLE": NOT_INSTALLED,
    "NOT_RUNNING": NOT_RUNNING,
    "EXPERT_CONFIRM": EXPERT_CONFIRM,
    "START_FAILED": NO_ANSWER,
    "STARTUP_FAILED": NO_ANSWER,
    "UNREACHABLE": NO_ANSWER,
    "UNREADABLE": NO_ANSWER,
    "BUSY": NO_ANSWER,
    "UNAUTHORISED": NO_ANSWER,
    "TIMEOUT": NO_ANSWER,
    "ENGINE_CRASHED": NO_ANSWER,
    "MODEL_INCOMPATIBLE": MODEL_UNSUPPORTED,
    "ADAPTER_INCOMPATIBLE": MODEL_UNSUPPORTED,
    "MODEL_INTEGRITY": MODEL_FILES,
    "LICENSE_REQUIRED": LICENSE,
    "RESOURCE_REJECTED": RESOURCES,
    "DEVICE_UNAVAILABLE": RESOURCES,
    "SECURITY_REJECTED": SECURITY,
    "MODEL_NOT_LOADED": API_NO_MODEL,
    "API_NEEDS_GPU": API_NO_GPU,
    "API_GPU_UNMEASURED": API_NO_GPU,
}


def error_code(message: object) -> str | None:
    """The code of an engine error message (``AI_RUNTIME_X: …`` gives ``X``), else ``None``."""
    found = CODE.match(str(message))
    return found.group(1) if found else None


def error_text(message: object) -> str:
    """The translated sentence for an ``aiRuntime.*`` error message; the English text is only logged."""
    log.info("aiRuntime error: %s", str(message)[:500])
    return tr(SENTENCES.get(error_code(message) or "", GENERIC))
