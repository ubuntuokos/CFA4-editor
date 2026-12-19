"""Settings ▸ System ▸ **Logs and Diagnostics** and **Versions** (CFA4-SETTINGS-PAGES-001 §8, P7 and P8).

*Logs and Diagnostics* is a schema page (``diagnostics.logLevel``); this module adds its tools row
(``diagnosticsTools``): the log folder with **Open Log Folder** and **Create Diagnostics Bundle…**
(``diagnostics_bundle``: a ``.zip`` the user attaches to a report by hand; nothing is sent).
*Versions* is a Qt-only page: a read-only table of the editor, the engine, Qt, PySide6, Python, FFmpeg,
GStreamer and the restricted codecs, with **Copy** for a bug report. The engine's part comes from
``app.versions`` and ``media.backends``.

Object names: ``settings.diagnostics.logPath``, ``settings.diagnostics.openLogs``,
``settings.diagnostics.bundle``, ``settings.diagnostics.status``, ``settings.versions.table``,
``settings.versions.copy``, ``settings.versions.status``.
"""

from __future__ import annotations

import platform
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from PySide6.QtCore import QUrl, qVersion
from PySide6.QtGui import QDesktopServices, QGuiApplication
from PySide6.QtWidgets import (
    QAbstractItemView,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import __version__, crash, diagnostics_bundle
from ..i18n import N_, fmt, tr

VERSIONS_PAGE = "versions"
VERSIONS_TITLE = N_("Versions")

Label = Callable[..., QLabel]


def qt_versions() -> dict[str, str]:
    """Qt, PySide6 and Python as this editor runs on them."""
    try:
        import PySide6

        pyside = str(PySide6.__version__)
    except (ImportError, AttributeError):
        pyside = "?"
    return {"qt": qVersion(), "pyside6": pyside, "python": platform.python_version()}


def log_dir() -> Path | None:
    base = crash.default_data_dir()
    return base / "Logs" if base is not None else None


def bundle_name(now: float | None = None) -> str:
    return time.strftime("cfa4-diagnostics-%Y%m%d-%H%M%S.zip", time.gmtime(now if now is not None else time.time()))


def tools_row(parent: QWidget, label: Label, engine: Any) -> QWidget:
    """The Open Log Folder / Create Diagnostics Bundle row under the log level."""
    box = QWidget(parent)
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    folder = log_dir()
    path = label(box, fmt("Log folder: {path}", path=str(folder) if folder else tr("not available")), "settings.diagnostics.logPath")
    col.addWidget(path)
    row = QHBoxLayout()
    open_button = QPushButton(tr("Open Log Folder"), box)
    open_button.setObjectName("settings.diagnostics.openLogs")
    open_button.setAutoDefault(False)
    open_button.setEnabled(folder is not None)
    bundle_button = QPushButton(tr("Create Diagnostics Bundle…"), box)
    bundle_button.setObjectName("settings.diagnostics.bundle")
    bundle_button.setAutoDefault(False)
    status = label(box, "", "settings.diagnostics.status", dim=True)

    def open_folder() -> None:
        if folder is None:
            return
        try:
            folder.mkdir(parents=True, exist_ok=True)
        except OSError:
            pass
        QDesktopServices.openUrl(QUrl.fromLocalFile(str(folder)))

    def make_bundle() -> None:
        dest, _ = QFileDialog.getSaveFileName(box, tr("Create Diagnostics Bundle…"), str(Path.home() / bundle_name()), "ZIP (*.zip)")
        if dest:
            create_bundle(engine, Path(dest), lambda text: status.setText(text))

    open_button.clicked.connect(lambda _c=False: open_folder())
    bundle_button.clicked.connect(lambda _c=False: make_bundle())
    row.addWidget(open_button)
    row.addWidget(bundle_button)
    row.addStretch(1)
    col.addLayout(row)
    col.addWidget(status)
    return box


def create_bundle(engine: Any, dest: Path, report: Callable[[str], None], finished: Callable[[dict[str, Any] | None], None] | None = None) -> None:
    """Collects the reports, writes the bundle to ``dest`` and tells ``report`` what happened.
    ``finished`` gets the bundle's result (``path``, ``files``, ``leftOut``), or ``None`` when it could not be written."""
    report(tr("Collecting…"))

    def done(reports: dict[str, Any]) -> None:
        try:
            result = diagnostics_bundle.build(dest, crash.default_data_dir(), reports, str(Path.home()))
        except (OSError, ValueError) as exc:
            report(fmt("The bundle could not be written: {message}", message=str(exc)))
            if finished is not None:
                finished(None)
            return
        report(fmt("Bundle written: {path} ({files} files). CFA4 does not send it anywhere.", path=result["path"], files=len(result["files"])))
        if finished is not None:
            finished(result)

    diagnostics_bundle.collect(engine, done, __version__, qt_versions())


# ----- Versions -----
def version_rows(engine_versions: Any, backends: Any) -> list[tuple[str, str]]:
    """``[(name, value)]`` for the Versions table, from the ``app.versions`` and ``media.backends`` replies
    (either may be missing: its rows then say so)."""
    qt = qt_versions()
    engine = engine_versions.get("engine") if isinstance(engine_versions, dict) else None
    rows: list[tuple[str, str]] = [
        (tr("CFA4 editor"), __version__),
        (tr("CFA4 engine"), str(engine) if engine else tr("not known")),
        ("Qt", qt["qt"]),
        ("PySide6", qt["pyside6"]),
        ("Python", qt["python"]),
    ]
    listed = backends.get("backends") if isinstance(backends, dict) else None
    restricted: list[tuple[str, str]] = []
    for b in listed or []:
        if not isinstance(b, dict) or b.get("id") == "builtin":
            continue
        name = str(b.get("name") or b.get("id") or "?")
        if b.get("available"):
            version = str(b.get("version") or tr("not known"))
            licence = b.get("license")
            rows.append((name, f"{version} ({licence})" if licence else version))
        elif b.get("compiledIn"):
            rows.append((name, tr("not found on this computer")))
        else:
            rows.append((name, tr("not part of this build")))
        for r in b.get("restricted") or []:
            if isinstance(r, dict) and r.get("name"):
                restricted.append((str(r["name"]), tr("installed") if r.get("available") else tr("not installed")))
    rows.extend(restricted)
    return rows


def versions_text(rows: list[tuple[str, str]]) -> str:
    return "\n".join(f"{name}: {value}" for name, value in rows)


def versions_page(parent: QWidget, label: Label, engine: Any) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.versions")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.addWidget(label(box, tr("The versions of the programs and libraries this CFA4 runs on. Copy them into a bug report."), "settings.versions.intro", dim=True))
    table = QTableWidget(0, 2, box)
    table.setObjectName("settings.versions.table")
    table.setHorizontalHeaderLabels([tr("Component"), tr("Version")])
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setStretchLastSection(True)
    col.addWidget(table)
    status = label(box, "", "settings.versions.status", dim=True)
    copy = QPushButton(tr("Copy"), box)
    copy.setObjectName("settings.versions.copy")
    copy.setAutoDefault(False)
    state: dict[str, Any] = {"rows": version_rows(None, None)}

    def show() -> None:
        rows: list[tuple[str, str]] = state["rows"]
        table.setRowCount(len(rows))
        for i, (name, value) in enumerate(rows):
            table.setItem(i, 0, QTableWidgetItem(name))
            table.setItem(i, 1, QTableWidgetItem(value))
        table.resizeColumnToContents(0)
        table.setFixedHeight(table.horizontalHeader().height() + 4 + sum(table.rowHeight(r) for r in range(len(rows))))

    def copy_text() -> None:
        QGuiApplication.clipboard().setText(versions_text(state["rows"]))
        status.setText(tr("Copied."))

    copy.clicked.connect(lambda _c=False: copy_text())
    row = QHBoxLayout()
    row.addWidget(copy)
    row.addStretch(1)
    col.addLayout(row)
    col.addWidget(status)
    show()
    got: dict[str, Any] = {}

    def settle(key: str, value: Any) -> None:
        got[key] = value
        if len(got) == 2:
            state["rows"] = version_rows(got.get("versions"), got.get("backends"))
            try:
                show()
            except RuntimeError:
                pass  # the page was rebuilt meanwhile

    if engine is not None:
        engine.call("app.versions", {}, on_reply=lambda r, _b=None: settle("versions", r), on_error=lambda _m: settle("versions", None))
        engine.execute("media.backends", {}, on_reply=lambda r, _b=None: settle("backends", r), on_error=lambda _m: settle("backends", None))
    return box
