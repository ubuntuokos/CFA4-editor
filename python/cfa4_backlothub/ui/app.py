"""``cfa4-backlothub-qt``: start the BacklotHub window. ``--smoke --screenshot out.png`` starts, saves a picture and quits."""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="cfa4-backlothub-qt", description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--conninfo", default=os.environ.get("CFA4_DB_CONNINFO", ""), help="libpq connection string")
    ap.add_argument("--production", default=None)
    ap.add_argument("--task", default=None)
    ap.add_argument("--lang", default=None)
    ap.add_argument("--smoke", action="store_true")
    ap.add_argument("--screenshot", default=None)
    args = ap.parse_args(argv)

    from PySide6.QtCore import QTimer
    from PySide6.QtWidgets import QApplication

    from cfa4_qt import i18n, theme

    from ..db.engine import make_engine
    from .backend import Backend
    from .window import BacklotWindow

    existing = QApplication.instance()
    app = existing if isinstance(existing, QApplication) else QApplication(sys.argv[:1])
    i18n.TR.set_language(args.lang or i18n.system_language())
    theme.apply(theme.tokens_from_prefs(None), app)
    window = BacklotWindow(Backend(make_engine(args.conninfo)), args.production, args.task)
    window.show()
    if args.smoke:
        def finish() -> None:
            if args.screenshot:
                window.grab().save(args.screenshot)
            app.quit()

        QTimer.singleShot(200, finish)
    return int(app.exec())


if __name__ == "__main__":
    raise SystemExit(main())
