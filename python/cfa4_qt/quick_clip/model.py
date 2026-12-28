"""The quick mode's data, without Qt (Quick Clip F1, F2 captions and framing, F3 clip suggestions, F4
Fit-to-Clip, CFA4-CFA3-CREATIVE-001 0.4 §2–§5).

Everything shown in the quick-mode window comes from the engine's ``quickClip.state``; this module
turns that reply into plain values (a malformed or hostile reply gives an empty state, never an
exception) and works out the engine requests of the simplified timeline. The edits themselves
are the engine's existing timeline commands (``sequence.addEdit``, ``edit.rippleDelete``,
``timeline.move``), so undo, the control channel and agents see the same edits.
"""

from __future__ import annotations

import re

from dataclasses import dataclass, field
from typing import Any

from ..i18n import N_

TICKS_PER_SECOND = 254_016_000_000
# the step list on the right, in order (the engine's quick_clip::STEPS)
STEP_LABELS: dict[str, str] = {
    "trim": N_("Trim"),
    "captions": N_("Captions"),
    "audio": N_("Audio"),
    "export": N_("Export"),
}
ASPECTS: tuple[str, ...] = ("9:16", "1:1", "4:5", "16:9")
# the Fit-to-Clip modes (the engine's quick_clip_fit::MODES), the default first
FIT_MODES: dict[str, str] = {
    "pace": N_("Adjust speaking pace (0.85–1.15×)"),
    "text": N_("Suggest a shorter text"),
    "video": N_("Stretch the video"),
    "original": N_("Original timing"),
}
# the caption styles (the engine's quick_clip_captions::STYLES), the default first
CAPTION_STYLES: dict[str, str] = {
    "bold": N_("White, outlined"),
    "boxed": N_("White on a dark box"),
    "yellow": N_("Yellow, outlined"),
}
# the reveal presets (the engine's quick_clip_reveal::REVEALS), the default first
REVEAL_PRESETS: dict[str, str] = {
    "wordByWord": N_("Word by word"),
    "typewriter": N_("Typewriter"),
    "pop": N_("Pop"),
    "scramble": N_("Scramble"),
    "none": N_("No reveal"),
}
# the sticker styles and places (quick_clip_reveal::STICKER_STYLES, STICKER_PLACES), the default first
STICKER_STYLES: dict[str, str] = {
    "badge": N_("Yellow badge"),
    "bubble": N_("White bubble"),
    "outline": N_("Outlined text"),
}
STICKER_PLACES: dict[str, str] = {
    "center": N_("In the center"),
    "top": N_("Near the top"),
    "bottom": N_("Near the bottom"),
}
# the longest sticker text the engine accepts (quick_clip_reveal::MAX_STICKER_TEXT)
MAX_STICKER_TEXT = 40
# the split-screen layouts (the engine's quickClip.splitScreen), the default first
SPLIT_LAYOUTS: dict[str, str] = {
    "stacked": N_("Top and bottom"),
    "sideBySide": N_("Side by Side"),
}
# the target lengths of the clip suggestions in seconds (the engine's quick_clip_suggest::LENGTHS),
# the default first
SUGGEST_LENGTHS: tuple[int, ...] = (30, 15, 60)
# why a stretch is suggested (the engine's reason codes), in the engine's order
SUGGEST_REASONS: dict[str, str] = {
    "length": N_("close to the length"),
    "boundaries": N_("whole sentences"),
    "flow": N_("few pauses"),
    "energy": N_("lively"),
    "keywords": N_("keywords"),
}
# at most this many keywords go to the engine (its limit)
MAX_KEYWORDS = 32
DEFAULT_ZONE = "tiktok"
# files the window takes from a drop or the Open dialog; anything else is left to the engine,
# which says what it cannot read
PROJECT_SUFFIX = ".fcproj"


def _int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


@dataclass(frozen=True)
class Clip:
    """One clip of the quick clip's first video track."""

    clip: int
    item: int
    name: str
    start: int
    duration: int

    @property
    def end(self) -> int:
        return self.start + self.duration


@dataclass(frozen=True)
class Narration:
    """One narration clip of the quick clip, with the video clip under its start."""

    clip: int
    start: int
    duration: int
    speech: int
    text: str
    pace: float
    target: int | None
    target_duration: int | None

    @property
    def fits(self) -> bool:
        """Whether the speech ends inside the clip under it (no clip under it: unknown, False)."""
        return self.target_duration is not None and self.speech <= self.target_duration


@dataclass(frozen=True)
class CaptionLine:
    """One caption of the quick clip's own caption track."""

    caption: int
    start: int
    duration: int
    text: str


@dataclass(frozen=True)
class Suggestion:
    """One clip suggestion (``quickClip.suggestClips``): a stretch of the quick clip and why."""

    rank: int
    start: int
    end: int
    score: int
    text: str
    reasons: tuple[str, ...]
    keyword_hits: tuple[str, ...]

    @property
    def duration(self) -> int:
        return self.end - self.start


@dataclass(frozen=True)
class Dub:
    """The ``dub`` entry of a ``quickClip.state`` reply (F4 Quick Dub)."""

    track: int
    voice: str
    language: str
    clips: int


@dataclass(frozen=True)
class MadeVariant:
    """One entry of the ``variants`` list of a ``quickClip.state`` reply (F5)."""

    sequence: int
    name: str


@dataclass(frozen=True)
class Voice:
    """A narration voice of a ``tts.voices`` reply."""

    id: str
    name: str
    language: str
    installed: bool


@dataclass(frozen=True)
class QuickState:
    """A ``quickClip.state`` reply."""

    mode: str = "editor"
    sequence: int | None = None
    name: str = ""
    width: int = 0
    height: int = 0
    aspect: str | None = None
    duration: int = 0
    clips: tuple[Clip, ...] = ()
    narrations: tuple[Narration, ...] = ()
    caption_track: int | None = None
    caption_style: str | None = None
    captions: tuple[CaptionLine, ...] = ()
    # what the quick clip's Auto Reframe follows: "face", "saliency", or None without Auto Reframe
    reframe_subject: str | None = None
    # the media of the quick clip's sound that has no transcript yet (clip suggestions need one)
    untranscribed: tuple[int, ...] = ()
    # the shots of a quick clip made from a reference video (F3), None when it was not
    template_shots: tuple[int, ...] | None = None
    # the quick clip's dub (F4 Quick Dub), None when it has none
    dub: Dub | None = None
    # the languages a translation engine can dub into (empty: only the transcript's own language)
    dub_languages: tuple[str, ...] = ()
    # the variants made from the quick clip (F5), oldest first
    variants: tuple[MadeVariant, ...] = ()
    steps: tuple[tuple[str, bool], ...] = field(default_factory=lambda: tuple((s, True) for s in STEP_LABELS))

    def step_enabled(self, step: str) -> bool:
        return any(s == step and on for s, on in self.steps)


def parse_state(result: Any) -> QuickState:
    """The state of a ``quickClip.state`` (or ``quickClip.open``) reply; anything malformed is
    left out, and a reply that is not an object gives the empty state."""
    if not isinstance(result, dict):
        return QuickState()
    clips: list[Clip] = []
    for c in _list(result.get("clips")):
        if not isinstance(c, dict):
            continue
        clip, item, start, duration = (_int(c.get(k)) for k in ("clip", "item", "start", "duration"))
        if clip is None or item is None or start is None or duration is None or duration < 0:
            continue
        name = c.get("name")
        clips.append(Clip(clip, item, name if isinstance(name, str) else "", start, duration))
    clips.sort(key=lambda c: (c.start, c.clip))
    narrations = parse_narrations(result.get("narrations"))
    track, style, captions = parse_captions(result.get("captions"))
    steps: list[tuple[str, bool]] = []
    for s in _list(result.get("steps")):
        if isinstance(s, dict) and s.get("id") in STEP_LABELS:
            steps.append((str(s["id"]), s.get("enabled") is True))
    aspect = result.get("aspect")
    name = result.get("name")
    mode = result.get("mode")
    return QuickState(
        mode=mode if mode in ("quickClip", "editor") else "editor",
        sequence=_int(result.get("sequence")),
        name=name if isinstance(name, str) else "",
        width=max(_int(result.get("width")) or 0, 0),
        height=max(_int(result.get("height")) or 0, 0),
        aspect=aspect if isinstance(aspect, str) and aspect in ASPECTS else None,
        duration=max(_int(result.get("duration")) or 0, 0),
        clips=tuple(clips),
        narrations=narrations,
        caption_track=track,
        caption_style=style,
        captions=captions,
        reframe_subject=subject if (subject := result.get("reframeSubject")) in ("face", "saliency") else None,
        template_shots=parse_template(result.get("template")),
        dub=parse_dub(result.get("dub")),
        dub_languages=tuple(
            code for code in _list(result.get("dubLanguages")) if isinstance(code, str) and _LANGUAGE.fullmatch(code)
        ),
        untranscribed=tuple(
            i for i in (_int(v) for v in _list(result.get("untranscribed"))) if i is not None and i >= 0
        ),
        variants=parse_variants(result.get("variants")),
        steps=tuple(steps) if steps else QuickState().steps,
    )


def _number(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, int | float):
        return None
    f = float(value)
    return f if f == f and abs(f) != float("inf") else None


def parse_narrations(value: Any) -> tuple[Narration, ...]:
    """The ``narrations`` of a ``quickClip.state`` reply; malformed entries are left out."""
    out: list[Narration] = []
    for n in _list(value):
        if not isinstance(n, dict):
            continue
        clip, start, duration, speech = (_int(n.get(k)) for k in ("clip", "start", "duration", "speechDuration"))
        pace = _number(n.get("pace"))
        if clip is None or start is None or duration is None or speech is None or pace is None:
            continue
        if duration < 0 or speech < 0:
            continue
        text = n.get("text")
        target_duration = _int(n.get("targetDuration"))
        out.append(
            Narration(
                clip,
                start,
                duration,
                speech,
                text if isinstance(text, str) else "",
                pace,
                _int(n.get("target")),
                target_duration if target_duration is not None and target_duration >= 0 else None,
            )
        )
    out.sort(key=lambda n: (n.start, n.clip))
    return tuple(out)


def parse_captions(value: Any) -> tuple[int | None, str | None, tuple[CaptionLine, ...]]:
    """The ``captions`` of a ``quickClip.state`` reply: the quick mode's caption track, its style
    and its captions in time order; (None, None, ()) when there is none or it is malformed."""
    if not isinstance(value, dict):
        return None, None, ()
    track = _int(value.get("track"))
    if track is None:
        return None, None, ()
    style = value.get("style")
    lines: list[CaptionLine] = []
    for c in _list(value.get("items")):
        if not isinstance(c, dict):
            continue
        caption, start, duration = (_int(c.get(k)) for k in ("caption", "start", "duration"))
        text = c.get("text")
        if caption is None or start is None or duration is None or duration < 0 or not isinstance(text, str):
            continue
        lines.append(CaptionLine(caption, start, duration, text))
    lines.sort(key=lambda c: (c.start, c.caption))
    return track, style if isinstance(style, str) and style in CAPTION_STYLES else None, tuple(lines)


def captions_request(style: str, model: str | None = None) -> tuple[str, dict[str, Any]]:
    """The ``quickClip.captions`` request: transcribe what has no transcript yet and caption it in
    ``style`` (an unknown style falls back to the default); ``model`` is the speech model the user
    just downloaded, if any."""
    params: dict[str, Any] = {"style": style if style in CAPTION_STYLES else next(iter(CAPTION_STYLES))}
    if model:
        params["model"] = model
    return "quickClip.captions", params


def caption_text_request(line: CaptionLine, text: str) -> tuple[str, dict[str, Any]] | None:
    """The ``captions.setText`` request for an edited caption, or None when nothing changed (or the
    text is empty: deleting a caption is the full editor's job)."""
    text = text.strip()
    if not text or text == line.text:
        return None
    return "captions.setText", {"caption": line.caption, "text": text}


def reveal_request(preset: str, on_beat: bool) -> tuple[str, dict[str, Any]]:
    """The ``quickClip.reveal`` request: every text of the quick clip revealed with ``preset`` (an
    unknown preset falls back to the default), started on the next beat when ``on_beat``."""
    return "quickClip.reveal", {
        "preset": preset if preset in REVEAL_PRESETS else next(iter(REVEAL_PRESETS)),
        "onBeat": bool(on_beat),
    }


def sticker_request(text: str, style: str, place: str) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.sticker`` request at the playhead; None for a text the engine would refuse
    (empty, too long or more than one line). Unknown styles and places fall back to the defaults."""
    text = text.strip()
    if not text or len(text) > MAX_STICKER_TEXT or any(not c.isprintable() for c in text):
        return None
    return "quickClip.sticker", {
        "text": text,
        "style": style if style in STICKER_STYLES else next(iter(STICKER_STYLES)),
        "position": place if place in STICKER_PLACES else next(iter(STICKER_PLACES)),
    }


def fit_request(narration: Narration, mode: str, text: str | None = None) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.fitToClip`` request for ``narration`` in ``mode``; ``text`` only for the
    text mode's Apply (the suggestion as the user confirmed it). None for an unknown mode."""
    if mode not in FIT_MODES:
        return None
    params: dict[str, Any] = {"clip": narration.clip, "mode": mode}
    if narration.target is not None:
        params["target"] = narration.target
    if mode == "text" and text is not None:
        params["text"] = text
    return "quickClip.fitToClip", params


def seconds_label(ticks: int) -> str:
    """A length as seconds with one decimal (``12.5 s``)."""
    return f"{max(ticks, 0) / TICKS_PER_SECOND:.1f} s"


def clip_at(clips: tuple[Clip, ...], time: int) -> int | None:
    """The index of the clip under ``time`` (a clip's end belongs to the next one)."""
    return next((i for i, c in enumerate(clips) if c.start <= time < c.end), None)


def swap_moves(clips: tuple[Clip, ...], index: int, direction: int) -> list[dict[str, Any]] | None:
    """``timeline.move`` moves that swap clip ``index`` with its neighbour (``direction`` -1:
    earlier, +1: later), or None when there is no neighbour. The pair keeps its span: the later
    clip starts where the earlier one started, the earlier one ends where the later one ended, so
    a gap between them stays where it was in size."""
    other = index + direction
    if direction not in (-1, 1) or not (0 <= index < len(clips)) or not (0 <= other < len(clips)):
        return None
    first, second = sorted((clips[index], clips[other]), key=lambda c: c.start)
    return [
        {"clip": second.clip, "track": "V1", "time": first.start},
        {"clip": first.clip, "track": "V1", "time": second.end - first.duration},
    ]


def launch_request(files: list[str]) -> tuple[str, dict[str, Any]]:
    """The engine request that starts the quick mode for the files of ``--quick-clip``: with
    media, a new quick clip from them; without (or with only a project, which the engine opened
    at start), the project's quick clip or a new empty one."""
    media = [f for f in files if f and not f.lower().endswith(PROJECT_SUFFIX)]
    if media:
        return "quickClip.newFromMedia", {"paths": media}
    return "quickClip.open", {}


def split_request(layout: str, clip: int | None) -> tuple[str, dict[str, Any]]:
    """The ``quickClip.splitScreen`` request: the chosen clip as a two-shot (none: the clip under
    the playhead), in a known layout (anything else: the default)."""
    params: dict[str, Any] = {"layout": layout if layout in SPLIT_LAYOUTS else next(iter(SPLIT_LAYOUTS))}
    if clip is not None:
        params["clips"] = [clip]
    return "quickClip.splitScreen", params


def face_model_plan(record: Any) -> str:
    """What following faces needs first, from a ``face.model`` reply: ``"ready"`` (the model is
    downloaded and this build runs it), ``"download"`` (the licence and the download first) or
    ``"unavailable"`` (this build cannot run or fetch it: Auto Reframe keeps the saliency centre)."""
    if not isinstance(record, dict) or record.get("detectorAvailable") is not True:
        return "unavailable"
    if record.get("installed") is True:
        return "ready"
    return "download" if record.get("downloadAvailable") is True else "unavailable"


def suggest_request(length: int, keywords: str) -> tuple[str, dict[str, Any]]:
    """The ``quickClip.suggestClips`` request: a known target length (anything else: the default)
    and the keywords typed, split at commas and spaces (at most the engine's limit)."""
    params: dict[str, Any] = {"length": length if length in SUGGEST_LENGTHS else SUGGEST_LENGTHS[0]}
    words: list[str] = []
    for w in keywords.replace(",", " ").split():
        w = w[:64]
        if w and w not in words:
            words.append(w)
    if words:
        params["keywords"] = words[:MAX_KEYWORDS]
    return "quickClip.suggestClips", params


def parse_suggestions(result: Any) -> tuple[Suggestion, ...]:
    """The suggestions of a ``quickClip.suggestClips`` reply, best first; malformed entries (and a
    reply that is not an object) are left out."""
    if not isinstance(result, dict):
        return ()
    out: list[Suggestion] = []
    for c in _list(result.get("suggestions")):
        if not isinstance(c, dict):
            continue
        rank, start, end, score = (_int(c.get(k)) for k in ("rank", "start", "end", "score"))
        if rank is None or start is None or end is None or score is None or start < 0 or end <= start:
            continue
        text = c.get("text")
        reasons = tuple(r for r in _list(c.get("reasons")) if isinstance(r, str) and r in SUGGEST_REASONS)
        hits = tuple(h for h in _list(c.get("keywordHits")) if isinstance(h, str))
        out.append(
            Suggestion(rank, start, end, min(max(score, 0), 100), text if isinstance(text, str) else "", reasons, hits)
        )
    out.sort(key=lambda c: (c.rank, c.start))
    return tuple(out)


def apply_suggestion_request(suggestion: Suggestion) -> tuple[str, dict[str, Any]]:
    """The ``quickClip.applySuggestion`` request: keep only this stretch (one undo step)."""
    return "quickClip.applySuggestion", {"start": suggestion.start, "end": suggestion.end}


def parse_template(value: Any) -> tuple[int, ...] | None:
    """The shots of the ``template`` of a ``quickClip.state`` reply (F3, a quick clip made from a
    reference video), or None when the quick clip is not a template or the entry is malformed."""
    if not isinstance(value, dict) or not isinstance(value.get("shots"), list):
        return None
    return tuple(c for c in (_int(v) for v in value["shots"]) if c is not None and c >= 0)


def template_request(path: str, aspect: str) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.templateFromReference`` request for a reference video (None without a path);
    an unknown aspect is left to the engine's default."""
    if not path:
        return None
    params: dict[str, Any] = {"path": path}
    if aspect in ASPECTS:
        params["aspect"] = aspect
    return "quickClip.templateFromReference", params


def replace_shot_request(clip: int | None, path: str) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.replaceShot`` request: the chosen shot takes the file's picture (None without
    a shot or a path)."""
    if clip is None or not path:
        return None
    return "quickClip.replaceShot", {"clip": clip, "path": path}


# What Quick Dub does with the original speech, the default first, and how the window names it.
DUB_ORIGINAL: dict[str, str] = {
    "lower": N_("Lower the original voice"),
    "mute": N_("Mute the original voice"),
    "keep": N_("Keep the original voice"),
}
_LANGUAGE = re.compile(r"[a-z]{2,3}")


def parse_dub(value: Any) -> Dub | None:
    """The ``dub`` entry of a ``quickClip.state`` reply, or None when there is none or it is
    malformed."""
    if not isinstance(value, dict):
        return None
    track, clips = _int(value.get("track")), _int(value.get("clips"))
    voice, language = value.get("voice"), value.get("language")
    if track is None or clips is None or clips < 0 or not isinstance(voice, str) or not isinstance(language, str):
        return None
    return Dub(track, voice, language, clips)


def parse_voices(result: Any) -> tuple[Voice, ...]:
    """The voices of a ``tts.voices`` reply (malformed entries left out)."""
    if not isinstance(result, dict):
        return ()
    out: list[Voice] = []
    for v in _list(result.get("voices")):
        if not isinstance(v, dict):
            continue
        vid, name, language = v.get("id"), v.get("name"), v.get("language")
        if not isinstance(vid, str) or not vid or not isinstance(name, str) or not isinstance(language, str):
            continue
        out.append(Voice(vid, name, language, v.get("installed") is True))
    return tuple(out)


def dub_request(voice: str | None, language: str | None, original: str) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.dub`` request: the voice (None: the engine's default), the language to dub
    into (None: the transcript's own) and what happens to the original voice (None for an unknown
    choice)."""
    if original not in DUB_ORIGINAL:
        return None
    params: dict[str, Any] = {"original": original}
    if voice:
        params["voice"] = voice
    if language:
        if not _LANGUAGE.fullmatch(language):
            return None
        params["language"] = language
    return "quickClip.dub", params


# the status bar's activity indicator (F4): what runs now, else whether the last command failed
ACTIVITY_LABELS: dict[str, str] = {
    "transcribing": N_("TRANSCRIPT"),
    "generating": N_("GENERATING"),
    "error": N_("ERROR"),
}


@dataclass
class Activity:
    """The quick-mode window's activity: transcription (speech to text) and generation (narration
    and dub voices) can run at once; a running one is shown before an earlier error, transcription
    before generation. An error stays until the next command starts or succeeds."""

    running: dict[str, int] = field(default_factory=lambda: {"transcribing": 0, "generating": 0})
    error: str | None = None

    def start(self, kind: str) -> None:
        if kind in self.running:
            self.running[kind] += 1
            self.error = None

    def finish(self, kind: str, error: str | None = None) -> None:
        """One ``kind`` job ended; ``error`` is its message when it failed."""
        if kind in self.running and self.running[kind] > 0:
            self.running[kind] -= 1
        self.error = error if error else None

    def fail(self, message: str) -> None:
        """A command outside the running jobs failed."""
        self.error = message or "?"

    def succeed(self) -> None:
        self.error = None

    @property
    def state(self) -> str:
        """``transcribing``, ``generating``, ``error`` or ``""`` (nothing to show)."""
        for kind in ("transcribing", "generating"):
            if self.running.get(kind, 0) > 0:
                return kind
        return "error" if self.error is not None else ""


# ----- variants (F5) -----
# the columns of the variant table, in order
VARIANT_COLUMNS: tuple[str, ...] = (
    N_("Name"),
    N_("Hook"),
    N_("Call to action"),
    N_("Narrator"),
    N_("Language"),
    N_("Aspect"),
)
# the engine's quick_clip_variants limits
MAX_VARIANTS = 20
MAX_VARIANT_TEXT = 300


def parse_variants(value: Any) -> tuple[MadeVariant, ...]:
    """The ``variants`` of a ``quickClip.state`` reply (malformed entries left out)."""
    out: list[MadeVariant] = []
    for v in _list(value):
        if not isinstance(v, dict):
            continue
        seq, name = _int(v.get("sequence")), v.get("name")
        if seq is not None and isinstance(name, str):
            out.append(MadeVariant(seq, name))
    return tuple(out)


@dataclass(frozen=True)
class VariantRow:
    """One row of the variant table as the user filled it in (empty text: not asked for)."""

    name: str = ""
    hook: str = ""
    cta: str = ""
    voice: str | None = None
    language: str | None = None
    aspect: str | None = None


def variants_request(rows: list[VariantRow], export: bool) -> tuple[str, dict[str, Any]] | None:
    """The ``quickClip.variants`` request for the table's rows (blank rows left out); None when
    no row is left, there are too many, or a text is too long (the engine would refuse it)."""
    out: list[dict[str, Any]] = []
    for r in rows:
        row: dict[str, Any] = {}
        for key, text in (("name", r.name), ("hook", r.hook), ("cta", r.cta)):
            text = text.strip()
            if len(text) > MAX_VARIANT_TEXT:
                return None
            if text:
                row[key] = text
        if r.voice:
            row["voice"] = r.voice
        if r.language:
            if not _LANGUAGE.fullmatch(r.language):
                return None
            row["language"] = r.language
        if r.aspect:
            if r.aspect not in ASPECTS:
                return None
            row["aspect"] = r.aspect
        if row:
            out.append(row)
    if not out or len(out) > MAX_VARIANTS:
        return None
    return "quickClip.variants", {"variants": out, "export": export}
