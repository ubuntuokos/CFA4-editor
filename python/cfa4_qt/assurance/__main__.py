"""``python -m cfa4_qt.assurance [--engine PATH] [--screenshot PNG]``."""

from __future__ import annotations

import argparse
import sys


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cfa4_qt.assurance", description="CFA4 audit window")
    parser.add_argument("--engine", help="path of cfa4-cli (built with the `assurance` feature)")
    parser.add_argument("--screenshot", help="save a PNG of the window when it has loaded, then quit")
    args = parser.parse_args(argv)

    from PySide6.QtCore import QTimer
    from PySide6.QtWidgets import QApplication

    from .. import i18n
    from ..engine import EngineClient, EngineError, locate_engine
    from .window import AssuranceWindow

    app = QApplication.instance() or QApplication(sys.argv[:1])
    i18n.TR.set_language(i18n.system_language())
    rejected: list[str] = []
    path = locate_engine(args.engine, rejected)
    if path is None:
        print("cfa4-cli not found: " + "; ".join(rejected), file=sys.stderr)
        return 1
    engine = EngineClient(path)
    window = AssuranceWindow(engine)
    engine.stopped.connect(window.message.setText)
    try:
        engine.start()
    except EngineError as exc:
        print(exc, file=sys.stderr)
        return 1
    window.show()
    window.refresh()
    if args.screenshot:
        target = str(args.screenshot)

        def grab() -> None:
            window.grab().save(target)
            app.quit()

        window.runs.loaded.connect(lambda: QTimer.singleShot(1500, grab))
        QTimer.singleShot(30_000, grab)
    try:
        return app.exec()
    finally:
        window.runs.stop()
        engine.stop()


if __name__ == "__main__":
    raise SystemExit(main())
