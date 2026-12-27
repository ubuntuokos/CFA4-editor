#!/usr/bin/env python3
"""G1 Candidate A probe: PySide6 Qt WebEngine + offline Three.js. Isolated; not imported by cfa4_qt."""

from __future__ import annotations

import json
import os
import sys
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
HTML = ROOT / "html"


class QuietHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args: Any, **kwargs: Any) -> None:
        super().__init__(*args, directory=str(HTML), **kwargs)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A003
        return


def start_server() -> tuple[ThreadingHTTPServer, str]:
    httpd = ThreadingHTTPServer(("127.0.0.1", 0), QuietHandler)
    thread = Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    host, port = httpd.server_address[:2]
    return httpd, f"http://{host}:{port}/viewport.html"


def chromium_flags() -> str:
    return os.environ.get("QTWEBENGINE_CHROMIUM_FLAGS", "")


def parse_js(result: Any) -> Any:
    if isinstance(result, str):
        try:
            return json.loads(result)
        except json.JSONDecodeError:
            return result
    return result


def main() -> int:
    t0 = time.perf_counter()
    out: dict[str, Any] = {
        "candidate": "A",
        "qt_qpa": os.environ.get("QT_QPA_PLATFORM", ""),
        "wayland_display": os.environ.get("WAYLAND_DISPLAY", ""),
        "display": os.environ.get("DISPLAY", ""),
        "chromium_flags": chromium_flags(),
        "webengine_import": False,
        "page_loaded": False,
        "three": False,
        "webgl2": False,
        "webgpu": False,
        "offline_http_only": True,
        "snapshot_ok": False,
        "delta_ok": False,
        "stale_rejected": False,
        "startup_ms": None,
        "error": "",
    }
    try:
        from PySide6.QtCore import QTimer, QUrl
        from PySide6.QtWidgets import QApplication
        from PySide6.QtWebEngineCore import QWebEnginePage
        from PySide6.QtWebEngineWidgets import QWebEngineView
    except Exception as exc:  # import failure is a G1 result, not a crash of CFA4
        out["error"] = f"import: {type(exc).__name__}: {exc}"
        print(json.dumps(out))
        return 2

    out["webengine_import"] = True
    try:
        from PySide6.QtWebEngineCore import qWebEngineChromiumVersion

        out["chromium"] = qWebEngineChromiumVersion()
    except Exception:
        out["chromium"] = "unknown"

    httpd, url = start_server()
    app = QApplication.instance() or QApplication(sys.argv)
    view = QWebEngineView()
    view.resize(640, 360)
    page = view.page()
    assert isinstance(page, QWebEnginePage)
    done = {"n": 0}

    def finish(code: int) -> None:
        if done["n"]:
            return
        done["n"] = 1
        out["startup_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
        print(json.dumps(out))
        httpd.shutdown()
        app.exit(code)

    def on_js(result: Any) -> None:
        if not isinstance(result, dict):
            out["error"] = f"js result type {type(result).__name__}"
            finish(1)
            return
        out["three"] = bool(result.get("three"))
        out["three_revision"] = result.get("revision")
        out["webgl2"] = bool(result.get("webgl2"))
        out["webgpu"] = bool(result.get("webgpu"))
        out["webgpu_adapter"] = bool(result.get("webgpuAdapter"))
        out["webgpu_error"] = result.get("webgpuError")
        out["gl_renderer"] = result.get("renderer")
        out["gl_vendor"] = result.get("vendor")
        out["frames"] = result.get("frames")
        out["js_error"] = result.get("lastError")
        page.runJavaScript(
            "JSON.stringify(window.cfa4Apply ? window.cfa4Apply({v:1,id:1,kind:'snapshot',yaw:0.7}) : {ok:false})",
            lambda snap: after_snapshot(parse_js(snap)),
        )

    def after_snapshot(snap: Any) -> None:
        out["snapshot_ok"] = isinstance(snap, dict) and bool(snap.get("ok"))
        page.runJavaScript(
            "JSON.stringify(window.cfa4Apply ? window.cfa4Apply({v:1,id:2,kind:'delta',base:0,yaw:1.1}) : {ok:true})",
            lambda stale: after_stale(parse_js(stale)),
        )

    def after_stale(stale: Any) -> None:
        out["stale_rejected"] = isinstance(stale, dict) and stale.get("ok") is False
        page.runJavaScript(
            "JSON.stringify(window.cfa4Apply ? window.cfa4Apply({v:1,id:3,kind:'delta',base:1,yaw:1.1}) : {ok:false})",
            lambda delta: after_delta(parse_js(delta)),
        )

    def after_delta(delta: Any) -> None:
        out["delta_ok"] = isinstance(delta, dict) and bool(delta.get("ok"))
        page.runJavaScript("JSON.stringify(window.cfa4G1 || {})", on_final_raw)

    def on_final_raw(result: Any) -> None:
        on_final(parse_js(result))

    def on_final(result: Any) -> None:
        if isinstance(result, dict):
            out["frames"] = result.get("frames")
            out["js_error"] = result.get("lastError")
        ok = out["page_loaded"] and out["three"] and out["webgl2"] and out["snapshot_ok"] and out["delta_ok"]
        finish(0 if ok else 1)

    def on_load(ok: bool) -> None:
        out["page_loaded"] = bool(ok)
        if not ok:
            out["error"] = "page load failed"
            finish(1)
            return
        QTimer.singleShot(1200, lambda: page.runJavaScript("JSON.stringify(window.cfa4G1 || {})", on_js_raw))

    def on_js_raw(result: Any) -> None:
        on_js(parse_js(result))

    view.loadFinished.connect(on_load)
    view.load(QUrl(url))
    view.show()
    QTimer.singleShot(20000, lambda: (out.update(error="timeout") or finish(1)))
    return int(app.exec())


if __name__ == "__main__":
    sys.exit(main())
