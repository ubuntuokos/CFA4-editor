"""Quick Clip: the quick mode of the Qt GUI (CFA4-CFA3-CREATIVE-001 0.4 §2, F1).

``cfa4-qt --quick-clip [FILE…]`` (and the ``io.github.ubuntuokos.cfa4.quickclip.desktop`` menu
entry) starts in it; in the full editor, Window ▸ Workspaces ▸ Quick Clip and File ▸ Open in
Quick Mode enter it. It is the same ``cfa4-qt`` and the same engine: the quick clip is an ordinary
sequence of the project (``quickClip.*`` engine commands).
"""

from __future__ import annotations

from .model import QuickState, launch_request, parse_state

__all__ = ["QuickState", "launch_request", "parse_state"]
