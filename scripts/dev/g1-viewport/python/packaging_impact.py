#!/usr/bin/env python3
"""Static G1 packaging / licence impact. Does not modify packaging files."""

from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]


def main() -> int:
    stage = (ROOT / "packaging/linux/stage-pyside6.py").read_text(encoding="utf-8")
    nfpm = (ROOT / "packaging/linux/nfpm.yaml").read_text(encoding="utf-8")
    flatpak = (ROOT / "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.yml").read_text(encoding="utf-8")
    test = (ROOT / "python/tests/test_qt_not_bundled.py").read_text(encoding="utf-8")
    modules = re.search(r"MODULES = \((.*?)\)", stage, re.S)
    report = {
        "stage_modules": modules.group(1).replace("\n", " ").strip() if modules else "",
        "stage_excludes_webengine_comment": "no QML, WebEngine" in stage,
        "stage_wanted_rejects_webengine_core": 'QtWebEngineCore' not in stage.split("MODULES")[1][:400],
        "nfpm_has_webengine_dep": "qtwebengine" in nfpm.lower(),
        "nfpm_pyside_modules": re.findall(r"python3-pyside6\.[a-z0-9]+", nfpm),
        "flatpak_uses_stage_pyside6": "stage-pyside6.py" in flatpak,
        "flatpak_mentions_webengine": "webengine" in flatpak.lower(),
        "test_forbids_qtwebenginecore": "QtWebEngineCore.abi3.so" in test,
        "test_forbids_qtwebengineprocess": "QtWebEngineProcess" in test,
        "deb_would_need_new_depends": [
            "python3-pyside6.qtwebenginecore",
            "python3-pyside6.qtwebenginewidgets",
        ],
        "candidate_a_requires_packaging_change": True,
        "candidate_b_requires_packaging_change": False,
        "three_js_license": "MIT",
        "qt_webengine_license": "LGPL-3.0 + Chromium third-party notices",
        "wgpu_license": "MIT OR Apache-2.0",
    }
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
