"""The Export window's DCP engine choice: CFA4 or DCP-o-matic (plan CFA4-DCPOMATIC-001 phase 4,
owner decision D6, 2026-11-13).

For the DCP format the Media File section gets an Engine row (``export.dcpEngine``: CFA4 /
DCP-o-matic). DCP-o-matic can be chosen only when ``dcpomatic.status`` says the DCP-o-matic CFA4
ships is there; otherwise its item is greyed and the row's tooltip says why. With DCP-o-matic:

- the DCP-o-matic rows (:class:`~.dcpomatic_rows.DcpomaticRows`) show under the DCP rows, and only
  the DCP rows DCP-o-matic uses stay on: resolution, the Flat and Scope containers (DCP-o-matic
  2.18.51 has no 1.90 container), content kind, subtitles from the first caption track, and the
  package and subtitle languages (plan CFA4-DCPOMATIC-002 K3: the package language is required,
  without it DCP-o-matic would mark the sound en-US); Stereoscopic 3D (DCP-o-matic takes the eyes
  as two files: Tools ▸ Video Tools ▸ Publish), immersive audio and the subtitle font are CFA4's
  own export and are greyed; the Binaural stereo
  (headphone) audio row is greyed too, and the request always asks for the speaker mix
  (plan CFA4-DCPOMATIC-002 K1);
- the Summary says that DCP-o-matic makes the DCP and how much disk space the intermediate master
  and the DCP need (``export.resolve``'s ``dcpomatic.space``); too little space, a missing
  package language (``dcpomatic.languageMissing``) or a missing DCP-o-matic is the window's red
  problem line, so Export and Send to Queue stay off; a 96, 100
  or 120 fps export says that DCP-o-matic makes the DCP at half that rate (``dcpomatic.frameRate``,
  plan CFA4-DCPOMATIC-002 K2);
- the export goes to the queue like any other, with its progress and cancel (the engine renders
  the master, runs DCP-o-matic and removes the master).

The panel holds no logic of its own: it sends ``dcpEngine`` and ``dcpomatic`` and shows the replies.
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any, cast

from PySide6.QtCore import QObject
from PySide6.QtGui import QStandardItemModel
from PySide6.QtWidgets import QComboBox, QFormLayout

from ..i18n import tr
from .dcpomatic_rows import DcpomaticRows, frame_rate_text, space_text, unavailable_reason

if TYPE_CHECKING:
    from .export import ExportDialog

ENGINES = (("cfa4", "CFA4"), ("dcpomatic", "DCP-o-matic"))  # product names, not translated


class ExportDcpomatic(QObject):
    def __init__(self, dialog: ExportDialog, form: QFormLayout) -> None:
        super().__init__(dialog)
        self.dialog = dialog
        self.form = form
        self.status: Any = None
        self.wanted = False  # File ▸ Export ▸ DCP with DCP-o-matic… waits for the status
        self.engine = QComboBox(dialog)
        self.engine.setObjectName("export.dcpEngine")
        for key, label in ENGINES:
            self.engine.addItem(label, key)
        self.rows = DcpomaticRows(dialog, "export")
        # the Engine row right above the DCP rows, the DCP-o-matic rows right below them
        row, _role = cast(tuple[int, Any], form.getWidgetPosition(dialog.dcp_resolution))
        form.insertRow(max(0, row), tr("DCP engine"), self.engine)
        after, _role = cast(tuple[int, Any], form.getWidgetPosition(dialog.imf_lossless))
        for i, (label, w) in enumerate(
            (
                (tr("DCP standard"), self.rows.standard),
                (tr("Audio channels"), self.rows.audio_channels),
                (tr("Video bit rate"), self.rows.bit_rate),
                ("", self.rows.encrypt),
                ("", self.rows.encrypt_note),
            )
        ):
            form.insertRow(after + 1 + i, label, w)
        self.engine.currentIndexChanged.connect(self._engine_changed)
        self.rows.changed.connect(dialog._changed)
        self._set_available(False, tr("DCP-o-matic status is not known yet."))
        self.sync()

    # ----- state -----
    def chosen(self) -> bool:
        """DCP-o-matic is the engine of the DCP being set up."""
        return self.engine.isEnabled() and self.engine.currentData() == "dcpomatic"

    def refresh_status(self) -> None:
        """Ask the engine whether the DCP-o-matic CFA4 ships is there (an engine without the
        command has none)."""
        if "dcpomatic.status" not in getattr(getattr(self.dialog.parent(), "registry", None), "commands", {"dcpomatic.status": None}):
            self.show_status({"available": False, "error": tr("This engine has no DCP-o-matic support.")})
            return
        self.dialog.engine.execute("dcpomatic.status", {}, on_reply=lambda r, _b: self.show_status(r), on_error=lambda m: self.show_status({"available": False, "error": m}))

    def show_status(self, status: Any) -> None:
        self.status = status
        why = unavailable_reason(status)
        self._set_available(not why, why)
        if self.wanted:
            self.wanted = False
            self.choose()

    def choose_when_ready(self) -> None:
        """:meth:`choose` now, and again when the status the window asked for arrives."""
        self.wanted = not self.choose()

    def _set_available(self, available: bool, why: str) -> None:
        model = self.engine.model()
        if isinstance(model, QStandardItemModel):
            item = model.item(self.engine.findData("dcpomatic"))
            if item is not None:
                item.setEnabled(available)
                item.setToolTip(why)
        self.engine.setToolTip("" if available else why)
        if not available and self.engine.currentData() == "dcpomatic":
            self.engine.setCurrentIndex(self.engine.findData("cfa4"))
        self.sync()

    def choose(self) -> bool:
        """File ▸ Export ▸ DCP with DCP-o-matic…: the DCP format with the DCP-o-matic engine (False
        when it cannot be chosen)."""
        d = self.dialog
        i = d.format.findData("dcp")
        if i < 0:
            return False
        d.format.setCurrentIndex(i)
        j = self.engine.findData("dcpomatic")
        model = self.engine.model()
        item = model.item(j) if isinstance(model, QStandardItemModel) else None
        if item is None or not item.isEnabled():
            return False
        self.engine.setCurrentIndex(j)
        return True

    # ----- rows -----
    def _engine_changed(self) -> None:
        # the window's own format rules first (they turn the CFA4 rows back on), then this engine's
        self.dialog._format_changed()
        self.dialog._changed()

    def sync(self) -> None:
        """The Engine row is on for the DCP format; the DCP-o-matic rows show with DCP-o-matic, and
        the DCP rows it does not use are greyed then."""
        d = self.dialog
        dcp = d.format.currentData() == "dcp"
        self.engine.setEnabled(dcp)
        on = self.chosen()
        self.rows.set_shown(self.form, on)
        # the headphone (binaural) mix is not for a cinema: greyed with DCP-o-matic (CFA4-DCPOMATIC-002 K1)
        export_rows = getattr(d, "rows", None)  # built after this part; the window syncs again then
        if export_rows is not None:
            export_rows.binaural.setEnabled(not on)
            export_rows.binaural.setToolTip(tr("A DCP plays on cinema speakers: DCP-o-matic gets the speaker mix.") if on else "")
        if dcp:
            for w in (d.dcp_stereo, d.dcp_immersive, d.dcp_subtitle_font, d.dcp_subtitle_font_browse):
                if on:
                    w.setEnabled(False)
            if on:
                for w in (d.dcp_iab_source, d.dcp_iab_browse, d.dcp_iab_fallback):
                    w.setEnabled(False)
        # DCP-o-matic 2.18.51 has no 1.90 (full) container
        model = d.dcp_aspect.model()
        full = d.dcp_aspect.findData("full")
        if isinstance(model, QStandardItemModel) and full >= 0:
            item = model.item(full)
            if item is not None:
                item.setEnabled(not on)
            if on and d.dcp_aspect.currentData() == "full":
                d.dcp_aspect.setCurrentIndex(d.dcp_aspect.findData("flat"))

    def patch_params(self, p: dict[str, Any]) -> None:
        """``dcpEngine`` for a DCP; with DCP-o-matic also ``dcpomatic``, and 2D and no immersive
        audio (DCP-o-matic's limits on this path)."""
        if p.get("format") != "dcp" and self.dialog.format.currentData() != "dcp":
            return
        if not self.chosen():
            p["dcpEngine"] = "cfa4"
            return
        p["dcpEngine"] = "dcpomatic"
        p["dcpomatic"] = self.rows.params()
        p["dcpStereo"] = "off"
        p["dcpImmersive"] = "off"
        # a cinema plays speakers: never the headphone (binaural) rendering (CFA4-DCPOMATIC-002 K1)
        settings = p.get("settings")
        settings = settings if isinstance(settings, dict) else p.setdefault("settings", {})
        audio = settings.get("audio")
        audio = audio if isinstance(audio, dict) else settings.setdefault("audio", {})
        audio["binaural"] = None
        p.pop("dcpIabSource", None)
        p.pop("dcpIabFallback", None)

    def summary(self, resolved: dict[str, Any]) -> tuple[str, str]:
        """The Summary line and the problem (empty when none) of ``export.resolve``'s ``dcpomatic``."""
        info = resolved.get("dcpomatic")
        if not isinstance(info, dict):
            return "", ""
        line = tr("The DCP is made by DCP-o-matic")
        space = space_text(info.get("space"))
        if space:
            line += ". " + space
        rate = frame_rate_text(info.get("frameRate"))
        if rate:
            line += ". " + rate
        problem = ""
        if info.get("available") is False:
            problem = unavailable_reason(info)
        elif info.get("languageMissing") is True:
            problem = tr("DCP-o-matic needs the package language: without it the sound would be marked as English (en-US).")
        elif isinstance(info.get("space"), dict) and info["space"].get("enough") is False:
            problem = tr("Not enough disk space for the intermediate master and the DCP.")
        return line, problem
