"""Registry of the VFX error codes (CFA4-VFX-001 E2, VFX-I18N-1, decision I-3).

The engine's messages stay English and carry a stable ``VFX-E<number>`` code; the interface shows
the translated header of that code and, below it, the English detail line unchanged. Every code the
sources carry has one header here, and every header here has a code
(``python/tests/test_vfx_i18n.py``). A header is written as ``N_("…")``, so the ordinary catalog
gates want it translated.
"""

from __future__ import annotations

import re

from .i18n import N_, tr

#: code -> English header. A work package that introduces a code adds its line in the same PR.
_JOB = N_("The 3D render job is invalid")
_FAILED = N_("The 3D render backend failed")
_UNAVAILABLE = N_("The 3D render backend is not available")
HEADERS: dict[str, str] = {
    # cfa4-scene-job (VFX-8.1)
    **{f"VFX-E{n}": _JOB for n in range(801, 810)},
    "VFX-E810": _FAILED,
    "VFX-E811": _FAILED,
    "VFX-E812": _UNAVAILABLE,
    "VFX-E813": _FAILED,
}

_CODE = re.compile(r"\bVFX-E\d+\b")


def header(message: str) -> str | None:
    """The translated header for the engine message ``message``; None when it carries no known code."""
    found = _CODE.search(message)
    text = HEADERS.get(found.group()) if found else None
    return tr(text) if text else None
