#!/usr/bin/env python3
"""G1 Candidate B host: map a wgpu frame through FrameMaps and show it in a QLabel."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[4]
BIN = Path(os.environ.get("CFA4_G1_BIN", ROOT / "scripts/dev/g1-viewport/target/debug/cfa4-g1-viewport"))


def main() -> int:
    out: dict[str, Any] = {
        "candidate": "B-host",
        "qt_qpa": os.environ.get("QT_QPA_PLATFORM", ""),
        "framemaps": False,
        "qlabel": False,
        "error": "",
    }
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(
            [str(BIN), "serve-shm", "--width", "320", "--height", "180"],
            check=False,
            capture_output=True,
            text=True,
            timeout=30,
        )
    except Exception as exc:
        out["error"] = f"spawn: {exc}"
        print(json.dumps(out))
        return 2
    if proc.returncode != 0:
        out["error"] = proc.stderr.strip() or proc.stdout.strip() or f"exit {proc.returncode}"
        print(json.dumps(out))
        return 1
    try:
        payload = json.loads(proc.stdout.strip().splitlines()[-1])
    except Exception as exc:
        out["error"] = f"json: {exc}"
        print(json.dumps(out))
        return 1
    shm = payload.get("shm")
    width = int(payload.get("width") or 0)
    height = int(payload.get("height") or 0)
    try:
        from PySide6.QtGui import QImage, QPixmap
        from PySide6.QtWidgets import QApplication, QLabel

        from cfa4_qt.engine import FrameMaps
    except Exception as exc:
        out["error"] = f"import: {exc}"
        print(json.dumps(out))
        return 2

    maps = FrameMaps()
    view = maps.view(shm)
    if view is None:
        out["error"] = "FrameMaps.view returned None"
        print(json.dumps(out))
        return 1
    out["framemaps"] = True
    expected = width * height * 4
    if len(view) < expected or width <= 0 or height <= 0:
        out["error"] = f"shm too small: {len(view)} < {expected}"
        print(json.dumps(out))
        return 1
    app = QApplication.instance() or QApplication(sys.argv)
    image = QImage(bytes(view[:expected]), width, height, width * 4, QImage.Format.Format_RGBA8888)
    label = QLabel()
    label.setPixmap(QPixmap.fromImage(image.copy()))
    label.resize(width, height)
    label.show()
    app.processEvents()
    pix = label.pixmap()
    out["qlabel"] = pix is not None and not pix.isNull()
    out["host_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    print(json.dumps(out))
    return 0 if out["qlabel"] else 1


if __name__ == "__main__":
    sys.exit(main())
