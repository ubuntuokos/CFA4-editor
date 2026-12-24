#!/usr/bin/env python3
"""Static G1 packaging / licence impact. Does not modify packaging files."""

from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]


def main() -> int:
    nfpm = (ROOT / "packaging/linux/nfpm.yaml").read_text(encoding="utf-8")
    test = (ROOT / "python/tests/test_qt_not_bundled.py").read_text(encoding="utf-8")
    report = {
        "nfpm_has_webengine_dep": "qtwebengine" in nfpm.lower(),
        "nfpm_pyside_modules": re.findall(r"python3-pyside6\.[a-z0-9]+", nfpm),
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
