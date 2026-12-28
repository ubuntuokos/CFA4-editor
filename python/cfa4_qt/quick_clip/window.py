"""The quick-mode window (Quick Clip F1, CFA4-CFA3-CREATIVE-001 0.4 §2): a short vertical video
in one window, without the full editor.

The window borrows the full editor's Program monitor while it is open (the same widget, with its
playback, frames and overlays), shows it with the social safe zone on, and gives it back when the
user goes to the full editor. Around it: Open / drop, the aspect choice, a one-track timeline of the
quick clip's clips (cut, delete, order) with its framing (follow faces, split screen; F2) and its clip
suggestions (F3: stretches of a target length found in the transcript, played before one is kept) and its
template from a reference video (F3: the reference's shots and beats, each shot then given the user's own
picture), the step
list (Trim → Captions → Audio → Export; F1 enables Trim and Export, F2 the Captions step, F4 the Audio step
with Fit-to-Clip) and the way to the full editor. Every edit is an existing engine command; the
window reads ``quickClip.state`` after each one, so it never keeps its own copy of the project.
Every interactive widget has an automation id (``quickClip.*``).
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any, Protocol

from PySide6.QtCore import QPoint, Qt, QTimer, Signal
from PySide6.QtGui import QCloseEvent, QDragEnterEvent, QDropEvent
from PySide6.QtWidgets import (
    QAbstractButton,
    QCheckBox,
    QComboBox,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPlainTextEdit,
    QPushButton,
    QSplitter,
    QStackedWidget,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..engine import EngineClient
from ..i18n import N_, fmt, tr
from .model import (
    ACTIVITY_LABELS,
    ASPECTS,
    CAPTION_STYLES,
    DUB_ORIGINAL,
    DEFAULT_ZONE,
    FIT_MODES,
    MAX_STICKER_TEXT,
    MAX_VARIANTS,
    REVEAL_PRESETS,
    SPLIT_LAYOUTS,
    STICKER_PLACES,
    STICKER_STYLES,
    STEP_LABELS,
    SUGGEST_LENGTHS,
    SUGGEST_REASONS,
    VARIANT_COLUMNS,
    Activity,
    CaptionLine,
    Narration,
    QuickState,
    Suggestion,
    VariantRow,
    apply_suggestion_request,
    caption_text_request,
    captions_request,
    reveal_request,
    sticker_request,
    clip_at,
    dub_request,
    face_model_plan,
    fit_request,
    parse_state,
    parse_suggestions,
    parse_voices,
    replace_shot_request,
    seconds_label,
    split_request,
    suggest_request,
    swap_moves,
    template_request,
    variants_request,
)

MEDIA_FILTER = (
    "Video and audio (*.mp4 *.mov *.mkv *.webm *.avi *.mxf *.m4v *.mts *.m2ts *.wav *.mp3 *.flac *.m4a);;All files (*)"
)
CLIP_ROLE = Qt.ItemDataRole.UserRole
ZONES: tuple[tuple[str, str], ...] = (
    ("tiktok", "TikTok"),
    ("reels", "Instagram Reels"),
    ("shorts", "YouTube Shorts"),
    ("", N_("Off")),
)


class Host(Protocol):
    """What the window needs from the full editor's window (``MainWindow``)."""

    engine: EngineClient

    def borrow_program_monitor(self) -> QWidget | None: ...

    def return_program_monitor(self, monitor: QWidget) -> None: ...

    def set_program_safe_zone(self, zone: str) -> None: ...

    def program_playhead(self) -> int: ...

    def open_quick_export_at(self, at: QPoint) -> None: ...

    def place_files(self, paths: list[str], time: int, track: Any) -> None: ...

    def leave_quick_clip(self) -> None: ...

    def schedule_refresh(self) -> None: ...

    def quit_from_quick_clip(self) -> None: ...

    def play_tts_preview(self) -> None: ...

    def play_program_range(self, start: int, end: int) -> None: ...


class QuickClipWindow(QWidget):
    """Load, preview, cut and export a short vertical clip."""

    message = Signal(str)

    def __init__(self, host: Host, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.host = host
        self.engine = host.engine
        self.setObjectName("quickClip.window")
        self.setWindowTitle(f"CFA4 — {tr('Quick Clip')}")
        self.setAcceptDrops(True)
        self.state = QuickState()
        self.monitor: QWidget | None = None
        self._quitting = False
        self._refresh_due = False
        self._transcribing = False
        self.activity = Activity()
        self.suggestions: tuple[Suggestion, ...] = ()
        # the quick clip (sequence, length) the suggestions were found in: an edit makes them stale
        self._suggested_for: tuple[int | None, int] | None = None

        # ----- top bar -----
        self.open_button = self._button("quickClip.openMedia", tr("Open…"), self.choose_media)
        self.title = QLabel(self)
        self.title.setObjectName("quickClip.title")
        self.aspect = QComboBox(self)
        self.aspect.setObjectName("quickClip.aspect")
        for a in ASPECTS:
            self.aspect.addItem(a, a)
        self.aspect.activated.connect(self._aspect_chosen)
        self.zone = QComboBox(self)
        self.zone.setObjectName("quickClip.safeZone")
        for key, label in ZONES:
            self.zone.addItem(tr(label) if not key else label, key)
        self.zone.activated.connect(lambda _i: self.host.set_program_safe_zone(str(self.zone.currentData() or "")))
        self.editor_button = self._button("quickClip.openInEditor", tr("Open in Full Editor"), self.open_in_editor)
        top = QHBoxLayout()
        top.addWidget(self.open_button)
        top.addWidget(self.title, 1)
        top.addWidget(QLabel(tr("Aspect"), self))
        top.addWidget(self.aspect)
        top.addWidget(QLabel(tr("Social Safe Zones"), self))
        top.addWidget(self.zone)
        top.addWidget(self.editor_button)

        # ----- preview (the borrowed Program monitor) -----
        self.preview = QWidget(self)
        self.preview.setObjectName("quickClip.preview")
        self.preview_layout = QVBoxLayout(self.preview)
        self.preview_layout.setContentsMargins(0, 0, 0, 0)
        self.drop_hint = QLabel(tr("Drag video files here, or click Open"), self.preview)
        self.drop_hint.setObjectName("quickClip.dropHint")
        self.drop_hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.drop_hint.setWordWrap(True)
        self.preview_layout.addWidget(self.drop_hint)

        # ----- steps -----
        self.steps = QListWidget(self)
        self.steps.setObjectName("quickClip.steps")
        self.steps.setMaximumHeight(120)
        for sid, label in STEP_LABELS.items():
            item = QListWidgetItem(tr(label))
            item.setData(CLIP_ROLE, sid)
            self.steps.addItem(item)
        self.steps.currentRowChanged.connect(self._step_chosen)
        self.pages = QStackedWidget(self)
        self.pages.setObjectName("quickClip.stepPages")
        self.pages.addWidget(self._trim_page())
        self.pages.addWidget(self._captions_page())
        self.pages.addWidget(self._audio_page())
        self.pages.addWidget(self._export_page())
        side = QWidget(self)
        side_layout = QVBoxLayout(side)
        side_layout.setContentsMargins(0, 0, 0, 0)
        side_layout.addWidget(self.steps)
        side_layout.addWidget(self.pages, 1)

        # ----- one-track timeline -----
        self.clips = QListWidget(self)
        self.clips.setObjectName("quickClip.timeline")
        self.clips.setFlow(QListWidget.Flow.LeftToRight)
        self.clips.setWrapping(False)
        self.clips.setMaximumHeight(72)
        self.clips.currentRowChanged.connect(self._clip_chosen)
        self.length = QLabel(self)
        self.length.setObjectName("quickClip.length")
        self.status = QLabel(self)
        self.status.setObjectName("quickClip.status")
        self.status.setWordWrap(True)
        # the status bar's activity indicator (F4): TRANSCRIPT, GENERATING or ERROR
        self.activity_label = QLabel(self)
        self.activity_label.setObjectName("quickClip.activity")
        self.activity_label.setStyleSheet("font-weight: bold")

        split = QSplitter(Qt.Orientation.Horizontal, self)
        split.setObjectName("quickClip.split")
        split.addWidget(self.preview)
        split.addWidget(side)
        split.setStretchFactor(0, 3)
        split.setStretchFactor(1, 1)
        layout = QVBoxLayout(self)
        layout.addLayout(top)
        layout.addWidget(split, 1)
        bottom = QHBoxLayout()
        bottom.addWidget(self.clips, 1)
        bottom.addWidget(self.length)
        layout.addLayout(bottom)
        status_row = QHBoxLayout()
        status_row.addWidget(self.status, 1)
        status_row.addWidget(self.activity_label)
        layout.addLayout(status_row)
        self._show_activity()
        self.steps.setCurrentRow(0)
        self._refresh_timer = QTimer(self, singleShot=True, interval=40)
        self._refresh_timer.timeout.connect(self.refresh)
        self.show_state(self.state)

    # ----- building -----
    def _button(self, oid: str, text: str, slot: Callable[[], None]) -> QPushButton:
        b = QPushButton(text, self)
        b.setObjectName(oid)
        b.clicked.connect(lambda _c=False: slot())
        return b

    def _trim_page(self) -> QWidget:
        page = QWidget(self)
        page.setObjectName("quickClip.trimPage")
        self.cut_button = self._button("quickClip.cut", tr("Cut at Playhead"), self.cut)
        self.delete_button = self._button("quickClip.delete", tr("Delete"), self.delete_clip)
        self.earlier_button = self._button("quickClip.moveEarlier", tr("Move Earlier"), lambda: self.move_clip(-1))
        self.later_button = self._button("quickClip.moveLater", tr("Move Later"), lambda: self.move_clip(1))
        # framing (F2): Auto Reframe follows faces (YuNet), two speakers in a split screen
        self.follow_faces = QCheckBox(tr("Follow faces"), page)
        self.follow_faces.setObjectName("quickClip.followFaces")
        self.follow_faces.setToolTip(tr("Auto Reframe keeps a face in the picture instead of the busiest area"))
        self.follow_faces.clicked.connect(self.set_follow_faces)
        self.split_layout = QComboBox(page)
        self.split_layout.setObjectName("quickClip.splitLayout")
        for key, label in SPLIT_LAYOUTS.items():
            self.split_layout.addItem(tr(label), key)
        self.split_button = self._button("quickClip.splitScreen", tr("Split Screen"), self.split_screen)
        self.split_button.setToolTip(
            tr("Two speakers in the two halves: the chosen clip (a two-shot) or the clip under the playhead")
        )
        v = QVBoxLayout(page)
        for b in (self.cut_button, self.delete_button, self.earlier_button, self.later_button):
            v.addWidget(b)
        v.addSpacing(8)
        v.addWidget(self.follow_faces)
        split_row = QHBoxLayout()
        split_row.addWidget(self.split_layout, 1)
        split_row.addWidget(self.split_button)
        v.addLayout(split_row)
        v.addSpacing(8)
        template_row = QHBoxLayout()
        self.template_button = self._button(
            "quickClip.templateFromReference", tr("Template from Reference…"), self.template_from_reference
        )
        self.template_button.setToolTip(
            tr("A video's shots and beats become a skeleton; then give each shot your own picture")
        )
        self.replace_shot_button = self._button("quickClip.replaceShot", tr("Replace Shot…"), self.replace_shot)
        self.replace_shot_button.setToolTip(tr("The chosen shot takes your picture and keeps its place and length"))
        template_row.addWidget(self.template_button)
        template_row.addWidget(self.replace_shot_button)
        v.addLayout(template_row)
        v.addSpacing(8)
        v.addWidget(self._suggest_box(page))
        return page

    def _suggest_box(self, page: QWidget) -> QWidget:
        """Clip suggestions (F3): stretches of the target length found in the transcript; one is
        played first and kept only with Use This Clip (one undo step)."""
        box = QWidget(page)
        box.setObjectName("quickClip.suggestBox")
        self.suggest_length = QComboBox(box)
        self.suggest_length.setObjectName("quickClip.suggestLength")
        for seconds in SUGGEST_LENGTHS:
            self.suggest_length.addItem(fmt("{seconds} s", seconds=seconds), seconds)
        self.suggest_keywords = QLineEdit(box)
        self.suggest_keywords.setObjectName("quickClip.suggestKeywords")
        self.suggest_keywords.setPlaceholderText(tr("Keywords (optional)"))
        self.suggest_button = self._button("quickClip.suggestClips", tr("Find Clips"), self.find_clips)
        self.suggest_button.setToolTip(tr("Find stretches of this length in what is said (transcribes the clip first)"))
        self.suggest_status = QLabel(box)
        self.suggest_status.setObjectName("quickClip.suggestStatus")
        self.suggest_status.setWordWrap(True)
        self.suggest_list = QListWidget(box)
        self.suggest_list.setObjectName("quickClip.suggestions")
        self.suggest_list.currentRowChanged.connect(lambda _r: self._update_buttons())
        self.suggest_play_button = self._button("quickClip.playSuggestion", tr("Play"), self.play_suggestion)
        self.suggest_use_button = self._button("quickClip.useSuggestion", tr("Use This Clip"), self.use_suggestion)
        self.suggest_use_button.setToolTip(tr("Keep only this stretch of the quick clip (Undo brings the rest back)"))
        v = QVBoxLayout(box)
        v.setContentsMargins(0, 0, 0, 0)
        v.addWidget(QLabel(tr("Clip Suggestions"), box))
        row = QHBoxLayout()
        row.addWidget(self.suggest_length)
        row.addWidget(self.suggest_keywords, 1)
        v.addLayout(row)
        v.addWidget(self.suggest_button)
        v.addWidget(self.suggest_status)
        v.addWidget(self.suggest_list, 1)
        row = QHBoxLayout()
        row.addWidget(self.suggest_play_button)
        row.addWidget(self.suggest_use_button)
        v.addLayout(row)
        return box

    def _captions_page(self) -> QWidget:
        """Captions (F2): one button transcribes and captions in a phone-readable style; the style
        can be changed afterwards, and a caption's text edited."""
        page = QWidget(self)
        page.setObjectName("quickClip.captionsPage")
        self.caption_style = QComboBox(page)
        self.caption_style.setObjectName("quickClip.captionStyle")
        for style, label in CAPTION_STYLES.items():
            self.caption_style.addItem(tr(label), style)
        self.caption_style.activated.connect(self._caption_style_chosen)
        self.make_captions_button = self._button("quickClip.makeCaptions", tr("Make Captions"), self.make_captions)
        self.captions_status = QLabel(page)
        self.captions_status.setObjectName("quickClip.captionsStatus")
        self.captions_status.setWordWrap(True)
        self.caption_list = QListWidget(page)
        self.caption_list.setObjectName("quickClip.captionList")
        self.caption_list.currentRowChanged.connect(self._caption_chosen)
        self.caption_text = QPlainTextEdit(page)
        self.caption_text.setObjectName("quickClip.captionText")
        self.caption_text.setMaximumHeight(64)
        self.caption_apply_button = self._button("quickClip.applyCaptionText", tr("Apply"), self.apply_caption_text)
        v = QVBoxLayout(page)
        v.addWidget(QLabel(tr("Style"), page))
        v.addWidget(self.caption_style)
        v.addWidget(self.make_captions_button)
        v.addWidget(self.captions_status)
        v.addWidget(self.caption_list, 1)
        v.addWidget(self.caption_text)
        v.addWidget(self.caption_apply_button)
        v.addWidget(self._reveal_box(page))
        return page

    def _reveal_box(self, page: QWidget) -> QWidget:
        """Reveals and stickers (F2): the texts appear on the beat; a sticker is a short text on a
        badge at the playhead. Both stay ordinary, editable text layers."""
        box = QWidget(page)
        box.setObjectName("quickClip.revealBox")
        self.reveal_preset = QComboBox(box)
        self.reveal_preset.setObjectName("quickClip.revealPreset")
        for preset, label in REVEAL_PRESETS.items():
            self.reveal_preset.addItem(tr(label), preset)
        self.reveal_on_beat = QCheckBox(tr("Start on the beat"), box)
        self.reveal_on_beat.setObjectName("quickClip.revealOnBeat")
        self.reveal_on_beat.setChecked(True)
        self.reveal_button = self._button("quickClip.reveal", tr("Reveal Texts"), self.reveal_texts)
        self.sticker_text = QLineEdit(box)
        self.sticker_text.setObjectName("quickClip.stickerText")
        self.sticker_text.setMaxLength(MAX_STICKER_TEXT)
        self.sticker_text.setPlaceholderText(tr("Sticker text, e.g. NEW!"))
        self.sticker_text.textChanged.connect(lambda _t: self._update_buttons())
        self.sticker_style = QComboBox(box)
        self.sticker_style.setObjectName("quickClip.stickerStyle")
        for style, label in STICKER_STYLES.items():
            self.sticker_style.addItem(tr(label), style)
        self.sticker_place = QComboBox(box)
        self.sticker_place.setObjectName("quickClip.stickerPlace")
        for place, label in STICKER_PLACES.items():
            self.sticker_place.addItem(tr(label), place)
        self.sticker_button = self._button("quickClip.sticker", tr("Add Sticker"), self.add_sticker)
        self.reveal_status = QLabel(box)
        self.reveal_status.setObjectName("quickClip.revealStatus")
        self.reveal_status.setWordWrap(True)
        v = QVBoxLayout(box)
        v.setContentsMargins(0, 0, 0, 0)
        v.addWidget(QLabel(tr("Reveals and Stickers"), box))
        row = QHBoxLayout()
        row.addWidget(self.reveal_preset, 1)
        row.addWidget(self.reveal_on_beat)
        v.addLayout(row)
        v.addWidget(self.reveal_button)
        row = QHBoxLayout()
        row.addWidget(self.sticker_text, 1)
        row.addWidget(self.sticker_style)
        row.addWidget(self.sticker_place)
        v.addLayout(row)
        v.addWidget(self.sticker_button)
        v.addWidget(self.reveal_status)
        return box

    def _audio_page(self) -> QWidget:
        """Narration and Fit-to-Clip (F4): add a narration, pick one, fit it to the clip under it."""
        page = QWidget(self)
        page.setObjectName("quickClip.audioPage")
        self.script = QPlainTextEdit(page)
        self.script.setObjectName("quickClip.narrationText")
        self.script.setPlaceholderText(tr("What the narrator says"))
        self.script.setMaximumHeight(80)
        self.add_narration_button = self._button("quickClip.addNarration", tr("Add Narration"), self.add_narration)
        self.narration = QComboBox(page)
        self.narration.setObjectName("quickClip.narration")
        self.narration.activated.connect(lambda _i: self._update_buttons())
        self.fit_mode = QComboBox(page)
        self.fit_mode.setObjectName("quickClip.fitMode")
        for mode, label in FIT_MODES.items():
            self.fit_mode.addItem(tr(label), mode)
        self.fit_button = self._button("quickClip.fitToClip", tr("Fit to Clip"), self.fit_to_clip)
        self.fit_result = QLabel(page)
        self.fit_result.setObjectName("quickClip.fitResult")
        self.fit_result.setWordWrap(True)
        self.suggestion = QPlainTextEdit(page)
        self.suggestion.setObjectName("quickClip.suggestion")
        self.suggestion.setMaximumHeight(80)
        self.listen_button = self._button("quickClip.listen", tr("Listen"), self.listen)
        self.apply_button = self._button("quickClip.applySuggestion", tr("Apply"), self.apply_suggestion)
        self._suggesting_for: int | None = None
        v = QVBoxLayout(page)
        v.addWidget(self.script)
        v.addWidget(self.add_narration_button)
        v.addWidget(QLabel(tr("Narration"), page))
        v.addWidget(self.narration)
        v.addWidget(self.fit_mode)
        v.addWidget(self.fit_button)
        v.addWidget(self.fit_result)
        v.addWidget(self.suggestion)
        row = QHBoxLayout()
        row.addWidget(self.listen_button)
        row.addWidget(self.apply_button)
        v.addLayout(row)
        # Quick Dub (F4): the speech spoken again by a narration voice, sentence by sentence
        self.dub_voice = QComboBox(page)
        self.dub_voice.setObjectName("quickClip.dubVoice")
        self.dub_language = QComboBox(page)
        self.dub_language.setObjectName("quickClip.dubLanguage")
        self.dub_original = QComboBox(page)
        self.dub_original.setObjectName("quickClip.dubOriginal")
        for key, label in DUB_ORIGINAL.items():
            self.dub_original.addItem(tr(label), key)
        self.dub_button = self._button("quickClip.dub", tr("Quick Dub"), self.quick_dub)
        self.dub_status = QLabel(page)
        self.dub_status.setObjectName("quickClip.dubStatus")
        self.dub_status.setWordWrap(True)
        self._dubbing = False
        v.addWidget(QLabel(tr("Quick Dub"), page))
        v.addWidget(self.dub_voice)
        v.addWidget(self.dub_language)
        v.addWidget(self.dub_original)
        v.addWidget(self.dub_button)
        v.addWidget(self.dub_status)
        v.addStretch(1)
        self._show_suggestion(None)
        return page

    def _export_page(self) -> QWidget:
        page = QWidget(self)
        page.setObjectName("quickClip.exportPage")
        self.check_button = self._button("quickClip.export", tr("Check and Export…"), self.check_and_export)
        self.check_result = QLabel(page)
        self.check_result.setObjectName("quickClip.checkResult")
        self.check_result.setWordWrap(True)
        v = QVBoxLayout(page)
        v.addWidget(self.check_button)
        v.addWidget(self.check_result)
        v.addSpacing(8)
        v.addWidget(self._variants_box(page))
        v.addStretch(1)
        return page

    def _variants_box(self, page: QWidget) -> QWidget:
        """Variants (F5): one row per version of the clip (hook, call to action, narrator,
        language, aspect); Make Variants makes them all in one undo step, each its own sequence
        and export."""
        box = QWidget(page)
        box.setObjectName("quickClip.variantsBox")
        self._variant_voices: list[tuple[str, str]] = []
        self.variant_table = QTableWidget(0, len(VARIANT_COLUMNS), box)
        self.variant_table.setObjectName("quickClip.variantTable")
        self.variant_table.setHorizontalHeaderLabels([tr(c) for c in VARIANT_COLUMNS])
        self.variant_table.verticalHeader().setVisible(False)
        self.variant_table.setCornerButtonEnabled(False)
        for corner in self.variant_table.findChildren(QAbstractButton):
            corner.setObjectName("quickClip.variantTableCorner")  # Qt's own select-all button
        self.variant_table.setMinimumHeight(140)
        self.variant_table.itemSelectionChanged.connect(self._update_buttons)
        self.variant_add_button = self._button("quickClip.addVariant", tr("Add Variant"), self.add_variant)
        self.variant_remove_button = self._button("quickClip.removeVariant", tr("Remove Variant"), self.remove_variant)
        self.variant_export = QCheckBox(tr("Queue for export"), box)
        self.variant_export.setObjectName("quickClip.variantExport")
        self.variant_export.setChecked(True)
        self.variant_button = self._button("quickClip.makeVariants", tr("Make Variants"), self.make_variants)
        self.variant_button.setToolTip(
            tr("Every row becomes its own sequence from this clip: the media is shared, only the differences are new")
        )
        self.variant_status = QLabel(box)
        self.variant_status.setObjectName("quickClip.variantStatus")
        self.variant_status.setWordWrap(True)
        v = QVBoxLayout(box)
        v.setContentsMargins(0, 0, 0, 0)
        v.addWidget(QLabel(tr("Variants"), box))
        v.addWidget(self.variant_table, 1)
        row = QHBoxLayout()
        row.addWidget(self.variant_add_button)
        row.addWidget(self.variant_remove_button)
        row.addStretch(1)
        row.addWidget(self.variant_export)
        v.addLayout(row)
        v.addWidget(self.variant_button)
        v.addWidget(self.variant_status)
        return box

    # ----- entering and leaving -----
    def enter(self, request: tuple[str, dict[str, Any]] = ("quickClip.open", {})) -> None:
        """Show the window with the Program monitor in it, and run ``request`` (open the quick
        clip, or make one from files)."""
        if self.monitor is None:
            self.monitor = self.host.borrow_program_monitor()
            if self.monitor is not None:
                self.preview_layout.insertWidget(0, self.monitor, 1)
                self.monitor.show()
        zone = str(self.zone.currentData() or "")
        if not zone and self.zone.currentIndex() == 0:
            zone = DEFAULT_ZONE
        self.host.set_program_safe_zone(zone)
        self.show()
        self.raise_()
        self.activateWindow()
        command, params = request
        self.run(command, params)
        if self.dub_voice.count() == 0:
            # the narration voices for Quick Dub (asked again on every entry until there are some)
            self.engine.execute("tts.voices", {}, on_reply=lambda r, _b: self._show_voices(r), on_error=lambda _m: None)

    def give_back_monitor(self) -> None:
        if self.monitor is not None:
            self.preview_layout.removeWidget(self.monitor)
            self.host.return_program_monitor(self.monitor)
            self.monitor = None

    def open_in_editor(self) -> None:
        self.engine.execute(
            "quickClip.openInEditor", {}, on_reply=lambda _r, _b: self.host.leave_quick_clip(), on_error=self._failed
        )

    def close_for_quit(self) -> None:
        """The application is quitting: close without asking again."""
        self._quitting = True
        self.close()

    def closeEvent(self, e: QCloseEvent) -> None:
        if self._quitting:
            e.accept()
            return
        # closing the quick-mode window quits CFA4, through the editor's unsaved-changes question
        e.ignore()
        self.host.quit_from_quick_clip()

    # ----- engine -----
    def run(self, command: str, params: dict[str, Any], activity: str | None = None) -> None:
        """An engine command, then the quick clip's state again; errors go to the window's status.
        ``activity`` (``transcribing``, ``generating``) shows in the status bar while it runs."""
        if activity is None:
            self.engine.execute(command, params, on_reply=lambda r, _b: self._done(command, r), on_error=self._failed)
            return
        self._begin(activity)

        def done(result: Any, _b: bytes | None) -> None:
            self._end(activity)
            self._done(command, result)

        def failed(message: str) -> None:
            self._end(activity, message)
            self._failed(message)

        self.engine.execute(command, params, on_reply=done, on_error=failed)

    # ----- the status bar's activity indicator (F4) -----
    def _begin(self, kind: str) -> None:
        self.activity.start(kind)
        self._show_activity()

    def _end(self, kind: str, error: str | None = None) -> None:
        self.activity.finish(kind, error)
        self._show_activity()

    def _show_activity(self) -> None:
        """TRANSCRIPT, GENERATING or ERROR (the message as its tooltip); nothing when idle. The
        state is the label's ``activity`` property, for agents and tests."""
        state = self.activity.state
        self.activity_label.setProperty("activity", state)
        self.activity_label.setText(tr(ACTIVITY_LABELS[state]) if state in ACTIVITY_LABELS else "")
        self.activity_label.setToolTip((self.activity.error or "") if state == "error" else "")
        self.activity_label.setVisible(bool(state))

    def _done(self, command: str, result: Any) -> None:
        if command == "quickClip.newFromMedia" and isinstance(result, dict):
            errors = [e for e in result.get("importErrors") or [] if isinstance(e, str)]
            if errors:
                self._say(fmt("Some files were not imported: {errors}", errors="; ".join(errors)))
        self.activity.succeed()
        self._show_activity()
        if command == "quickClip.templateFromReference" and isinstance(result, dict):
            template = result.get("template")
            shots = template.get("shots") if isinstance(template, dict) else None
            if isinstance(shots, int) and not isinstance(shots, bool):
                self._say(fmt("{count} shots found: choose a shot, then Replace Shot…", count=shots))
        if command.startswith("quickClip.") and isinstance(result, dict) and "steps" in result:
            self.show_state(parse_state(result))
        self.host.schedule_refresh()  # the editor's panels (Timeline, monitor) follow the edit
        self.schedule_refresh()

    def _failed(self, message: str) -> None:
        self.activity.fail(str(message))
        self._show_activity()
        self._say(str(message))
        self.host.schedule_refresh()
        self.schedule_refresh()

    def _say(self, text: str) -> None:
        self.status.setText(text)
        self.message.emit(text)

    def schedule_refresh(self) -> None:
        if self.isVisible():
            self._refresh_timer.start()

    def refresh(self) -> None:
        if self.engine.running:
            self.engine.execute(
                "quickClip.state", {}, on_reply=lambda r, _b: self.show_state(parse_state(r)), on_error=lambda _m: None
            )

    # ----- showing -----
    def show_state(self, state: QuickState) -> None:
        self.state = state
        has = state.sequence is not None
        if has:
            self.title.setText(f"{state.name} · {state.width}×{state.height}")
        else:
            self.title.setText(tr("No quick clip yet"))
        if state.aspect is not None:
            i = self.aspect.findData(state.aspect)
            if i >= 0:
                self.aspect.setCurrentIndex(i)
        self.aspect.setEnabled(has)
        self.drop_hint.setVisible(not state.clips)
        selected = self.selected_clip()
        self.clips.blockSignals(True)
        self.clips.clear()
        for c in state.clips:
            item = QListWidgetItem(f"{c.name or tr('Clip')}\n{seconds_label(c.duration)}")
            item.setData(CLIP_ROLE, c.clip)
            self.clips.addItem(item)
            if c.clip == selected:
                self.clips.setCurrentItem(item)
        self.clips.blockSignals(False)
        self.length.setText(f"{tr('Duration')}: {seconds_label(state.duration)}")
        chosen = self.chosen_narration()
        self.narration.clear()
        for n in state.narrations:
            words = n.text if len(n.text) <= 40 else n.text[:39] + "…"
            clip = seconds_label(n.target_duration) if n.target_duration is not None else "–"
            self.narration.addItem(f"{words} · {seconds_label(n.speech)} / {clip}", n.clip)
            if chosen is not None and n.clip == chosen.clip:
                self.narration.setCurrentIndex(self.narration.count() - 1)
        self._show_captions(state)
        self._show_dub(state)
        if self.suggestions and self._suggested_for != (state.sequence, state.duration):
            self._show_suggestions(())
            self.suggest_status.setText(tr("The clip changed: find clips again"))
        for row in range(self.steps.count()):
            item = self.steps.item(row)
            sid = str(item.data(CLIP_ROLE))
            on = state.step_enabled(sid)
            flags = item.flags()
            item.setFlags(flags | Qt.ItemFlag.ItemIsEnabled if on else flags & ~Qt.ItemFlag.ItemIsEnabled)
            item.setToolTip("" if on else tr("Comes in a later version of the quick mode"))
        self._update_buttons()

    def _update_buttons(self) -> None:
        index = self.clips.currentRow()
        n = len(self.state.clips)
        chosen = 0 <= index < n
        self.cut_button.setEnabled(n > 0)
        self.follow_faces.setEnabled(self.state.reframe_subject is not None)
        self.follow_faces.setChecked(self.state.reframe_subject == "face")
        self.split_button.setEnabled(n > 0)
        self.delete_button.setEnabled(chosen)
        self.replace_shot_button.setVisible(self.state.template_shots is not None)
        self.replace_shot_button.setEnabled(chosen and self.state.template_shots is not None)
        self.earlier_button.setEnabled(chosen and index > 0)
        self.later_button.setEnabled(chosen and index < n - 1)
        self.check_button.setEnabled(n > 0)
        has_narration = self.chosen_narration() is not None
        self.add_narration_button.setEnabled(self.state.sequence is not None)
        self.fit_button.setEnabled(has_narration)
        self.dub_button.setEnabled(
            self.state.sequence is not None
            and self.dub_voice.count() > 0
            and not self._dubbing
            and not self._transcribing
        )
        self.editor_button.setEnabled(self.state.sequence is not None)
        self.make_captions_button.setEnabled(self.state.sequence is not None and not self._transcribing)
        self.caption_apply_button.setEnabled(self.chosen_caption() is not None and not self._transcribing)
        self.suggest_button.setEnabled(self.state.sequence is not None and not self._transcribing)
        self.reveal_button.setEnabled(self.state.sequence is not None)
        self.sticker_button.setEnabled(self.state.sequence is not None and bool(self.sticker_text.text().strip()))
        self.variant_add_button.setEnabled(
            self.state.sequence is not None and self.variant_table.rowCount() < MAX_VARIANTS
        )
        self.variant_remove_button.setEnabled(self.variant_table.currentRow() >= 0)
        self.variant_button.setEnabled(
            self.state.sequence is not None and self.variant_table.rowCount() > 0 and not self._dubbing
        )
        chosen_suggestion = self.chosen_suggestion() is not None
        self.suggest_play_button.setEnabled(chosen_suggestion)
        self.suggest_use_button.setEnabled(chosen_suggestion and not self._transcribing)

    def selected_clip(self) -> int | None:
        item = self.clips.currentItem()
        value = item.data(CLIP_ROLE) if item is not None else None
        return value if isinstance(value, int) else None

    def chosen_narration(self) -> Narration | None:
        clip = self.narration.currentData()
        return next((n for n in self.state.narrations if n.clip == clip), None)

    # ----- user actions -----
    def choose_media(self) -> None:
        paths, _f = QFileDialog.getOpenFileNames(self, tr("Import…"), "", MEDIA_FILTER)
        if paths:
            self.load(paths)

    def load(self, paths: list[str]) -> None:
        """Files opened or dropped: a new quick clip from them when there is none with clips yet,
        else added at its end."""
        aspect = str(self.aspect.currentData() or ASPECTS[0])
        if not self.state.clips:
            self.run("quickClip.newFromMedia", {"paths": paths, "aspect": aspect})
        else:
            self.host.place_files(paths, self.state.duration, "V1")
            self.schedule_refresh()

    def dragEnterEvent(self, e: QDragEnterEvent) -> None:
        if e.mimeData().hasUrls() and any(u.isLocalFile() for u in e.mimeData().urls()):
            e.acceptProposedAction()

    def dropEvent(self, e: QDropEvent) -> None:
        paths = [u.toLocalFile() for u in e.mimeData().urls() if u.isLocalFile()]
        if paths:
            e.acceptProposedAction()
            self.load(paths)

    def _aspect_chosen(self, _index: int) -> None:
        aspect = str(self.aspect.currentData() or "")
        if aspect and aspect != self.state.aspect:
            self.run("quickClip.open", {"aspect": aspect})

    def _step_chosen(self, row: int) -> None:
        if 0 <= row < self.pages.count():
            self.pages.setCurrentIndex(row)

    def _clip_chosen(self, row: int) -> None:
        self._update_buttons()
        if 0 <= row < len(self.state.clips):
            c = self.state.clips[row]
            self.run("timeline.select", {"clips": [c.clip]})
            self.run("playhead.set", {"time": c.start})

    def cut(self) -> None:
        """Cut at the Program monitor's playhead (Add Edit)."""
        playhead = self.host.program_playhead()
        if clip_at(self.state.clips, playhead) is None:
            self._say(tr("Move the playhead over a clip to cut it"))
            return
        self.run("timeline.select", {"clips": []})
        self.run("sequence.addEdit", {"time": playhead})

    def delete_clip(self) -> None:
        clip = self.selected_clip()
        if clip is not None:
            self.run("edit.rippleDelete", {"clips": [clip]})

    def move_clip(self, direction: int) -> None:
        moves = swap_moves(self.state.clips, self.clips.currentRow(), direction)
        if moves is not None:
            self.run("timeline.move", {"moves": moves})

    def set_follow_faces(self, on: bool) -> None:
        """Follow faces on: the face model first (licence and download) when it is missing, then
        ``quickClip.reframeSubject``; off: back to the saliency centre. Without a model this build
        can run, Auto Reframe keeps the saliency centre and the window says so."""
        if not on:
            self.run("quickClip.reframeSubject", {"subject": "saliency"})
            return

        def apply(_model_id: str | None = None) -> None:
            self.run("quickClip.reframeSubject", {"subject": "face"})

        def record(result: Any, _b: bytes | None) -> None:
            plan = face_model_plan(result)
            if plan == "download" and isinstance(result, dict):
                from .face_model_dialog import FaceModelDialog

                dialog = FaceModelDialog(self.engine, result, apply, self)
                dialog.rejected.connect(lambda: self.follow_faces.setChecked(self.state.reframe_subject == "face"))
                dialog.open()
                return
            if plan == "unavailable":
                self._say(tr("Face detection is not available in this build: Auto Reframe keeps the busiest area"))
            apply()

        self.engine.execute("face.model", {}, on_reply=record, on_error=self._failed)

    def split_screen(self) -> None:
        """Two speakers in the two halves (``quickClip.splitScreen``)."""
        self.run(*split_request(str(self.split_layout.currentData() or ""), self.selected_clip()))

    def check_and_export(self) -> None:
        """Check Before Export for the chosen platform, then the Quick Export popup."""
        zone = str(self.zone.currentData() or "") or "none"

        def checked(result: Any, _b: bytes | None) -> None:
            issues = result.get("issues") if isinstance(result, dict) else None
            count = len(issues) if isinstance(issues, list) else 0
            self.check_result.setText(
                tr("No problems found.") if count == 0 else fmt("{count} problems marked on the timeline.", count=count)
            )
            b = self.check_button
            self.host.open_quick_export_at(b.mapToGlobal(b.rect().bottomRight()) + QPoint(0, 4))
            self.schedule_refresh()

        self.engine.execute("sequence.checkDelivery", {"zone": zone}, on_reply=checked, on_error=self._failed)

    # ----- audio: narration and Fit-to-Clip (F4) -----
    def add_narration(self) -> None:
        """Text to Speech at the start of the chosen clip (else at 0), with the default voice."""
        text = self.script.toPlainText().strip()
        if not text:
            self._say(tr("Write what the narrator says first"))
            return
        index = self.clips.currentRow()
        at = self.state.clips[index].start if 0 <= index < len(self.state.clips) else 0
        self.run("tts.create", {"text": text, "time": at}, "generating")

    def fit_to_clip(self) -> None:
        n = self.chosen_narration()
        mode = str(self.fit_mode.currentData() or "pace")
        request = fit_request(n, mode) if n is not None else None
        if n is None or request is None:
            return
        command, params = request
        self._begin("generating")

        def fitted(result: Any, _b: bytes | None) -> None:
            self._end("generating")
            if not isinstance(result, dict):
                return
            if result.get("applied") is False:
                suggestion = result.get("suggestion")
                self._suggesting_for = n.clip
                self._show_suggestion(suggestion if isinstance(suggestion, str) else None)
                speech = result.get("speechDuration")
                length = seconds_label(speech) if isinstance(speech, int) else "–"
                if result.get("fits") is True:
                    self.fit_result.setText(
                        fmt("Suggested text ({length}), fits. Check it, then Apply.", length=length)
                    )
                else:
                    self.fit_result.setText(fmt("Even the shortest suggestion ({length}) is too long.", length=length))
                return
            self._show_suggestion(None)
            self.fit_result.setText(tr("Narration fitted to the clip."))
            self._done(command, result)

        self.engine.execute(command, params, on_reply=fitted, on_error=self._fit_failed)

    def _fit_failed(self, message: str) -> None:
        """A narration job (fit, listen, apply) failed."""
        self._end("generating", str(message))
        self.fit_result.setText(str(message))
        self._failed(message)

    def _show_suggestion(self, text: str | None) -> None:
        """The shorter text to check: editable, never applied without Apply."""
        on = text is not None
        self.suggestion.setPlainText(text or "")
        for w in (self.suggestion, self.listen_button, self.apply_button):
            w.setVisible(on)
        if not on:
            self._suggesting_for = None

    def listen(self) -> None:
        """Hear the suggestion with the narration's voice before applying it."""
        clip = self._suggesting_for
        text = self.suggestion.toPlainText().strip()
        if clip is None or not text:
            return
        self._begin("generating")

        def heard(_r: Any, _b: bytes | None) -> None:
            self._end("generating")
            self.host.play_tts_preview()

        self.engine.execute("tts.preview", {"clip": clip, "text": text}, on_reply=heard, on_error=self._fit_failed)

    def apply_suggestion(self) -> None:
        """The text as it stands in the box, spoken and fitted to the clip (one undo step)."""
        clip = self._suggesting_for
        n = next((x for x in self.state.narrations if x.clip == clip), None)
        text = self.suggestion.toPlainText().strip()
        request = fit_request(n, "text", text) if n is not None and text else None
        if request is None:
            return
        command, params = request
        self._begin("generating")

        def applied(result: Any, _b: bytes | None) -> None:
            self._end("generating")
            self._show_suggestion(None)
            self.fit_result.setText(tr("Narration fitted to the clip."))
            self._done(command, result)

        self.engine.execute(command, params, on_reply=applied, on_error=self._fit_failed)

    # ----- Quick Dub (F4) -----
    def _show_dub(self, state: QuickState) -> None:
        """The languages to dub into (only with a translation engine) and the last dub."""
        chosen = self.dub_language.currentData()
        self.dub_language.clear()
        self.dub_language.addItem(tr("The transcript's language"), None)
        for code in state.dub_languages:
            self.dub_language.addItem(code, code)
            if code == chosen:
                self.dub_language.setCurrentIndex(self.dub_language.count() - 1)
        translating = bool(state.dub_languages)
        self.dub_language.setEnabled(translating)
        self.dub_language.setToolTip(
            ""
            if translating
            else tr(
                "Translation needs a translation model; none is installed, so the dub keeps the transcript's language"
            )
        )
        if state.dub is not None and not self.dub_status.text():
            self.dub_status.setText(
                fmt("Dubbed: {count} sentences ({language})", count=state.dub.clips, language=state.dub.language)
            )

    def _show_voices(self, result: Any) -> None:
        """The installed narration voices (no voice cloning: only these)."""
        chosen = self.dub_voice.currentData()
        self.dub_voice.clear()
        default = result.get("defaultVoice") if isinstance(result, dict) else None
        self._variant_voices = []
        for v in parse_voices(result):
            if not v.installed:
                continue
            self._variant_voices.append((f"{v.name} ({v.language})", v.id))
            self.dub_voice.addItem(f"{v.name} ({v.language})", v.id)
            if v.id == (chosen or default):
                self.dub_voice.setCurrentIndex(self.dub_voice.count() - 1)
        self._update_buttons()

    def quick_dub(self) -> None:
        """Dub the quick clip; it needs a transcript first (Captions ▸ Make Captions)."""
        if self.state.untranscribed:
            self.dub_status.setText(tr("Transcribe the clip first: Captions ▸ Make Captions"))
            return
        voice = self.dub_voice.currentData()
        language = self.dub_language.currentData()
        request = dub_request(
            voice if isinstance(voice, str) else None,
            language if isinstance(language, str) else None,
            str(self.dub_original.currentData() or ""),
        )
        if request is None:
            return
        command, params = request
        self._dubbing = True
        self._begin("generating")
        self.dub_status.setText(tr("Dubbing…"))
        self._update_buttons()

        def dubbed(result: Any, _b: bytes | None) -> None:
            self._dubbing = False
            self._end("generating")
            d = result.get("dubbed") if isinstance(result, dict) else None
            segments = d.get("segments") if isinstance(d, dict) else None
            overflow = d.get("overflow") if isinstance(d, dict) else None
            count = len(segments) if isinstance(segments, list) else 0
            too_long = len(overflow) if isinstance(overflow, list) else 0
            text = fmt("{count} sentences dubbed", count=count)
            if too_long:
                text += " · " + fmt("{count} too long: shorten them with Fit to Clip", count=too_long)
            self.dub_status.setText(text)
            self._done(command, result)

        def failed(message: str) -> None:
            self._dubbing = False
            self._end("generating", message)
            self._update_buttons()
            self.dub_status.setText(str(message))
            self._failed(message)

        self.engine.execute(command, params, on_reply=dubbed, on_error=failed)

    # ----- captions (F2) -----
    def _show_captions(self, state: QuickState) -> None:
        if state.caption_style is not None:
            i = self.caption_style.findData(state.caption_style)
            if i >= 0:
                self.caption_style.setCurrentIndex(i)
        chosen = self.chosen_caption()
        self.caption_list.blockSignals(True)
        self.caption_list.clear()
        for c in state.captions:
            item = QListWidgetItem(f"{seconds_label(c.start)}  {c.text.replace(chr(10), ' ')}")
            item.setData(CLIP_ROLE, c.caption)
            self.caption_list.addItem(item)
            if chosen is not None and c.caption == chosen.caption:
                self.caption_list.setCurrentItem(item)
        self.caption_list.blockSignals(False)
        if not self._transcribing:
            self.captions_status.setText(
                fmt("{count} captions", count=len(state.captions))
                if state.caption_track is not None
                else tr("No captions yet")
            )

    def chosen_caption(self) -> CaptionLine | None:
        item = self.caption_list.currentItem()
        value = item.data(CLIP_ROLE) if item is not None else None
        return next((c for c in self.state.captions if c.caption == value), None)

    def _caption_chosen(self, _row: int) -> None:
        c = self.chosen_caption()
        self.caption_text.setPlainText(c.text if c is not None else "")
        self._update_buttons()
        if c is not None:
            self.run("playhead.set", {"time": c.start})

    def _with_speech_model(self, start: Callable[[str | None], None]) -> None:
        """Run ``start`` with an installed speech model at once; else the model's licence and download
        first (G19: the model is never bundled, never fetched without the user's yes)."""
        from ..speech_model_dialog import SpeechModelDialog
        from ..speech_models import plan_transcribe

        def models(record: Any, _b: bytes | None) -> None:
            action, model = plan_transcribe(record)
            if action == "download" and model is not None:
                SpeechModelDialog(self.engine, model, start, self).open()
            else:
                start(str(model["id"]) if model else None)

        self.engine.execute("transcript.models", {}, on_reply=models, on_error=lambda _m: start(None))

    def make_captions(self) -> None:
        """Transcribe and caption, after the speech model's licence and download when it is missing."""
        style = str(self.caption_style.currentData() or "")

        def start(model_id: str | None) -> None:
            command, params = captions_request(style, model_id)
            self._transcribing = True
            self._begin("transcribing")
            self.captions_status.setText(tr("Transcribing…"))
            self._update_buttons()

            def made(result: Any, _b: bytes | None) -> None:
                self._transcribing = False
                self._end("transcribing")
                self._update_buttons()
                count = result.get("captions") if isinstance(result, dict) else None
                self.captions_status.setText(fmt("{count} captions", count=count if isinstance(count, int) else 0))
                self._done(command, result)

            def failed(message: str) -> None:
                self._transcribing = False
                self._end("transcribing", message)
                self._update_buttons()
                self.captions_status.setText(str(message))
                self._failed(message)

            self.engine.execute(command, params, on_reply=made, on_error=failed)

        self._with_speech_model(start)

    def _caption_style_chosen(self, _index: int) -> None:
        style = str(self.caption_style.currentData() or "")
        if self.state.caption_track is not None and style and style != self.state.caption_style:
            self.run("quickClip.captionStyle", {"style": style})

    def apply_caption_text(self) -> None:
        c = self.chosen_caption()
        request = caption_text_request(c, self.caption_text.toPlainText()) if c is not None else None
        if request is not None:
            self.run(*request)

    # ----- reveals and stickers (F2) -----
    def reveal_texts(self) -> None:
        command, params = reveal_request(str(self.reveal_preset.currentData() or ""), self.reveal_on_beat.isChecked())

        def done(result: Any, _b: bytes | None) -> None:
            revealed = result.get("revealed") if isinstance(result, dict) else None
            clips = revealed.get("clips") if isinstance(revealed, dict) else None
            count = len(clips) if isinstance(clips, list) else 0
            text = fmt("{count} texts revealed", count=count)
            note = revealed.get("beatsNote") if isinstance(revealed, dict) else None
            if isinstance(note, str) and note:
                text += "\n" + note
            self.reveal_status.setText(text)
            self._done(command, result)

        def failed(message: str) -> None:
            self.reveal_status.setText(str(message))
            self._failed(message)

        self.engine.execute(command, params, on_reply=done, on_error=failed)

    def add_sticker(self) -> None:
        request = sticker_request(
            self.sticker_text.text(),
            str(self.sticker_style.currentData() or ""),
            str(self.sticker_place.currentData() or ""),
        )
        if request is None:
            return
        self.reveal_status.setText("")
        self.run(*request)

    # ----- clip suggestions (F3) -----
    def chosen_suggestion(self) -> Suggestion | None:
        row = self.suggest_list.currentRow()
        return self.suggestions[row] if 0 <= row < len(self.suggestions) else None

    def _show_suggestions(self, suggestions: tuple[Suggestion, ...]) -> None:
        self.suggestions = suggestions
        self.suggest_list.clear()
        for c in suggestions:
            why = ", ".join(tr(SUGGEST_REASONS[r]) for r in c.reasons)
            if c.keyword_hits:
                why = f"{why} ({', '.join(c.keyword_hits)})" if why else ", ".join(c.keyword_hits)
            text = c.text if len(c.text) <= 80 else c.text[:79] + "…"
            line = f"{c.score} · {seconds_label(c.start)}–{seconds_label(c.end)} · {seconds_label(c.duration)}"
            item = QListWidgetItem(f"{line}\n{text}" + (f"\n{why}" if why else ""))
            item.setData(CLIP_ROLE, c.rank)
            self.suggest_list.addItem(item)
        if suggestions:
            self.suggest_list.setCurrentRow(0)
        self.suggest_status.setText(
            fmt("{count} suggestions", count=len(suggestions))
            if suggestions
            else tr("No stretch of this length was found: try another length")
        )
        self._update_buttons()

    def find_clips(self) -> None:
        """Clip suggestions for the chosen length and keywords; the sound that has no transcript
        yet is transcribed first (after the speech model's licence and download when it is missing).
        Listing changes nothing in the project."""
        length = self.suggest_length.currentData()
        command, params = suggest_request(length if isinstance(length, int) else 0, self.suggest_keywords.text())

        def listed(result: Any, _b: bytes | None) -> None:
            self._suggested_for = (self.state.sequence, self.state.duration)
            self._show_suggestions(parse_suggestions(result))

        def failed(message: str) -> None:
            if self._transcribing:
                self._end("transcribing", message)
            self._transcribing = False
            self.suggest_status.setText(str(message))
            self._update_buttons()
            self._failed(message)

        def suggest() -> None:
            self.suggest_status.setText(tr("Looking for clips…"))
            self.engine.execute(command, params, on_reply=listed, on_error=failed)

        items = list(self.state.untranscribed)
        if not items:
            suggest()
            return

        def transcribe(model_id: str | None) -> None:
            self._transcribing = True
            self._begin("transcribing")
            self.suggest_status.setText(tr("Transcribing…"))
            self._update_buttons()
            generate: dict[str, Any] = {"items": items}
            if model_id:
                generate["model"] = model_id

            def done(_r: Any, _b: bytes | None) -> None:
                self._transcribing = False
                self._end("transcribing")
                self._update_buttons()
                self.host.schedule_refresh()
                self.schedule_refresh()
                suggest()

            self.engine.execute("transcript.generate", generate, on_reply=done, on_error=failed)

        self._with_speech_model(transcribe)

    def play_suggestion(self) -> None:
        """Play the chosen stretch once in the Program monitor; the project does not change."""
        c = self.chosen_suggestion()
        if c is not None:
            self.host.play_program_range(c.start, c.end)

    def use_suggestion(self) -> None:
        """Keep only the chosen stretch of the quick clip (one undo step)."""
        c = self.chosen_suggestion()
        if c is None:
            return
        command, params = apply_suggestion_request(c)

        def used(result: Any, _b: bytes | None) -> None:
            self._show_suggestions(())
            self.suggest_status.setText(tr("Clip kept. Undo brings the whole video back."))
            self._done(command, result)

        self.engine.execute(command, params, on_reply=used, on_error=self._failed)

    # ----- template from a reference video (F3) -----
    def template_from_reference(self) -> None:
        """A reference video's shots and beats as the quick clip (one undo step)."""
        path, _f = QFileDialog.getOpenFileName(self, tr("Template from Reference…"), "", MEDIA_FILTER)
        request = template_request(path, str(self.aspect.currentData() or ""))
        if request is not None:
            self._say(tr("Finding the reference's shots…"))
            self.run(*request)

    def replace_shot(self) -> None:
        """The chosen shot takes the picture of a file the user picks."""
        clip = self.selected_clip()
        if clip is None:
            return
        path, _f = QFileDialog.getOpenFileName(self, tr("Replace Shot…"), "", MEDIA_FILTER)
        request = replace_shot_request(clip, path)
        if request is not None:
            self.run(*request)

    # ----- variants (F5) -----
    def _combo(self, oid: str, items: list[tuple[str, str | None]]) -> QComboBox:
        c = QComboBox(self.variant_table)
        c.setObjectName(oid)
        for label, data in items:
            c.addItem(label, data)
        return c

    def add_variant(self) -> None:
        """A new row: the clip as it is until a cell is filled in."""
        t = self.variant_table
        if t.rowCount() >= MAX_VARIANTS:
            return
        r = t.rowCount()
        t.insertRow(r)
        for col in range(3):
            t.setItem(r, col, QTableWidgetItem(""))
        voices: list[tuple[str, str | None]] = [(tr("The quick clip's sound"), None)]
        voices += [(label, vid) for label, vid in self._variant_voices]
        t.setCellWidget(r, 3, self._combo("quickClip.variantVoice", voices))
        languages: list[tuple[str, str | None]] = [(tr("The transcript's language"), None)]
        languages += [(code, code) for code in self.state.dub_languages]
        language = self._combo("quickClip.variantLanguage", languages)
        if not self.state.dub_languages:
            language.setEnabled(False)
            language.setToolTip(
                tr(
                    "Translation needs a translation model; none is installed, so the dub keeps the transcript's language"
                )
            )
        t.setCellWidget(r, 4, language)
        aspects: list[tuple[str, str | None]] = [(tr("Same aspect"), None)] + [(a, a) for a in ASPECTS]
        t.setCellWidget(r, 5, self._combo("quickClip.variantAspect", aspects))
        t.setCurrentCell(r, 0)
        self._update_buttons()

    def remove_variant(self) -> None:
        r = self.variant_table.currentRow()
        if r >= 0:
            self.variant_table.removeRow(r)
        self._update_buttons()

    def variant_rows(self) -> list[VariantRow]:
        """The table as the user filled it in."""
        t = self.variant_table
        out: list[VariantRow] = []
        for r in range(t.rowCount()):
            texts = [cell.text() if (cell := t.item(r, c)) is not None else "" for c in range(3)]
            data: list[str | None] = []
            for c in (3, 4, 5):
                w = t.cellWidget(r, c)
                value = w.currentData() if isinstance(w, QComboBox) else None
                data.append(value if isinstance(value, str) else None)
            out.append(VariantRow(texts[0], texts[1], texts[2], data[0], data[1], data[2]))
        return out

    def make_variants(self) -> None:
        """Every row of the table as its own sequence (one undo step), queued for export."""
        request = variants_request(self.variant_rows(), self.variant_export.isChecked())
        if request is None:
            self.variant_status.setText(
                tr("Fill in at least one row: a hook, a call to action, a narrator, a language or an aspect")
            )
            return
        command, params = request
        dubbing = any("voice" in v or "language" in v for v in params["variants"])
        if dubbing:
            self._begin("generating")
        self.variant_status.setText(tr("Making variants…"))

        def made(result: Any, _b: bytes | None) -> None:
            if dubbing:
                self._end("generating")
            rows = result.get("made") if isinstance(result, dict) else None
            count = len(rows) if isinstance(rows, list) else 0
            self.variant_status.setText(fmt("{count} variants made", count=count))
            self._done(command, result)

        def failed(message: str) -> None:
            if dubbing:
                self._end("generating", message)
            self.variant_status.setText(str(message))
            self._failed(message)

        self.engine.execute(command, params, on_reply=made, on_error=failed)
