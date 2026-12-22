"""The Qt6 GUI's design system (CFA4-DESIGN-SYSTEM-001, ``docs/plans/CFA4-DESIGN-SYSTEM-001.md``).

Two levels so far: :mod:`.primitives` (raw scales) and :mod:`.tokens` (what a colour is for, per theme). Qt-facing
code (palette, style sheet, ``current()``) stays in :mod:`cfa4_qt.theme`, which re-exports the tokens.
"""
