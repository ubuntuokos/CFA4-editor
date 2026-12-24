"""Media Operations (CFA4-FFMPEG-SKILL-PLAN-001, phase F4): what the panel shows and sends, without Qt widgets.

``cfa4-cli media-ops`` runs the operations (a separate process the window starts); this module only turns its
stable identifiers into the panel's texts and the user's input into a request:

* every ``error.kind`` of a refused or failed run has exactly one translated template (L3); the free text of the
  tools (``message``, the skill's reason) is never translated or interpreted, it goes to "Details", English and cut
  to ``DETAILS_LIMIT`` bytes (I18N-6);
* every ``doctor`` check has a stable id and a translated label (L4);
* the names of the operations and parameters are Qt-side keys, the catalog identifiers (``cut``, ``truePeak``)
  never translate (L5);
* numbers are read with the user's ``QLocale`` and sent canonically (point, no grouping, L7, I18N-4); file names are
  sent as given, a name that is not valid UTF-8 is refused here (L8, I18N-5).
"""

from __future__ import annotations

import math
import re
from dataclasses import dataclass, field
from typing import Any

from .i18n import N_, fmt, tr

# ---- the nine operations of the first release (plan "Első műveletkészlet") ---------------------------------
OPERATION_LABELS: dict[str, str] = {
    "probe": N_("Probe"),
    "check": N_("Delivery Check"),
    "scenes": N_("Find Scenes"),
    "cropdetect": N_("Detect Black Borders"),
    "look": N_("Contact Sheet"),
    "loudness": N_("Normalize Loudness"),
    "cut": N_("Cut"),
    "silence": N_("Remove Silence"),
    "export": N_("Export ProRes"),
}

# one label per parameter of every operation (the catalog: crates/media-ops/src/catalog.rs)
PARAM_LABELS: dict[str, dict[str, str]] = {
    "probe": {"analyze": N_("Deep analysis")},
    "check": {
        "platform": N_("Platform"),
        "content": N_("Check the content"),
        "lufs": N_("Target loudness (LUFS)"),
        "truePeak": N_("True peak limit (dBTP)"),
        "maxDuration": N_("Longest duration (s)"),
        "maxMb": N_("Largest file (MB)"),
        "noLoudness": N_("Skip the loudness check"),
    },
    "scenes": {
        "threshold": N_("Cut sensitivity"),
        "minScene": N_("Shortest scene (s)"),
        "ratio": N_("Highlight ratio"),
        "highlights": N_("Highlights"),
        "maxScene": N_("Longest scene (s)"),
        "target": N_("Target duration (s)"),
        "rankBy": N_("Rank by"),
        "beats": N_("Find beats"),
        "minConfidence": N_("Minimum confidence"),
        "audioPeaks": N_("Audio peaks"),
        "shots": N_("Shots"),
        "speech": N_("Speech"),
        "edl": N_("EDL file name"),
        "sheet": N_("Contact sheet file name"),
    },
    "cropdetect": {
        "limit": N_("Black level limit"),
        "round": N_("Round to (pixels)"),
        "samples": N_("Samples"),
        "seconds": N_("Seconds to examine"),
        "motionCentre": N_("Follow the center of motion"),
    },
    "look": {"tiles": N_("Tiles (columns x rows)"), "width": N_("Sheet width (pixels)"), "ink": N_("Ink-saving colors")},
    "loudness": {
        "lufs": N_("Target loudness (LUFS)"),
        "lra": N_("Loudness range (LU)"),
        "truePeak": N_("True peak limit (dBTP)"),
        "measureOnly": N_("Measure only"),
        "sampleRate": N_("Sample rate (Hz)"),
    },
    "cut": {
        "start": N_("Start"),
        "end": N_("End"),
        "duration": N_("Duration"),
        "segments": N_("Segments (START-END, …)"),
        "accurate": N_("Frame-accurate cut"),
        "tolerance": N_("Cut tolerance (s)"),
        "vfrGuard": N_("Variable frame rate guard"),
        "editList": N_("Keep the edit list"),
    },
    "silence": {
        "list": N_("List only"),
        "threshold": N_("Silence threshold (dB)"),
        "minSilence": N_("Shortest silence (s)"),
        "margin": N_("Margin (s)"),
        "minKeep": N_("Shortest piece to keep (s)"),
        "maxCuts": N_("Most cuts"),
        "speechAware": N_("Speech aware"),
        "edl": N_("EDL file name"),
        "timemap": N_("Time map file name"),
    },
    "export": {},
}

# the words of the fixed choice lists; the platform names are proper names and stay as they are
CHOICE_LABELS: dict[str, str] = {
    "audio": N_("Audio"),
    "duration": N_("Duration"),
    "average": N_("Average"),
    "sampled": N_("Sampled"),
    "off": N_("Off"),
}

# ---- error.kind → one template (L3). 6 refusals (nothing ran) + 8 failures (rolled back) ------------------------
ERROR_TEMPLATES: dict[str, str] = {
    "malformed_request": N_("The request could not be read."),
    "unknown_operation": N_("The operation “{op}” is not available."),
    "unknown_param": N_("The operation “{op}” has no setting “{key}”."),
    "bad_param": N_("The setting “{key}” of “{op}” has an invalid value."),
    "path_rejected": N_("A file or folder was not accepted. See the details."),
    "limit": N_("A limit was exceeded or something required is missing. See the details."),
    "failed": N_("The operation failed. The source files are unchanged."),
    "verification_failed": N_("The result did not pass the check. See the details."),
    "timeout": N_("The operation took too long and was stopped."),
    "cancelled": N_("The operation was canceled. No output file was written."),
    "missing_tool": N_("FFmpeg or ffprobe was not found."),
    "malformed_output": N_("The answer of the tool could not be read, or the output file is missing."),
    "source_changed": N_("A source file changed during the run. Nothing was written."),
    "resource_limit": N_("The operation used too much memory and was stopped."),
}
GENERIC_ERROR = N_("The operation did not complete.")

# ---- doctor (L4): the check ids are the stable codes -----------------------------------------------------------
DOCTOR_LABELS: dict[str, str] = {
    "skill.dir": N_("Skill folder"),
    "skill.pin": N_("Skill version"),
    "skill.scripts": N_("Skill scripts"),
    "skill.review": N_("Quarterly review of the skill version"),
    "ffmpeg.own": N_("CFA4's own FFmpeg"),
    "ffprobe.present": N_("Media inspection tool (ffprobe)"),
    "ffmpeg.version": N_("FFmpeg version"),
    "ffmpeg.license": N_("FFmpeg license"),
    "python.version": N_("Python version"),
}
DOCTOR_STATUS: dict[str, str] = {"ok": N_("OK"), "warn": N_("Warning"), "fail": N_("Failed")}

# ---- job states ------------------------------------------------------------------------------------------------
STATE_LABELS: dict[str, str] = {
    "waiting": N_("Waiting"),
    "running": N_("Running"),
    "done": N_("Done"),
    "cancelled": N_("Canceled"),
    "failed": N_("Failed"),
    "rejected": N_("Refused"),
}
FINAL_STATES = ("done", "cancelled", "failed", "rejected")

MIB = 1 << 20
# what a job asks of the task queue's preview (`tasks.check`): an analysis is light, the rest may use more of the
# machine; the runner itself limits the CPUs and the memory of its process group
NEEDS: dict[str, tuple[int, int]] = {"analysis": (512 * MIB, 1000), "execution": (2048 * MIB, 2000), "verification": (2048 * MIB, 2000)}

DETAILS_LIMIT = 4096
_CONTROL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\ud800-\udfff]")


def need_for(role: object) -> tuple[int, int]:
    """(RAM bytes, thousandths of a CPU) a job of this role asks for; an unknown role asks for the larger."""
    return NEEDS.get(role, NEEDS["execution"]) if isinstance(role, str) else NEEDS["execution"]


def operation_label(op: str) -> str:
    """The translated name of an operation; one the panel does not know shows its identifier."""
    text = OPERATION_LABELS.get(op)
    return tr(text) if text else op


def param_label(op: str, key: str) -> str:
    text = PARAM_LABELS.get(op, {}).get(key)
    return tr(text) if text else key


def choice_label(value: str) -> str:
    text = CHOICE_LABELS.get(value)
    return tr(text) if text else value


def state_label(state: str) -> str:
    text = STATE_LABELS.get(state)
    return tr(text) if text else state


def error_text(kind: object, **subject: object) -> str:
    """The panel's sentence for an ``error.kind`` (``op`` and ``key`` fill the placeholders)."""
    template = ERROR_TEMPLATES.get(kind) if isinstance(kind, str) else None
    if template is None:
        return tr(GENERIC_ERROR)
    names = {"op": "", "key": ""}
    op = subject.get("op")
    key = subject.get("key")
    if isinstance(op, str):
        names["op"] = operation_label(op)
        if isinstance(key, str):
            names["key"] = param_label(op, key)
    elif isinstance(key, str):
        names["key"] = key
    return fmt(template, **names)


def doctor_label(check_id: object) -> str:
    text = DOCTOR_LABELS.get(check_id) if isinstance(check_id, str) else None
    return tr(text) if text else str(check_id)


def doctor_status(status: object) -> str:
    text = DOCTOR_STATUS.get(status) if isinstance(status, str) else None
    return tr(text) if text else str(status)


def details(text: object, limit: int = DETAILS_LIMIT) -> str:
    """A tool's free text for the "Details" field: as it is, English, without control characters, at most
    ``limit`` bytes of UTF-8 (a cut never splits a character); bad encodings become U+FFFD (I18N-6)."""
    if not isinstance(text, str):
        return ""
    clean = _CONTROL.sub("\ufffd", text)
    raw = clean.encode("utf-8")
    if len(raw) <= limit:
        return clean
    return raw[:limit].decode("utf-8", "ignore") + "…"


def utf8_ok(path: str) -> bool:
    """Whether a file name can be sent: a name the file system holds as bytes that are not UTF-8 shows up here
    with lone surrogates or U+FFFD and is refused (``path_rejected``), never converted (L8)."""
    if "\ufffd" in path:  # what Qt makes of bytes that are not UTF-8
        return False
    try:
        path.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


class NumberError(ValueError):
    """A value the panel cannot read as a number."""


def parse_number(text: str, locale: Any) -> float:
    """Read ``text`` with the user's ``QLocale``: no group separators, no exponent, finite (L7).
    ``0,5`` is 0.5 in Hungarian and an error in English, never 5."""
    from PySide6.QtCore import QLocale

    loc = QLocale(locale)
    loc.setNumberOptions(loc.numberOptions() | QLocale.NumberOption.RejectGroupSeparator)
    value, ok = loc.toDouble(text.strip())
    if not ok or not math.isfinite(value) or re.search(r"[eE]", text):
        raise NumberError(text)
    return value


def canonical_number(value: float) -> int | float:
    """The number as the request carries it: JSON takes a plain number, so the locale cannot leak into it."""
    if float(value).is_integer() and abs(value) < 1e15:
        return int(value)
    return value


_TIME = re.compile(r"[0-9:.]+")


def canonical_time(text: str, locale: Any) -> str:
    """A time for ``cut``: seconds, ``mm:ss`` or ``hh:mm:ss.ms``. The locale's decimal sign becomes a point; a text
    with both signs, or with other characters, is refused (``NumberError``)."""
    from PySide6.QtCore import QLocale

    sign = QLocale(locale).decimalPoint()
    value = text.strip()
    if sign != "." and sign in value:
        if "." in value:
            raise NumberError(text)
        value = value.replace(sign, ".")
    if not _TIME.fullmatch(value):
        raise NumberError(text)
    return value


@dataclass
class Job:
    """One row of the Job Monitor."""

    op: str
    inputs: list[str]
    output: str
    id: int | None = None  # set when the run started (until then the job waits for room)
    request: dict[str, Any] = field(default_factory=dict)
    role: str = ""
    state: str = "waiting"
    started: float = 0.0
    finished: float = 0.0
    error_kind: str | None = None
    error_subject: dict[str, str] = field(default_factory=dict)
    detail: str = ""
    committed: list[str] = field(default_factory=list)

    def final(self) -> bool:
        return self.state in FINAL_STATES

    def summary(self) -> str:
        """The sentence under the row: the template of the error kind, or nothing."""
        if self.error_kind is None:
            return ""
        return error_text(self.error_kind, **self.error_subject)

    def apply(self, answer: dict[str, Any], now: float) -> None:
        """Take an engine answer (``mediaOps.run`` or ``mediaOps.status``)."""
        status = answer.get("status")
        if status in ("waiting", "running"):
            self.state = status
            return
        if status == "done":
            self.state = "done"
        elif status == "cancelled":
            self.state = "cancelled"
        elif status == "rejected":
            self.state = "rejected"
        else:
            self.state = "failed"
        self.finished = now
        error = answer.get("error")
        report = answer.get("report")
        outcome = report.get("outcome") if isinstance(report, dict) else None
        if isinstance(report, dict) and isinstance(outcome, dict) and not outcome.get("completed", True):
            error = {"kind": outcome.get("kind"), "message": outcome.get("message")}
            self.detail = details(
                "\n".join(str(x) for x in (outcome.get("message"), outcome.get("skillReason"), report.get("stderrTail")) if x)
            )
        if isinstance(error, dict):
            kind = error.get("kind")
            self.error_kind = kind if isinstance(kind, str) else "failed"
            self.error_subject = {k: v for k, v in error.items() if k in ("op", "key") and isinstance(v, str)}
            if not self.detail:
                self.detail = details(error.get("message"))
        elif self.state in ("failed", "rejected"):
            self.error_kind = "failed"
        if isinstance(report, dict) and isinstance(report.get("committed"), list):
            self.committed = [str(p) for p in report["committed"]]
        if self.error_kind == "cancelled":
            self.state = "cancelled"
            self.error_subject = {}
        elif self.state == "cancelled":
            self.error_kind = "cancelled"
            self.error_subject = {}


def build_request(
    op: dict[str, Any],
    inputs: list[str],
    work_dir: str,
    output: str,
    values: dict[str, Any],
    read_roots: list[str] | None = None,
) -> dict[str, Any]:
    """The ``mediaOps.run`` request. ``values`` are already canonical (numbers, strings, flags); a flag that is
    off is left out, an empty text is left out. Paths are sent exactly as given (L8)."""
    params = {k: v for k, v in values.items() if v is not False and v not in ("", None)}
    request: dict[str, Any] = {
        "operation": op["operation"],
        "inputs": list(inputs),
        "params": params,
        "readRoots": read_roots if read_roots is not None else sorted({_parent(p) for p in inputs}),
        "workDir": work_dir,
    }
    if output:
        request["output"] = output
    return request


def _parent(path: str) -> str:
    head = path.rsplit("/", 1)[0]
    return head or "/"
