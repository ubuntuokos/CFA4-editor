"""The PDF view of a Markdown report (plan ch. 8): ``python -m cfa4_qt.assurance.pdf IN.md OUT.pdf``.

Qt draws it; no byte identity is promised. Raw HTML in the report stays text."""

from __future__ import annotations

import os
import sys
from pathlib import Path

from PySide6.QtCore import QMarginsF
from PySide6.QtGui import QFont, QGuiApplication, QPageLayout, QPageSize, QPdfWriter, QTextDocument

MAX_BYTES = 16 * 1024 * 1024


def write_pdf(markdown: str, target: Path) -> None:
    """Write ``target`` whole or not at all; ``OSError`` says why not."""
    if len(markdown.encode("utf-8")) > MAX_BYTES:
        raise OSError(f"the report is larger than {MAX_BYTES} bytes")
    partial = target.with_name(target.name + ".partial")
    partial.write_bytes(b"")  # a folder that cannot be written fails here, with its reason
    document = QTextDocument()
    document.setDefaultFont(QFont("Sans Serif", 8))
    features = QTextDocument.MarkdownFeature
    document.setMarkdown(markdown, features.MarkdownDialectGitHub | features.MarkdownNoHTML)
    writer = QPdfWriter(str(partial))
    page = QPageLayout(
        QPageSize(QPageSize.PageSizeId.A4), QPageLayout.Orientation.Landscape, QMarginsF(12, 12, 12, 12), QPageLayout.Unit.Millimeter
    )
    writer.setPageLayout(page)
    document.print_(writer)
    del writer  # closes the file
    if not partial.stat().st_size:
        partial.unlink()
        raise OSError(f"{target}: nothing was written")
    os.replace(partial, target)


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 2:
        print("usage: python -m cfa4_qt.assurance.pdf REPORT.md REPORT.pdf", file=sys.stderr)
        return 2
    app = QGuiApplication.instance() or QGuiApplication(sys.argv[:1])
    try:
        write_pdf(Path(args[0]).read_text(encoding="utf-8"), Path(args[1]))
    except (OSError, UnicodeDecodeError) as exc:
        print(exc, file=sys.stderr)
        return 1
    del app
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
