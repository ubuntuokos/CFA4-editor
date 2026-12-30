"""Tools ▸ Video Tools ▸ Stream Copy… (CFA4-SCE-001 P7b): copy the compressed packets of a source
file into MP4, QuickTime, MPEG-TS or M2TS without re-encoding.

A non-modal dialog that holds no copy logic of its own. **Analyze** runs ``export.analyze`` with
``"scope": "copy"``: the tracks, and for each guarantee and container whether the copy is allowed
(a refusal shows its ``COPY_…`` code and reason; nothing silently switches to another mode).
The **guarantee** is *Bit-exact* (payload bytes unchanged, MP4 / QuickTime only) or *Compatible*
(allowlisted Annex B / ADTS adapters, into a transport stream). **Plan** (``export.plan``) shows
the tracks and the adapters before anything is written, **Copy** (``export.start``) runs as a
background job the dialog follows with ``jobs.list`` and stops with ``export.cancel``, and
**Verify** (``export.validate``) checks a finished copy against its source again.

For a transport stream the MPEG-TS profile form is sent as ``tsProfile``; the engine validates it
(``export.plan`` reports ``tsProfile.problem``).

Every widget has an automation id (``streamCopy.*``) and the state is readable and settable as
JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QFileDialog,
    QFormLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QProgressBar,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .i18n import N_, tr
from .interaction.spin import CalcSpinBox

GUARANTEES = (
    ("bit-exact", N_("Bit-exact")),
    ("compatible", N_("Compatible")),
)
CONTAINERS = (
    ("mp4", "MP4"),
    ("mov", "QuickTime (MOV)"),
    ("mkv", "Matroska (MKV)"),
    ("webm", "WebM"),
    ("ts", "MPEG-TS"),
    ("m2ts", "M2TS (BDAV)"),
)
TS_CONTAINERS = ("ts", "m2ts")
# acronyms and format names are not translated
MUX_MODES = (("vbr", "VBR"), ("cbr", "CBR"))
SYSTEMS = (("systemA", "DVB"), ("systemB", "ATSC"))
TIMESTAMPS = (("shift", N_("Shift")), ("preserve", N_("Preserve")))
# the stable error codes of the engine (`CopyErrorCode`), each with a short translated text;
# an unknown code still shows the engine's own reason
COPY_ERROR_TEXTS = {
    "COPY_CODEC_UNSUPPORTED": N_("This codec cannot go into the chosen container."),
    "COPY_CONTAINER_UNSUPPORTED": N_("This container is not supported for copying."),
    "COPY_BOUNDARY_UNSAFE": N_("This cut point cannot be copied without re-encoding."),
    "COPY_PARAMS_MISMATCH": N_("The settings do not match the source."),
    "COPY_TIMESTAMP_INVALID": N_("The source has invalid timestamps."),
    "COPY_BITSTREAM_UNSUPPORTED": N_("This stream format cannot be copied unchanged."),
    "COPY_PAYLOAD_MODIFICATION_REQUIRED": N_("A bit-exact copy would need a change to the stream data."),
    "COPY_TRANSFORMATION_NOT_ALLOWED": N_("This change is not allowed in this copy mode."),
    "COPY_STRICT_VALIDATION_FAILED": N_("The bit-exact copy failed its check."),
    "COPY_COMPATIBLE_VALIDATION_FAILED": N_("The compatible copy failed its check."),
    "COPY_SOURCE_CHANGED": N_("The source file changed during the copy."),
    "COPY_IO_FAILED": N_("Reading or writing the file failed."),
    "COPY_CANCELLED": N_("Copy cancelled."),
    "EXPORT_ATOMIC_COMMIT_FAILED": N_("The output file could not be written safely."),
}


def copy_error_text(code: object, reason: object = "") -> str:
    """The translated text of an engine error code, with the code kept for support; an unknown
    code shows ``code: reason`` as the engine sent it."""
    key = str(code or "")
    text = COPY_ERROR_TEXTS.get(key)
    if text is None:
        return f"{key}: {reason}" if reason else key
    return f"{tr(text)} ({key})"


ID_ROLE = int(Qt.ItemDataRole.UserRole)
POLL_MS = 150
# the CBR rate range of the engine's profile check, Mbit/s
CBR_MBIT = (1, 200)


def extension(container: str) -> str:
    return {"mp4": ".mp4", "mov": ".mov", "mkv": ".mkv", "webm": ".webm", "ts": ".ts", "m2ts": ".m2ts"}.get(
        container, ""
    )


def default_output(source: str, container: str) -> str:
    """``clip.mp4`` → ``clip-copy.<ext>`` next to the source (empty for no usable source name)."""
    if not source:
        return ""
    stem = source.rsplit(".", 1)[0] if "." in source.rsplit("/", 1)[-1] else source
    return f"{stem}-copy{extension(container)}"


def allowed_targets(analysis: dict[str, Any] | None) -> dict[tuple[str, str], dict[str, Any]]:
    """The analysis' ``targets`` by (guarantee, container); malformed rows are skipped."""
    out: dict[tuple[str, str], dict[str, Any]] = {}
    rows = analysis.get("targets") if isinstance(analysis, dict) else None
    for row in rows if isinstance(rows, list) else []:
        if isinstance(row, dict) and isinstance(row.get("guarantee"), str) and isinstance(row.get("container"), str):
            out[(row["guarantee"], row["container"])] = row
    return out


class StreamCopyDialog(QDialog):
    def __init__(self, win: Any, item: int | None = None, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.item = item
        self.setObjectName("dialog.streamCopy")
        self.setWindowTitle(tr("Stream Copy"))
        self.setModal(False)
        self.resize(560, 700)
        self._analysis: dict[str, Any] | None = None
        self._targets_stale = False  # the track selection changed while a copy was running
        self._analyze_seq = 0  # numbers the first-pass analyses; a source change retires the one on its way
        self._plan: dict[str, Any] | None = None
        self._job: int | None = None
        self._timer = QTimer(self)
        self._timer.setInterval(POLL_MS)
        self._timer.timeout.connect(self._poll)

        root = QVBoxLayout(self)
        form = QFormLayout()
        row = QHBoxLayout()
        self.source = QLineEdit()
        self.source.setObjectName("streamCopy.source")
        self.source.setPlaceholderText(tr("Source"))
        self.source.textChanged.connect(self._source_changed)
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("streamCopy.browseSource")
        browse.clicked.connect(lambda _c=False: self.browse_source())
        row.addWidget(self.source, 1)
        row.addWidget(browse)
        form.addRow(tr("Source:"), row)
        root.addLayout(form)
        self.analyze = QPushButton(tr("Analyze"))
        self.analyze.setObjectName("streamCopy.analyze")
        self.analyze.clicked.connect(lambda _c=False: self.run_analyze())
        root.addWidget(self.analyze)

        root.addWidget(QLabel(f"{tr('Tracks')}:"))
        self.tracks = QListWidget()
        self.tracks.setObjectName("streamCopy.tracks")
        self.tracks.itemChanged.connect(lambda _i: self._tracks_changed())
        root.addWidget(self.tracks, 1)

        opts = QFormLayout()
        self.guarantee = QComboBox()
        self.guarantee.setObjectName("streamCopy.guarantee")
        for key, label in GUARANTEES:
            self.guarantee.addItem(tr(label), key)
        self.guarantee.currentIndexChanged.connect(lambda _i: self._targets_changed())
        opts.addRow(f"{tr('Guarantee')}:", self.guarantee)
        self.container = QComboBox()
        self.container.setObjectName("streamCopy.container")
        for key, label in CONTAINERS:
            self.container.addItem(label, key)
        self.container.currentIndexChanged.connect(lambda _i: self._container_changed())
        opts.addRow(f"{tr('Container')}:", self.container)
        self.why = QLabel("")
        self.why.setObjectName("streamCopy.why")
        self.why.setWordWrap(True)
        opts.addRow("", self.why)
        orow = QHBoxLayout()
        self.output = QLineEdit()
        self.output.setObjectName("streamCopy.output")
        self.output.textChanged.connect(lambda _t: self._invalidate_plan())
        obrowse = QPushButton(tr("Browse…"))
        obrowse.setObjectName("streamCopy.browseOutput")
        obrowse.clicked.connect(lambda _c=False: self.browse_output())
        orow.addWidget(self.output, 1)
        orow.addWidget(obrowse)
        opts.addRow(tr("Output:"), orow)
        self.overwrite = QCheckBox(tr("Overwrite"))
        self.overwrite.setObjectName("streamCopy.overwrite")
        opts.addRow("", self.overwrite)
        root.addLayout(opts)

        self.profile_box = QGroupBox(tr("MPEG-TS profile"))
        self.profile_box.setObjectName("streamCopy.profile")
        pf = QFormLayout(self.profile_box)
        self.service_name = QLineEdit()
        self.service_name.setObjectName("streamCopy.serviceName")
        pf.addRow(f"{tr('Service name')}:", self.service_name)
        self.service_provider = QLineEdit()
        self.service_provider.setObjectName("streamCopy.serviceProvider")
        pf.addRow(f"{tr('Service provider')}:", self.service_provider)
        self.system = QComboBox()
        self.system.setObjectName("streamCopy.system")
        for key, label in SYSTEMS:
            self.system.addItem(tr(label), key)
        pf.addRow(f"{tr('System')}:", self.system)
        self.mux = QComboBox()
        self.mux.setObjectName("streamCopy.mux")
        for key, label in MUX_MODES:
            self.mux.addItem(tr(label), key)
        self.mux.currentIndexChanged.connect(lambda _i: self._mux_changed())
        pf.addRow(f"{tr('Multiplex')}:", self.mux)
        self.rate = CalcSpinBox()
        self.rate.setObjectName("streamCopy.muxRate")
        self.rate.setRange(*CBR_MBIT)
        self.rate.setValue(20)
        self.rate.setSuffix(" Mbit/s")
        self.rate.setEnabled(False)
        pf.addRow("CBR:", self.rate)
        self.timestamps = QComboBox()
        self.timestamps.setObjectName("streamCopy.timestamps")
        for key, label in TIMESTAMPS:
            self.timestamps.addItem(tr(label), key)
        pf.addRow(f"{tr('Timestamps')}:", self.timestamps)
        self.profile_box.setVisible(False)
        root.addWidget(self.profile_box)

        self.plan_view = QLabel("")
        self.plan_view.setObjectName("streamCopy.plan")
        self.plan_view.setWordWrap(True)
        root.addWidget(self.plan_view)
        self.progress = QProgressBar()
        self.progress.setObjectName("streamCopy.progress")
        self.progress.setRange(0, 1000)
        self.progress.setVisible(False)
        root.addWidget(self.progress)
        self.status = QLabel("")
        self.status.setObjectName("streamCopy.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.plan_button = QPushButton(tr("Plan"))
        self.plan_button.setObjectName("streamCopy.planButton")
        self.plan_button.clicked.connect(lambda _c=False: self.run_plan())
        self.copy = QPushButton(tr("Copy"))
        self.copy.setObjectName("streamCopy.copy")
        self.copy.clicked.connect(lambda _c=False: self.run_copy())
        self.verify = QPushButton(tr("Verify"))
        self.verify.setObjectName("streamCopy.verify")
        self.verify.clicked.connect(lambda _c=False: self.run_verify())
        close = QPushButton(tr("Close"))
        close.setObjectName("streamCopy.close")
        close.clicked.connect(self.close)
        for b in (self.plan_button, self.copy, self.verify):
            buttons.addWidget(b)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self._refresh_buttons()

    # ----- state -----
    def guarantee_id(self) -> str:
        return str(self.guarantee.currentData())

    def container_id(self) -> str:
        return str(self.container.currentData())

    def is_ts(self) -> bool:
        return self.container_id() in TS_CONTAINERS

    def running(self) -> bool:
        return self._job is not None

    def selected_tracks(self) -> list[int]:
        out: list[int] = []
        for i in range(self.tracks.count()):
            it = self.tracks.item(i)
            if it is not None and it.checkState() == Qt.CheckState.Checked:
                out.append(int(it.data(ID_ROLE)))
        return out

    def source_params(self) -> dict[str, Any]:
        path = self.source.text().strip()
        if path:
            return {"path": path}
        return {"item": self.item} if self.item is not None else {}

    def ts_profile(self) -> dict[str, Any]:
        """The ``tsProfile`` of the form (the packet format follows the container)."""
        mux: dict[str, Any] = {"mode": str(self.mux.currentData())}
        if mux["mode"] == "cbr":
            mux["muxRate"] = self.rate.value() * 1_000_000
        return {
            "output": "m2ts192" if self.container_id() == "m2ts" else "ts188",
            "mux": mux,
            "system": str(self.system.currentData()),
            "serviceName": self.service_name.text(),
            "serviceProvider": self.service_provider.text(),
            "timestamps": str(self.timestamps.currentData()),
        }

    def params(self) -> dict[str, Any]:
        """The parameters of ``export.plan`` / ``export.start`` / ``export.validate``."""
        p: dict[str, Any] = {
            "scope": "copy",
            **self.source_params(),
            "guarantee": self.guarantee_id(),
            "container": self.container_id(),
            "output": self.output.text().strip(),
        }
        if self._analysis is not None:
            p["tracks"] = self.selected_tracks()
        if self.overwrite.isChecked():
            p["overwrite"] = True
        if self.is_ts():
            p["tsProfile"] = self.ts_profile()
        return p

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.text(),
            "guarantee": self.guarantee_id(),
            "container": self.container_id(),
            "output": self.output.text(),
            "overwrite": self.overwrite.isChecked(),
            "tracks": self.selected_tracks(),
            "analyzed": self._analysis is not None,
            "executable": bool(self._plan and self._plan.get("executable") is True),
            "running": self.running(),
            "serviceName": self.service_name.text(),
            "serviceProvider": self.service_provider.text(),
            "mux": self.mux.currentData(),
            "muxRateMbit": self.rate.value(),
            "system": self.system.currentData(),
            "timestamps": self.timestamps.currentData(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        for key, box in (
            ("guarantee", self.guarantee),
            ("container", self.container),
            ("mux", self.mux),
            ("system", self.system),
            ("timestamps", self.timestamps),
        ):
            if key in patch:
                i = box.findData(patch[key])
                if i >= 0:
                    box.setCurrentIndex(i)
        for key, edit in (
            ("source", self.source),
            ("output", self.output),
            ("serviceName", self.service_name),
            ("serviceProvider", self.service_provider),
        ):
            if key in patch and isinstance(patch[key], str):
                edit.setText(patch[key])
        if "overwrite" in patch:
            self.overwrite.setChecked(bool(patch["overwrite"]))
        if isinstance(patch.get("muxRateMbit"), int) and not isinstance(patch.get("muxRateMbit"), bool):
            self.rate.setValue(int(patch["muxRateMbit"]))

    # ----- the form -----
    def browse_source(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, tr("Source"), self.source.text(), "(*.mp4 *.m4v *.mov *.mkv *.webm *.mka)"
        )
        if path:
            self.source.setText(path)

    def browse_output(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Output"), self.output.text())
        if path:
            self.output.setText(path)

    def _source_changed(self, _text: str = "") -> None:
        self._analysis = None
        self._analyze_seq += 1
        if not self.running():
            self.status.setText("")  # an analysis still on its way is for the old source
        self._invalidate_plan()
        self.tracks.clear()
        self._targets_changed()
        if not self.output.text().strip():
            self.output.setText(default_output(self.source.text().strip(), self.container_id()))

    def _tracks_changed(self) -> None:
        """The selection changes what each container allows: ask the engine again (targets only)."""
        self._invalidate_plan()
        if self._analysis is None:
            return
        if self.running():
            self._targets_stale = True  # asked again when the copy finishes
            return

        asked = (self.source_params(), self.selected_tracks())

        def got(result: Any, _blob: bytes | None) -> None:
            # a late answer must describe the source and selection as they are now
            if not isinstance(result, dict) or self._analysis is None:
                return
            if (self.source_params(), self.selected_tracks()) != asked:
                return
            self._analysis = {**self._analysis, "targets": result.get("targets")}
            self._targets_changed()

        self.engine.execute(
            "export.analyze",
            {"scope": "copy", **asked[0], "tracks": asked[1]},
            on_reply=got,
            on_error=lambda message: self._analyze_failed(asked, message),
        )

    def _analyze_failed(self, asked: tuple[Any, Any], message: str) -> None:
        """A failed targets-only analysis only reports itself: it never touches a running copy."""
        if (self.source_params(), self.selected_tracks()) != asked:
            return  # an answer for an old selection
        self.status.setText(message)

    def _invalidate_plan(self) -> None:
        self._plan = None
        self.plan_view.setText("")
        self._refresh_buttons()

    def _mux_changed(self) -> None:
        self.rate.setEnabled(str(self.mux.currentData()) == "cbr")
        self._invalidate_plan()

    def _container_changed(self) -> None:
        self.profile_box.setVisible(self.is_ts())
        # the output's extension follows the container when it was the default one
        out = self.output.text().strip()
        if out:
            stem = out.rsplit(".", 1)[0] if "." in out.rsplit("/", 1)[-1] else out
            self.output.setText(stem + extension(self.container_id()))
        self._targets_changed()

    def _targets_changed(self) -> None:
        """Grey out the containers the analysis refuses for this guarantee, and say why."""
        targets = allowed_targets(self._analysis)
        g = self.guarantee_id()
        model = self.container.model()
        for i in range(self.container.count()):
            row = targets.get((g, str(self.container.itemData(i))))
            item = model.item(i)  # type: ignore[attr-defined]
            if item is not None:
                item.setEnabled(row is None or row.get("allowed") is True)
        row = targets.get((g, self.container_id()))
        if row is not None and row.get("allowed") is not True:
            # move to the first container this guarantee allows
            for i in range(self.container.count()):
                other = targets.get((g, str(self.container.itemData(i))))
                if other is not None and other.get("allowed") is True:
                    self.container.setCurrentIndex(i)
                    break
            row = targets.get((g, self.container_id()))
        refused = [
            f"{label}: {copy_error_text(r.get('code', ''), r.get('reason', ''))}"
            for i, (key, label) in enumerate(CONTAINERS)
            if (r := targets.get((g, key))) is not None and r.get("allowed") is not True
        ]
        self.why.setText("; ".join(refused))
        self.profile_box.setVisible(self.is_ts())
        self._invalidate_plan()

    def _refresh_buttons(self) -> None:
        busy = self.running()
        ready = bool(self.source_params()) and bool(self.output.text().strip())
        self.analyze.setEnabled(bool(self.source_params()) and not busy)
        self.plan_button.setEnabled(ready and not busy)
        self.copy.setText(tr("Cancel") if busy else tr("Copy"))
        self.copy.setEnabled(busy or bool(self._plan and self._plan.get("executable") is True))
        self.verify.setEnabled(ready and not busy)

    # ----- the commands -----
    def run_analyze(self) -> None:
        self.status.setText(tr("Analyzing…"))
        asked = self.source_params()
        self._analyze_seq += 1
        seq = self._analyze_seq

        def got(result: Any, _blob: bytes | None) -> None:
            if self.source_params() != asked or seq != self._analyze_seq:
                return  # the answer is for a source (or an analysis) that is no longer current
            if not isinstance(result, dict):
                self.status.setText(tr("Analysis failed."))
                return
            self._analysis = result
            self._fill_tracks(result.get("tracks"))
            self._targets_changed()
            self.status.setText(tr("Done"))

        def failed(message: str) -> None:
            if self.source_params() != asked or seq != self._analyze_seq:
                return
            if self.running():  # a copy is running: its own polling reports the end
                self.status.setText(message)
                return
            self._failed(message)

        self.engine.execute("export.analyze", {"scope": "copy", **asked}, on_reply=got, on_error=failed)

    def _fill_tracks(self, tracks: Any) -> None:
        self.tracks.blockSignals(True)
        self.tracks.clear()
        for t in tracks if isinstance(tracks, list) else []:
            if not isinstance(t, dict) or not isinstance(t.get("track"), int) or isinstance(t.get("track"), bool):
                continue
            text = f"{tr('Track')} {t['track']}: {t.get('kind', '')}, {t.get('codec') or '?'}, {t.get('samples', 0)}"
            it = QListWidgetItem(text)
            it.setData(ID_ROLE, int(t["track"]))
            it.setFlags(it.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            copyable = t.get("kind") in ("video", "audio") and t.get("samples", 0) != 0
            it.setCheckState(Qt.CheckState.Checked if copyable else Qt.CheckState.Unchecked)
            if not copyable:
                it.setFlags(it.flags() & ~Qt.ItemFlag.ItemIsUserCheckable & ~Qt.ItemFlag.ItemIsEnabled)
            self.tracks.addItem(it)
        self.tracks.blockSignals(False)

    def run_plan(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            self._plan = result if isinstance(result, dict) else None
            self.plan_view.setText(self.describe_plan(self._plan))
            self._refresh_buttons()

        self.engine.execute("export.plan", self.params(), on_reply=got, on_error=self._failed)

    @staticmethod
    def describe_plan(plan: dict[str, Any] | None) -> str:
        """The plan as text: what is copied, which adapters change the framing, what blocks it."""
        if plan is None:
            return ""
        lines: list[str] = []
        tracks = plan.get("tracks")
        if isinstance(tracks, list):
            lines.append(f"{tr('Tracks')}: {len(tracks)}")
        for tr_ in plan.get("transformations", []) if isinstance(plan.get("transformations"), list) else []:
            if isinstance(tr_, dict):
                lines.append(f"{tr('Track')} {tr_.get('track')}: {tr_.get('adapter')}")
        for b in plan.get("blockers", []) if isinstance(plan.get("blockers"), list) else []:
            if isinstance(b, dict):
                lines.append(copy_error_text(b.get("code", ""), b.get("reason", "")))
        profile = plan.get("tsProfile")
        if isinstance(profile, dict) and profile.get("valid") is False:
            lines.append(f"{tr('MPEG-TS profile')}: {profile.get('problem', '')}")
        if plan.get("executable") is True:
            lines.append(tr("Ready"))
        return "\n".join(lines)

    def run_copy(self) -> None:
        """Start the copy as a background job; while it runs the button cancels it."""
        if self.running():
            self.cancel()
            return

        def started(result: Any, _blob: bytes | None) -> None:
            job = result.get("job") if isinstance(result, dict) else None
            if not isinstance(job, int) or isinstance(job, bool):
                self.status.setText(tr("Stream Copy failed."))
                return
            self._job = job
            self.progress.setValue(0)
            self.progress.setVisible(True)
            self._timer.start()
            self.status.setText(tr("Copying…"))
            self._refresh_buttons()

        self.engine.execute("export.start", self.params(), on_reply=started, on_error=self._failed)

    def cancel(self) -> None:
        if self._job is not None:
            self.engine.execute("export.cancel", {"job": self._job}, on_error=self._failed)
            self.status.setText(tr("Cancelling…"))

    def _poll(self) -> None:
        job = self._job
        if job is None:
            self._timer.stop()
            return

        def got(result: Any, _blob: bytes | None) -> None:
            if self._job != job:
                return
            row = (
                next((j for j in result if isinstance(j, dict) and j.get("id") == job), None)
                if isinstance(result, list)
                else None
            )
            if row is None:
                return
            progress = row.get("progress")
            if isinstance(progress, (int, float)) and not isinstance(progress, bool):
                self.progress.setValue(max(0, min(1000, round(float(progress) * 1000))))
            if row.get("finished") is True:
                self._finished(row)

        self.engine.execute("jobs.list", {}, on_reply=got, on_error=self._failed)

    def _finished(self, row: dict[str, Any]) -> None:
        self._timer.stop()
        self._job = None
        self.progress.setVisible(False)
        result = row.get("result")
        if isinstance(result, dict) and "error" in result:
            self.status.setText(str(result["error"]))
        elif isinstance(result, dict):
            self.status.setText(
                f"{tr('Done')}: {result.get('path', '')} ({result.get('bytes', 0)} B). {row.get('status', '')}"
            )
        else:
            self.status.setText(tr("Done"))
        self._refresh_buttons()
        if self._targets_stale:
            self._targets_stale = False
            self._tracks_changed()

    def run_verify(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            if not isinstance(result, dict):
                self.status.setText(tr("Stream Copy failed."))
            elif result.get("passed") is True:
                v = result.get("validation")
                self.status.setText(f"{tr('Verified')}: {v.get('result', '') if isinstance(v, dict) else ''}")
            else:
                self.status.setText(copy_error_text(result.get("code", ""), result.get("reason", "")))

        self.engine.execute("export.validate", self.params(), on_reply=got, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self._timer.stop()
        self._job = None
        self.progress.setVisible(False)
        self.status.setText(message)
        self._refresh_buttons()
        if self._targets_stale:  # a selection changed while the copy ran: ask for the targets now
            self._targets_stale = False
            self._tracks_changed()


def open_stream_copy(win: Any, item: int | None = None) -> StreamCopyDialog:
    """Shows the dialog (one per window); ``item`` is the Source monitor's clip, if any."""
    if isinstance(item, bool) or not isinstance(item, int):
        item = None
    dlg = getattr(win, "stream_copy", None)
    if dlg is None:
        dlg = StreamCopyDialog(win, item, win)
        win.stream_copy = dlg
    else:
        dlg.item = item
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
