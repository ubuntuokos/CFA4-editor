"""Import of layered stills (PSD, OpenRaster; CFA4-IMAGE-INTELLIGENCE-001 K1.1).

A ``file.import`` without ``layered`` that names a file with more than one layer asks first:
merged (the default) or as layers. The engine counts the layers (``file.layeredInfo``).
Automation ids: ``layeredImport.merged``, ``layeredImport.layers``, ``layeredImport.cancel``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QMessageBox, QWidget

from .i18n import fmt, tr

SUFFIXES = (".psd", ".ora")


def layered_paths(params: dict[str, Any]) -> list[str]:
    """The PSD / OpenRaster paths of an import whose way is still open."""
    if "layered" in params:
        return []
    paths = params.get("paths") or [params.get("path")]
    return [p for p in paths if isinstance(p, str) and p.lower().endswith(SUFFIXES)]


def several_layers(info: Any) -> list[str]:
    """The paths of a ``file.layeredInfo`` answer that have more than one layer."""
    files = info.get("files") if isinstance(info, dict) else None
    out = []
    for f in files if isinstance(files, list) else []:
        layers = f.get("layers") if isinstance(f, dict) else None
        if isinstance(layers, int) and layers > 1:
            out.append(str(f.get("path", "")))
    return out


def question(parent: QWidget | None, paths: list[str], chosen: Callable[[str], None]) -> QMessageBox:
    """Ask how to import ``paths``; ``chosen`` gets ``merged`` or ``layers``, nothing on Cancel."""
    names = ", ".join(p.replace("\\", "/").rsplit("/", 1)[-1] for p in paths)
    box = QMessageBox(parent if isinstance(parent, QWidget) else None)
    box.setIcon(QMessageBox.Icon.Question)
    box.setObjectName("layeredImport")
    box.setWindowTitle(tr("Import layered image"))
    box.setText(fmt("{name} has several layers. How should it be imported?", name=names))
    box.setTextFormat(Qt.TextFormat.PlainText)
    merged = box.addButton(tr("Merged"), QMessageBox.ButtonRole.AcceptRole)
    merged.setObjectName("layeredImport.merged")
    layers = box.addButton(tr("As layers"), QMessageBox.ButtonRole.ActionRole)
    layers.setObjectName("layeredImport.layers")
    cancel = box.addButton(QMessageBox.StandardButton.Cancel)
    cancel.setText(tr("Cancel"))
    cancel.setObjectName("layeredImport.cancel")
    box.setDefaultButton(merged)
    box.setEscapeButton(cancel)

    def done(_result: int) -> None:
        clicked = box.clickedButton()
        if clicked is merged:
            chosen("merged")
        elif clicked is layers:
            chosen("layers")

    box.finished.connect(done)
    box.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
    box.open()
    return box


def ask(win: Any, params: dict[str, Any], send: Callable[[dict[str, Any]], None]) -> bool:
    """Take over a ``file.import`` of layered files: True when ``send`` will be called later with
    ``layered`` set (or not at all, on Cancel)."""
    paths = layered_paths(params)
    if not paths:
        return False

    def choose(value: str) -> None:
        send({**params, "layered": value})

    def answered(result: Any, _binary: bytes | None) -> None:
        several = several_layers(result)
        if several:
            win.layered_question = question(win, several, choose)
        else:
            choose("merged")

    # without an answer the plain import still runs and reports what is wrong
    win.engine.execute("file.layeredInfo", {"paths": paths}, on_reply=answered, on_error=lambda _m: choose("merged"))
    return True
