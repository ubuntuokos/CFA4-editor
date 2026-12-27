"""Media QC profiles in the Qt 6 GUI: the picker (built-in and own profiles) and the editor
(docs/media-qc.md, plan MEDIA-QC chapter 9.6).

Everything goes through the engine (``qc.profiles.*``): the GUI never reads or writes a profile
file itself and never touches the project. The editor keeps the profile as the TOML document the
engine returns, changes the fields it shows and sends the text back to ``qc.profiles.save``; the
engine validates it, so a rule is written once (``cfa4-qc``). Comments in a profile file are not
kept by a save from here.
"""

from __future__ import annotations

import re
import tomllib
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QStandardItem, QStandardItemModel
from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPlainTextEdit,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from ..engine import EngineClient
from ..i18n import decimal, tr

Doc = dict[str, Any]

# ---------------------------------------------------------------------------------------------
# Names and one-line summaries of the built-in sets. The TOML keeps its English title (so its bytes
# and SHA-256 do not depend on the language); the interface takes the shown text from here.


def builtin_title(profile_id: str, fallback: str) -> str:
    return {
        "delivery-web": tr("Web delivery"),
        "broadcast-ebu-r128": tr("Broadcast (EBU R 128)"),
        "archive-ffv1-mkv": tr("Archive: FFV1 in Matroska"),
        "archive-prores-mov": tr("Archive: ProRes in QuickTime"),
        "mezzanine": tr("Mezzanine"),
        "custom-blank": tr("Blank (basic checks only)"),
    }.get(profile_id, fallback)


def builtin_summary(profile_id: str) -> str:
    return {
        "delivery-web": tr("Streaming and download files: loudness, peaks, picture and a clean decode."),
        "broadcast-ebu-r128": tr("Broadcast delivery by EBU R 128: -23 LUFS, true peak, frame-exact length."),
        "archive-ffv1-mkv": tr("Lossless archive: FFV1 in Matroska, 10 bit or more, PCM audio of 24 bit or more."),
        "archive-prores-mov": tr("Archive or master: ProRes 422 HQ or 4444 in QuickTime, PCM audio."),
        "mezzanine": tr("Working copy between steps: ProRes or DNxHR, PCM audio, review optional."),
        "custom-blank": tr("Only opens, decodes and counts frames: a starting point for your own limits."),
    }.get(profile_id, "")


# ---------------------------------------------------------------------------------------------
# TOML text for the documents the engine knows (tables, strings, numbers, lists).

_BARE = re.compile(r"^[A-Za-z0-9_-]+$")


def _key(k: str) -> str:
    return k if _BARE.match(k) else '"' + k.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _value(v: Any) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        return repr(v)
    if isinstance(v, str):
        return '"' + v.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'
    if isinstance(v, list):
        return "[" + ", ".join(_value(x) for x in v) + "]"
    raise TypeError(type(v).__name__)


def dump_toml(doc: Doc, prefix: tuple[str, ...] = ()) -> str:
    """The TOML text of ``doc``: plain values first, then each sub-table under its dotted name."""
    lines = [f"{_key(k)} = {_value(v)}" for k, v in doc.items() if not isinstance(v, dict)]
    out = "\n".join(lines) + ("\n" if lines else "")
    for k, v in doc.items():
        if isinstance(v, dict):
            path = (*prefix, k)
            body = dump_toml(v, path)
            out += f"\n[{'.'.join(_key(p) for p in path)}]\n{body}"
    return out


def _dig(doc: Doc, *path: str) -> Any:
    cur: Any = doc
    for p in path:
        if not isinstance(cur, dict) or p not in cur:
            return None
        cur = cur[p]
    return cur


def _put(doc: Doc, path: tuple[str, ...], value: Any) -> None:
    """Sets ``doc[path]`` (creating the tables); ``None`` removes it and any table it leaves empty."""
    if value is None:
        parents: list[Doc] = [doc]
        for p in path[:-1]:
            nxt = parents[-1].get(p)
            if not isinstance(nxt, dict):
                return
            parents.append(nxt)
        parents[-1].pop(path[-1], None)
        for i in range(len(path) - 2, -1, -1):
            if not parents[i + 1]:
                parents[i].pop(path[i], None)
        return
    cur = doc
    for p in path[:-1]:
        nxt = cur.get(p)
        if not isinstance(nxt, dict):
            nxt = {}
            cur[p] = nxt
        cur = nxt
    cur[path[-1]] = value


# ---------------------------------------------------------------------------------------------
# One editable value with its own error line.


class Field(QWidget):
    """A line edit that reads as text, a number, or a list, and says what is wrong next to it."""

    def __init__(self, kind: str, object_name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.kind = kind  # "text" | "int" | "float" | "list" | "intlist"
        self.edit = QLineEdit(self)
        self.edit.setObjectName(object_name)
        self.error = QLabel(self)
        self.error.setObjectName(object_name + ".error")
        self.error.setStyleSheet(f"color: {CP.ERROR_SALMON};")
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addWidget(self.edit, 1)
        lay.addWidget(self.error)
        self.edit.textChanged.connect(lambda _t: self.error.setText(""))

    def set_value(self, v: Any) -> None:
        if v is None:
            text = ""
        elif isinstance(v, list):
            text = ", ".join(str(x) for x in v)
        elif isinstance(v, float):
            text = decimal(repr(v))
        else:
            text = str(v)
        self.edit.setText(text)
        self.error.setText("")

    def value(self) -> Any:
        """The parsed value (``None`` when empty); raises ``ValueError`` and shows why when invalid."""
        text = self.edit.text().strip()
        try:
            if not text:
                return None
            if self.kind == "text":
                return text
            if self.kind == "int":
                return int(text)
            if self.kind == "float":
                return float(text.replace(",", "."))
            parts = [p.strip() for p in text.split(",") if p.strip()]
            return [int(p) for p in parts] if self.kind == "intlist" else parts
        except ValueError:
            self.error.setText(tr("Not a valid value"))
            raise


class Range(QWidget):
    """``min`` and ``max`` of a bound (either may be empty)."""

    def __init__(self, kind: str, name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.lo = Field(kind, name + ".min", self)
        self.hi = Field(kind, name + ".max", self)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addWidget(QLabel(tr("from"), self))
        lay.addWidget(self.lo, 1)
        lay.addWidget(QLabel(tr("to"), self))
        lay.addWidget(self.hi, 1)

    def set_value(self, bounds: Any) -> None:
        b = bounds if isinstance(bounds, dict) else {}
        self.lo.set_value(b.get("min"))
        self.hi.set_value(b.get("max"))

    def value(self) -> Doc | None:
        out: Doc = {}
        for key, field in (("min", self.lo), ("max", self.hi)):
            v = field.value()
            if v is not None:
                out[key] = v
        return out or None


class Levels(QWidget):
    """A limit with a warning band: ``pass`` is PASS, ``accept`` is WARN."""

    def __init__(self, kind: str, name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.passing = Range(kind, name + ".pass", self)
        self.accepting = Range(kind, name + ".accept", self)
        lay = QFormLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addRow(tr("Passes"), self.passing)
        lay.addRow(tr("Warns"), self.accepting)

    def set_value(self, levels: Any) -> None:
        lv = levels if isinstance(levels, dict) else {}
        self.passing.set_value(lv.get("pass"))
        self.accepting.set_value(lv.get("accept"))

    def value(self) -> Doc | None:
        p, a = self.passing.value(), self.accepting.value()
        if p is None:
            if a is not None:
                self.passing.lo.error.setText(tr("Needed when a warning band is set"))
                raise ValueError("pass")
            return None
        out: Doc = {"pass": p}
        if a is not None:
            out["accept"] = a
        return out


class Choice(QWidget):
    """Lists of values that pass and values that only warn."""

    def __init__(self, kind: str, name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.passing = Field(kind, name + ".pass", self)
        self.accepting = Field(kind, name + ".accept", self)
        lay = QFormLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addRow(tr("Passes"), self.passing)
        lay.addRow(tr("Warns"), self.accepting)

    def set_value(self, choice: Any) -> None:
        c = choice if isinstance(choice, dict) else {}
        self.passing.set_value(c.get("pass"))
        self.accepting.set_value(c.get("accept"))

    def value(self) -> Doc | None:
        p, a = self.passing.value(), self.accepting.value()
        if not p:
            if a:
                self.passing.error.setText(tr("Needed when a warning list is set"))
                raise ValueError("pass")
            return None
        out: Doc = {"pass": p}
        if a:
            out["accept"] = a
        return out


# ---------------------------------------------------------------------------------------------
# The picker.


class ProfilePicker(QWidget):
    """A combo of the built-in and own profiles with a one-line summary and an Edit button."""

    changed = Signal(str)

    def __init__(self, engine: EngineClient, object_name: str = "qc.profilePicker", compact: bool = False, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.compact = compact  # no summary line (the tooltip has it): for a crowded row
        self.profiles: dict[str, dict[str, Any]] = {}
        self._editor: QcProfileEditor | None = None
        self.combo = QComboBox(self)
        self.combo.setObjectName(object_name)
        self.summary = QLabel(self)
        self.summary.setObjectName(object_name + ".summary")
        self.summary.setWordWrap(True)
        self.edit_button = QPushButton(tr("Profile…"), self)
        self.edit_button.setObjectName(object_name + ".edit")
        self.edit_button.setToolTip(tr("Look at, copy or change the limits of this profile"))
        top = QHBoxLayout()
        top.addWidget(self.combo, 1)
        top.addWidget(self.edit_button)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addLayout(top)
        lay.addWidget(self.summary)
        self.summary.setVisible(not compact)
        self.combo.currentIndexChanged.connect(self._selected)
        self.edit_button.clicked.connect(self.open_editor)

    def showEvent(self, event: Any) -> None:  # noqa: N802 (Qt override)
        super().showEvent(event)
        self.refresh()  # a profile saved or deleted elsewhere shows up when the window is opened

    # -- list

    def refresh(self, keep: str | None = None) -> None:
        """Asks the engine for the profiles (``qc.profiles.list``) and fills the combo."""
        wanted = keep or self.current_id()
        if not self.engine.running:
            return
        self.engine.execute("qc.profiles.list", {}, on_reply=self._listed_keeping(wanted), on_error=lambda _e: None)

    def _listed_keeping(self, wanted: str) -> Callable[[Any, bytes | None], None]:
        def done(reply: Any, _blob: bytes | None = None) -> None:
            result = reply.get("result", reply) if isinstance(reply, dict) else {}
            self.fill(list(result.get("profiles", [])), wanted)

        return done

    def fill(self, profiles: list[dict[str, Any]], wanted: str = "") -> None:
        self.profiles = {str(p.get("id")): p for p in profiles if isinstance(p, dict) and p.get("id")}
        model = QStandardItemModel(self.combo)
        for source, heading in (("builtin", tr("Built-in")), ("user", tr("Own"))):
            group = [p for p in self.profiles.values() if p.get("source") == source]
            if not group:
                continue
            head = QStandardItem(heading)
            head.setFlags(Qt.ItemFlag.NoItemFlags)
            model.appendRow(head)
            for p in group:
                pid = str(p["id"])
                title = builtin_title(pid, str(p.get("title") or pid)) if source == "builtin" else str(p.get("title") or pid)
                item = QStandardItem(title)
                item.setData(pid, Qt.ItemDataRole.UserRole)
                item.setToolTip(self._summary_of(p))
                model.appendRow(item)
        self.combo.blockSignals(True)
        self.combo.setModel(model)
        self.combo.blockSignals(False)
        self.set_current(wanted if wanted in self.profiles else next(iter(self.profiles), ""))

    def _summary_of(self, p: dict[str, Any]) -> str:
        pid = str(p.get("id"))
        own = str(p.get("description") or "")
        return (builtin_summary(pid) or own) if p.get("source") == "builtin" else own

    # -- selection

    def current_id(self) -> str:
        v = self.combo.currentData(Qt.ItemDataRole.UserRole)
        return str(v) if v else ""

    def set_current(self, profile_id: str) -> None:
        for row in range(self.combo.count()):
            if self.combo.itemData(row, Qt.ItemDataRole.UserRole) == profile_id:
                self.combo.setCurrentIndex(row)
                self._selected()
                return
        self.summary.setText("")

    def _selected(self, *_args: object) -> None:
        pid = self.current_id()
        text = self._summary_of(self.profiles.get(pid, {}))
        self.summary.setText(text)
        self.combo.setToolTip(text)
        if pid:
            self.changed.emit(pid)

    # -- editor

    def open_editor(self) -> None:
        pid = self.current_id()
        if not pid:
            return
        if self._editor is None:
            self._editor = QcProfileEditor(self.engine, self)
            self._editor.saved.connect(lambda new_id: self.refresh(keep=new_id))
            self._editor.deleted.connect(lambda _id: self.refresh())
        self._editor.open_for(pid)


# ---------------------------------------------------------------------------------------------
# The editor.

REQUIREMENTS = ("mandatory", "optional")
ALPHA = ("ignore", "forbid", "require")
STREAMS = ("none", "fail", "warn", "ignore")


def _combo(object_name: str, values: tuple[str, ...], labels: dict[str, str], parent: QWidget) -> QComboBox:
    c = QComboBox(parent)
    c.setObjectName(object_name)
    for v in values:
        c.addItem(labels[v], v)
    return c


class QcProfileEditor(QDialog):
    """Non-modal. A built-in profile is opened as a copy that is saved under an own id."""

    saved = Signal(str)
    deleted = Signal(str)

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("dialog.qcProfile")
        self.setWindowTitle(tr("Quality Check Profile"))
        self.engine = engine
        self.doc: Doc = {}
        self.source = "user"
        self.profile_id = ""
        self._generation = 0
        labels = {
            "mandatory": tr("Mandatory"),
            "optional": tr("Optional"),
            "ignore": tr("Ignore"),
            "forbid": tr("Forbid"),
            "require": tr("Require"),
            "fail": tr("Fail"),
            "warn": tr("Warn"),
            "none": tr("Not checked"),
        }

        self.source_label = QLabel(self)
        self.source_label.setObjectName("qc.profile.source")
        self.source_label.setWordWrap(True)
        self.message = QLabel(self)
        self.message.setObjectName("qc.profile.message")
        self.message.setWordWrap(True)

        # General
        self.f_id = Field("text", "qc.profile.id", self)
        self.f_title = Field("text", "qc.profile.title", self)
        self.f_description = QPlainTextEdit(self)
        self.f_description.setObjectName("qc.profile.description")
        self.f_description.setMaximumHeight(90)
        self.f_review = _combo("qc.profile.humanReview", REQUIREMENTS, labels, self)
        self.version_label = QLabel(self)
        self.version_label.setObjectName("qc.profile.version")
        general = QWidget(self)
        g = QFormLayout(general)
        g.addRow(tr("Name (id)"), self.f_id)
        g.addRow(tr("Title"), self.f_title)
        g.addRow(tr("Description"), self.f_description)
        g.addRow(tr("Human review"), self.f_review)
        g.addRow(tr("Version"), self.version_label)

        # Container and video
        self.f_container = Field("list", "qc.profile.container", self)
        self.f_vcodec = Field("list", "qc.profile.videoCodec", self)
        self.f_vdepth = Levels("int", "qc.profile.videoBitDepth", self)
        self.f_chroma = Choice("list", "qc.profile.chroma", self)
        self.f_alpha = _combo("qc.profile.alpha", ALPHA, labels, self)
        video = QWidget(self)
        v = QFormLayout(video)
        v.addRow(tr("Containers allowed"), self.f_container)
        v.addRow(tr("Video codecs"), self.f_vcodec)
        v.addRow(tr("Bit depth"), self.f_vdepth)
        v.addRow(tr("Chroma subsampling"), self.f_chroma)
        v.addRow(tr("Alpha channel"), self.f_alpha)

        # Audio
        self.f_acodec = Field("list", "qc.profile.audioCodec", self)
        self.f_arate = Choice("intlist", "qc.profile.sampleRate", self)
        self.f_adepth = Levels("int", "qc.profile.audioBitDepth", self)
        audio = QWidget(self)
        a = QFormLayout(audio)
        a.addRow(tr("Audio codecs"), self.f_acodec)
        a.addRow(tr("Sample rate (Hz)"), self.f_arate)
        a.addRow(tr("Bit depth"), self.f_adepth)

        # Loudness
        self.f_peak = Field("float", "qc.profile.truePeakMax", self)
        self.f_lufs = Levels("float", "qc.profile.integrated", self)
        loud = QWidget(self)
        lo = QFormLayout(loud)
        lo.addRow(tr("True peak at most (dBTP)"), self.f_peak)
        lo.addRow(tr("Programme loudness (LUFS)"), self.f_lufs)

        # Tolerance
        self.f_frames = Field("int", "qc.profile.frameCount", self)
        self.f_duration = Levels("float", "qc.profile.durationMs", self)
        self.f_offset = Levels("float", "qc.profile.avOffsetMs", self)
        self.f_streams = _combo("qc.profile.unexpectedStreams", STREAMS, labels, self)
        tol = QWidget(self)
        t = QFormLayout(tol)
        self.decode_note = QLabel(tr("A file with decode errors always fails."), self)
        t.addRow(self.decode_note)
        t.addRow(tr("Frame count may differ by"), self.f_frames)
        t.addRow(tr("Duration may differ by (ms)"), self.f_duration)
        t.addRow(tr("Audio and picture end apart by (ms)"), self.f_offset)
        t.addRow(tr("Streams the plan does not expect"), self.f_streams)

        # Checks: the rows written by hand (the format and tolerance rows are made from the tabs)
        self.checks = QTableWidget(0, 5, self)
        self.checks.setObjectName("qc.profile.checks")
        self.checks.setHorizontalHeaderLabels([tr("Check"), tr("Requirement"), tr("Passes from"), tr("Passes to"), tr("Warns outside")])
        self.checks.verticalHeader().setVisible(False)

        self.tabs = QTabWidget(self)
        self.tabs.setObjectName("qc.profile.tabs")
        for page, name in (
            (general, tr("General")),
            (video, tr("Container and video")),
            (audio, tr("Audio")),
            (loud, tr("Loudness")),
            (tol, tr("Tolerance")),
            (self.checks, tr("Checks")),
        ):
            self.tabs.addTab(page, name)

        self.save_button = QPushButton(tr("Save"), self)
        self.save_button.setObjectName("qc.profile.save")
        self.save_button.clicked.connect(self.save)
        self.revert_button = QPushButton(tr("Discard Changes"), self)
        self.revert_button.setObjectName("qc.profile.revert")
        self.revert_button.clicked.connect(self.revert)
        self.delete_button = QPushButton(tr("Delete"), self)
        self.delete_button.setObjectName("qc.profile.delete")
        self.delete_button.clicked.connect(self.delete)
        close = QPushButton(tr("Close"), self)
        close.setObjectName("qc.profile.close")
        close.clicked.connect(self.close)
        buttons = QHBoxLayout()
        buttons.addWidget(self.save_button)
        buttons.addWidget(self.revert_button)
        buttons.addWidget(self.delete_button)
        buttons.addStretch(1)
        buttons.addWidget(close)

        lay = QVBoxLayout(self)
        lay.addWidget(self.source_label)
        lay.addWidget(self.tabs, 1)
        lay.addWidget(self.message)
        lay.addLayout(buttons)
        self.resize(640, 520)

    # -- opening

    def open_for(self, profile_id: str) -> None:
        self.show()
        self.raise_()
        self._request(profile_id)

    def revert(self) -> None:
        if self.profile_id:
            self._request(self.profile_id)

    def _request(self, profile_id: str) -> None:
        self._generation += 1
        gen = self._generation
        self.message.setText("")
        if not self.engine.running:
            self.message.setText(tr("The engine is not running."))
            return

        def got(reply: Any, _blob: bytes | None = None) -> None:
            if gen == self._generation:
                self.load(reply.get("result", reply) if isinstance(reply, dict) else {})

        self.engine.execute("qc.profiles.get", {"id": profile_id}, on_reply=got, on_error=self._failed)

    def _failed(self, error: Any) -> None:
        self.message.setText(str(error.get("message") if isinstance(error, dict) else error))

    def load(self, profile: dict[str, Any]) -> None:
        """Shows a profile (the ``qc.profiles.get`` result)."""
        try:
            self.doc = tomllib.loads(str(profile.get("toml", "")))
        except tomllib.TOMLDecodeError as e:
            self.message.setText(str(e))
            return
        self.source = str(profile.get("source", "user"))
        self.profile_id = str(profile.get("id", ""))
        builtin = self.source == "builtin"
        d = self.doc
        self.source_label.setText(
            tr("This is a built-in profile. Give it your own name and save it: the copy is yours to change.") if builtin else tr("Your own profile. Saving it raises its version.")
        )
        self.f_id.set_value("my-" + self.profile_id if builtin else self.profile_id)
        self.f_id.edit.setReadOnly(not builtin)
        self.f_title.set_value(("My " + str(d.get("title", ""))) if builtin else d.get("title"))
        self.f_description.setPlainText(str(d.get("description", "")))
        self._select(self.f_review, d.get("human_review", "mandatory"))
        self.version_label.setText(str(1 if builtin else d.get("version", 1)))
        self.f_container.set_value(_dig(d, "target", "container", "allow"))
        self.f_vcodec.set_value(_dig(d, "target", "video", "codec"))
        self.f_vdepth.set_value(_dig(d, "target", "video", "bit_depth"))
        self.f_chroma.set_value(_dig(d, "target", "video", "chroma"))
        self._select(self.f_alpha, _dig(d, "target", "video", "alpha") or "ignore")
        self.f_acodec.set_value(_dig(d, "target", "audio", "codec"))
        self.f_arate.set_value(_dig(d, "target", "audio", "sample_rate"))
        self.f_adepth.set_value(_dig(d, "target", "audio", "bit_depth"))
        self.f_peak.set_value(_dig(d, "target", "loudness", "true_peak_max"))
        self.f_lufs.set_value(_dig(d, "target", "loudness", "integrated"))
        self.f_frames.set_value(_dig(d, "tolerance", "frame_count"))
        self.f_duration.set_value(_ms_levels(_dig(d, "tolerance", "duration_ms")))
        self.f_offset.set_value(_ms_levels(_dig(d, "tolerance", "av_offset_ms")))
        self._select(self.f_streams, _dig(d, "tolerance", "unexpected_streams") or "none")
        self._fill_checks(_table(d.get("checks")))
        self.save_button.setText(tr("Save as My Profile") if builtin else tr("Save"))
        self.delete_button.setEnabled(not builtin)
        self.message.setText("")

    @staticmethod
    def _select(combo: QComboBox, value: Any) -> None:
        i = combo.findData(value)
        combo.setCurrentIndex(i if i >= 0 else 0)

    def _fill_checks(self, checks: Doc) -> None:
        self.checks.setRowCount(0)
        for cid, spec in checks.items():
            s = _table(spec)
            row = self.checks.rowCount()
            self.checks.insertRow(row)
            name = QTableWidgetItem(str(cid))
            name.setFlags(Qt.ItemFlag.ItemIsEnabled)
            self.checks.setItem(row, 0, name)
            req = QComboBox(self.checks)
            req.setObjectName(f"qc.profile.check.{cid}.requirement")
            req.addItem(tr("Mandatory"), "mandatory")
            req.addItem(tr("Optional"), "optional")
            req.setCurrentIndex(1 if s.get("requirement") == "optional" else 0)
            self.checks.setCellWidget(row, 1, req)
            p = _table(s.get("pass"))
            a = _table(s.get("accept"))
            self.checks.setItem(row, 2, QTableWidgetItem(_num(p.get("min"))))
            self.checks.setItem(row, 3, QTableWidgetItem(_num(p.get("max"))))
            self.checks.setItem(row, 4, QTableWidgetItem(_band(a)))

    # -- reading the form back

    def collect(self) -> Doc:
        """The profile document with the fields of the form. Every bad field is marked; if any
        is, ``ValueError`` is raised once all of them have been read."""
        bad: list[str] = []

        def val(field: Any) -> Any:
            try:
                return field.value()
            except ValueError:
                bad.append(field.objectName() if hasattr(field, "objectName") else "")
                return None

        d: Doc = {k: v for k, v in self.doc.items()}
        new_id = val(self.f_id)
        if not new_id:
            self.f_id.error.setText(tr("Needed"))
            bad.append("id")
        title = val(self.f_title)
        if not title:
            self.f_title.error.setText(tr("Needed"))
            bad.append("title")
        d["id"] = new_id
        d["title"] = title
        d["description"] = self.f_description.toPlainText().strip()
        d["human_review"] = self.f_review.currentData()
        d["version"] = 1 if self.source == "builtin" else int(d.get("version", 1))
        for tab in ("target", "tolerance"):
            if isinstance(d.get(tab), dict):
                d[tab] = _copy(d[tab])
        _put(d, ("target", "container", "allow"), val(self.f_container))
        _put(d, ("target", "video", "codec"), val(self.f_vcodec))
        _put(d, ("target", "video", "bit_depth"), val(self.f_vdepth))
        _put(d, ("target", "video", "chroma"), val(self.f_chroma))
        alpha = self.f_alpha.currentData()
        keep_alpha = alpha != "ignore" or _dig(d, "target", "video", "alpha") is not None
        _put(d, ("target", "video", "alpha"), alpha if keep_alpha else None)
        _put(d, ("target", "audio", "codec"), val(self.f_acodec))
        _put(d, ("target", "audio", "sample_rate"), val(self.f_arate))
        _put(d, ("target", "audio", "bit_depth"), val(self.f_adepth))
        _put(d, ("target", "loudness", "true_peak_max"), val(self.f_peak))
        _put(d, ("target", "loudness", "integrated"), val(self.f_lufs))
        _put(d, ("tolerance", "frame_count"), val(self.f_frames))
        _put(d, ("tolerance", "duration_ms"), _ms_doc(val(self.f_duration)))
        _put(d, ("tolerance", "av_offset_ms"), _ms_doc(val(self.f_offset)))
        streams = self.f_streams.currentData()
        _put(d, ("tolerance", "unexpected_streams"), None if streams == "none" else streams)
        if isinstance(d.get("checks"), dict):
            try:
                d["checks"] = self._collect_checks(d["checks"])
            except ValueError:
                bad.append("checks")
        if bad:
            raise ValueError(", ".join(bad))
        return d

    def _collect_checks(self, old: Doc) -> Doc:
        out: Doc = {}
        for row in range(self.checks.rowCount()):
            name_item = self.checks.item(row, 0)
            cid = name_item.text() if name_item is not None else ""
            spec: Doc = {}
            req = self.checks.cellWidget(row, 1)
            if isinstance(req, QComboBox) and req.currentData() == "optional":
                spec["requirement"] = "optional"
            lo = self._cell_number(row, 2)
            hi = self._cell_number(row, 3)
            bounds = {k: x for k, x in (("min", lo), ("max", hi)) if x is not None}
            if bounds:
                spec["pass"] = bounds
            elif isinstance(old.get(cid), dict) and isinstance(old[cid].get("pass"), dict):
                spec["pass"] = old[cid]["pass"]
            if isinstance(old.get(cid), dict) and isinstance(old[cid].get("accept"), dict):
                spec["accept"] = old[cid]["accept"]  # the warning band is edited in the file for these rows
            out[cid] = spec
        return out

    def _cell_number(self, row: int, col: int) -> float | None:
        item = self.checks.item(row, col)
        text = item.text().strip().replace(",", ".") if item else ""
        if not text:
            return None
        try:
            return float(text)
        except ValueError:
            self.tabs.setCurrentIndex(5)
            self.checks.setCurrentCell(row, col)
            self.message.setText(tr("Not a valid value"))
            raise

    # -- actions

    def save(self) -> None:
        self.message.setText("")
        try:
            doc = self.collect()
        except ValueError:
            self.message.setText(tr("Some values are not valid; they are marked next to the field."))
            return
        if not self.engine.running:
            self.message.setText(tr("The engine is not running."))
            return
        self.save_button.setEnabled(False)
        self.engine.execute("qc.profiles.save", {"toml": dump_toml(doc)}, on_reply=self._saved, on_error=self._save_failed)

    def _saved(self, reply: Any, _blob: bytes | None = None) -> None:
        self.save_button.setEnabled(True)
        result = reply.get("result", reply) if isinstance(reply, dict) else {}
        pid = str(result.get("id", ""))
        self.message.setText(tr("Saved."))
        self.saved.emit(pid)
        self._request(pid)

    def _save_failed(self, error: Any) -> None:
        self.save_button.setEnabled(True)
        self._failed(error)

    def delete(self) -> None:
        if self.source != "user" or not self.profile_id or not self.engine.running:
            return
        pid = self.profile_id

        def gone(_reply: Any, _blob: bytes | None = None) -> None:
            self.deleted.emit(pid)
            self.close()

        self.engine.execute("qc.profiles.delete", {"id": pid}, on_reply=gone, on_error=self._failed)


# ---------------------------------------------------------------------------------------------


def _table(v: Any) -> Doc:
    return v if isinstance(v, dict) else {}


def _copy(v: Any) -> Any:
    return {k: _copy(x) for k, x in v.items()} if isinstance(v, dict) else v


def _num(v: Any) -> str:
    return "" if v is None else decimal(str(v))


def _band(a: Doc) -> str:
    lo, hi = a.get("min"), a.get("max")
    return "" if lo is None and hi is None else f"{_num(lo)} … {_num(hi)}"


def _ms_levels(t: Any) -> Doc | None:
    """``{pass = 42, accept = 84}`` (a tolerance in ms) as the symmetric bounds the form shows."""
    if not isinstance(t, dict) or "pass" not in t:
        return None
    out: Doc = {"pass": {"max": float(t["pass"])}}
    if t.get("accept") is not None:
        out["accept"] = {"max": float(t["accept"])}
    return out


def _ms_doc(levels: Doc | None) -> Doc | None:
    if not levels:
        return None
    p = levels["pass"].get("max")
    if p is None:
        return None
    out: Doc = {"pass": p}
    a = (levels.get("accept") or {}).get("max")
    if a is not None:
        out["accept"] = a
    return out
