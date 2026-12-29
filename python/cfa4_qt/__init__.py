"""CFA4 Qt 6 GUI (PySide6) on top of the headless Rust engine (``cfa4-cli serve``).

Architecture and protocol: ``docs/qt-gui.md`` and ``docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md``.
Point-by-point parity with the egui editor is tracked in ``docs/qt-parity.md``.
"""

from pkgutil import extend_path

# The creative studios ship ``cfa4_qt/studios/`` as their own distribution (ADR 0025); this lets an
# editable install of the editor see it.
__path__ = extend_path(__path__, __name__)

__version__ = "0.1.0"
