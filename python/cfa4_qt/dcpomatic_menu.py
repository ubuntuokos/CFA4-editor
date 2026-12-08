"""The DCP-o-matic menu items (plan CFA4-DCPOMATIC-001 phase 4, owner decision 2026-11-13).

- **Tools ▸ Video Tools ▸ Publish** (``menu.Tools.Video.Publish``):
  - DCP with DCP-o-matic… (``tools.video.publish.dcpomatic``): a DCP from any video file on the
    computer (``panels/dcpomatic_publish.py``);
  - Create KDM… (``tools.video.publish.createKdm``): KDMs for an encrypted DCP-o-matic DCP
    (``panels/dcpomatic_kdm.py``).
- **File ▸ Export**:
  - DCP with DCP-o-matic… (``qt.file.export.dcpomatic``): the current sequence, in the Export
    window with the DCP format and the DCP-o-matic engine;
  - Create KDM… (``qt.file.export.createKdm``).

Every item is greyed while the DCP-o-matic CFA4 ships is missing or damaged
(``dcpomatic.status``), and its tooltip says why; the sequence item also while no sequence is open.
The items hold no logic: they open the windows, which drive the engine.
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

from PySide6.QtGui import QAction
from PySide6.QtWidgets import QMenu

from .i18n import tr
from .panels.dcpomatic_kdm import CreateKdmDialog
from .panels.dcpomatic_publish import PublishDcpDialog
from .panels.dcpomatic_rows import unavailable_reason

if TYPE_CHECKING:
    from .main_window import MainWindow

STATUS = "dcpomatic.status"


def _has_backend(win: MainWindow) -> bool:
    return STATUS in getattr(win.registry, "commands", {STATUS: None})


def open_publish(win: MainWindow) -> None:
    dlg = win.dcpomatic_publish
    if not isinstance(dlg, PublishDcpDialog):
        dlg = win.dcpomatic_publish = PublishDcpDialog(win.engine, win)
    dlg.open_with_file()


def open_create_kdm(win: MainWindow) -> None:
    dlg = win.dcpomatic_kdm
    if not isinstance(dlg, CreateKdmDialog):
        dlg = win.dcpomatic_kdm = CreateKdmDialog(win.engine, win)
    dlg.open_window()


def export_with_dcpomatic(win: MainWindow) -> None:
    """The Export window for the current sequence, DCP format, DCP-o-matic engine."""
    win.open_export()
    dlg = getattr(win, "export_dialog", None)
    part = getattr(dlg, "dcpomatic", None)
    if part is not None:
        part.choose_when_ready()


def _follow_status(win: MainWindow, actions: list[tuple[QAction, bool]]) -> None:
    """Grey ``actions`` (``(action, needs a sequence)``) by ``dcpomatic.status``, asked now."""

    def show(status: Any) -> None:
        why = unavailable_reason(status)
        for action, needs_sequence in actions:
            try:
                action.setEnabled(not why and (not needs_sequence or win.sequence is not None))
                action.setToolTip(why)
            except RuntimeError:  # the menu was rebuilt meanwhile
                pass

    if not _has_backend(win):
        show({"available": False, "error": tr("This engine has no DCP-o-matic support.")})
        return
    win.engine.execute(STATUS, {}, on_reply=lambda r, _b: show(r), on_error=lambda m: show({"available": False, "error": m}))


def add_publish_menu(win: MainWindow, video: QMenu) -> QMenu:
    """Tools ▸ Video Tools ▸ Publish."""
    publish = video.addMenu(tr("Publish"))
    publish.setObjectName("menu.Tools.Video.Publish")
    dcp = publish.addAction(tr("DCP with DCP-o-matic…"))
    dcp.setObjectName("tools.video.publish.dcpomatic")
    dcp.triggered.connect(lambda _c=False: open_publish(win))
    kdm = publish.addAction(tr("Create KDM…"))
    kdm.setObjectName("tools.video.publish.createKdm")
    kdm.triggered.connect(lambda _c=False: open_create_kdm(win))
    items = [(dcp, False), (kdm, False)]
    for a, _n in items:
        a.setEnabled(False)
    publish.aboutToShow.connect(lambda: _follow_status(win, items))
    _follow_status(win, items)
    return publish


def add_export_items(win: MainWindow) -> list[QAction]:
    """File ▸ Export ▸ DCP with DCP-o-matic… and Create KDM…, at the end of the Export submenu."""
    export = win.menuBar().findChild(QMenu, "menu.File.Export")
    if export is None:
        return []
    export.addSeparator()
    dcp = export.addAction(tr("DCP with DCP-o-matic…"))
    dcp.setObjectName("qt.file.export.dcpomatic")
    dcp.triggered.connect(lambda _c=False: export_with_dcpomatic(win))
    kdm = export.addAction(tr("Create KDM…"))
    kdm.setObjectName("qt.file.export.createKdm")
    kdm.triggered.connect(lambda _c=False: open_create_kdm(win))
    items = [(dcp, True), (kdm, False)]
    for a, _n in items:
        a.setEnabled(False)
    export.aboutToShow.connect(lambda: _follow_status(win, items))
    _follow_status(win, items)
    return [dcp, kdm]
