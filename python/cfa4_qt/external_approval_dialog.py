"""The approval window of one external request (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.3, step F3.5).

It shows everything the engine's ``external.approval.list`` reports about a waiting request: the
provider, the purpose, the exact address and host, what leaves the machine, the size limit, the
licence note, the terms source and date, and the target. Two buttons only: "I allow this one
request" and "Cancel"; **Cancel is the default** and there is no "always allow".

The decision is a ``human_only`` command (ADR 0017, R5.12): only the GUI's own user-gesture path may
run ``external.approval.decide``. That path (the ``human_execute`` callable of the window) is the
PLANNOTATOR project's work and is not on main yet; until the window has it, the approve button is
disabled and says so, and Cancel only closes the window (the request stays waiting, nothing is
sent). ADR 0017 §3: no widget here has an automation id, so ``ui.elements`` does not list them and
``ui.click`` cannot reach them.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import QDialog, QDialogButtonBox, QFormLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from .i18n import N_, fmt, tr

LEAVES = {
    "url": N_("The called address, with the video address inside it"),
    "ip": N_("This computer's IP address"),
    "user_agent": N_("The program name (User-Agent: CFA4)"),
}
PURPOSES = {"oembed": N_("Metadata (oEmbed)"), "probe": N_("Size check"), "download": N_("Download")}


def size_text(n: Any) -> str:
    """Bytes as a short text (``1 MiB``); anything that is not a count is empty."""
    if not isinstance(n, int) or isinstance(n, bool) or n < 0:
        return ""
    value = float(n)
    for unit in ("B", "KiB", "MiB", "GiB"):
        if value < 1024 or unit == "GiB":
            return f"{int(value)} {unit}" if unit == "B" or value == int(value) else f"{value:.1f} {unit}"
        value /= 1024
    return ""


def rows(info: dict[str, Any]) -> list[tuple[str, str]]:
    """The labelled lines the window shows, in order (a pure function of the engine's answer)."""
    target = info.get("target")
    where = tr("Only project metadata")
    if isinstance(target, dict) and target.get("kind") == "file":
        where = fmt("File: {path}", path=str(target.get("path") or ""))
    leaves = info.get("leaves_machine")
    out = [
        (tr("Provider"), f"{info.get('provider_name') or ''} ({info.get('provider') or ''})"),
        (tr("Purpose"), tr(PURPOSES.get(str(info.get("purpose")), str(info.get("purpose") or "")))),
        (tr("Address called"), str(info.get("url") or "")),
        (tr("Host"), str(info.get("host") or "")),
        (
            tr("Leaves this computer"),
            "\n".join(tr(LEAVES[x]) for x in leaves if x in LEAVES) if isinstance(leaves, list) else "",
        ),
        (tr("Size limit"), size_text(info.get("max_bytes"))),
    ]
    if info.get("content_length") is not None:
        out.append((tr("Size reported"), size_text(info.get("content_length"))))
    if info.get("licence_note"):
        out.append((tr("Licence"), str(info["licence_note"])))
    out.append((tr("Terms"), f"{info.get('tos_source') or ''} ({info.get('tos_date') or ''})"))
    out.append((tr("Target"), where))
    return out


class ExternalApprovalDialog(QDialog):
    HUMAN_ONLY_DIALOG = True

    def __init__(self, win: Any, info: dict[str, Any], parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setProperty("cfa4_human_only_dialog", True)
        self.win = win
        self.info = info
        self.request_id = str(info.get("request_id") or "")
        self.setWindowTitle(tr("Allow this external request?"))
        self.setModal(True)
        self.resize(560, 360)
        self.decision: str | None = None

        root = QVBoxLayout(self)
        form = QFormLayout()
        for label, value in rows(info):
            text = QLabel(value)
            text.setWordWrap(True)
            form.addRow(label + ":", text)
        root.addLayout(form)

        self.scope_note = QLabel(
            tr("Protection scope: blocks agent and control-channel calls, not another process running as the same OS user.")
        )
        self.scope_note.setWordWrap(True)
        root.addWidget(self.scope_note)

        self.note = QLabel("")
        self.note.setWordWrap(True)
        root.addWidget(self.note)

        box = QDialogButtonBox()
        self.approve = QPushButton(tr("I allow this one request"))
        self.cancel = QPushButton(tr("Cancel"))
        box.addButton(self.approve, QDialogButtonBox.ButtonRole.AcceptRole)
        box.addButton(self.cancel, QDialogButtonBox.ButtonRole.RejectRole)
        root.addWidget(box)
        # the default and the focus are Cancel; Return or Space cannot approve by accident
        self.approve.setAutoDefault(False)
        self.approve.setDefault(False)
        self.cancel.setAutoDefault(True)
        self.cancel.setDefault(True)
        self.cancel.setFocus()
        self.approve.clicked.connect(lambda _c=False: self._decide("approve"))
        self.cancel.clicked.connect(lambda _c=False: self._decide("cancel"))

        self.human = getattr(win, "human_execute", None)
        if not callable(self.human):
            self.human = None
            self.approve.setEnabled(False)
            self.note.setText(tr("Approval is not connected yet; nothing is sent."))

    def _decide(self, decision: str) -> None:
        if self.human is None:
            # no human path: Cancel closes the window; the request stays waiting, nothing is sent
            if decision == "cancel":
                self.reject()
            return
        self.approve.setEnabled(False)
        self.cancel.setEnabled(False)

        def done(_result: Any, _blob: bytes | None = None) -> None:
            self.decision = decision
            self.accept() if decision == "approve" else self.reject()

        def failed(message: str) -> None:
            self.cancel.setEnabled(True)
            self.note.setText(message)

        self.human("external.approval.decide", {"requestId": self.request_id, "decision": decision}, done, failed)


def open_pending_approval(win: Any) -> ExternalApprovalDialog | None:
    """Reads ``external.approval.list`` and shows the first waiting request (one window at a time)."""
    shown: list[ExternalApprovalDialog] = []

    def done(result: Any, _blob: bytes | None) -> None:
        pending = result.get("pending") if isinstance(result, dict) else None
        first = next((p for p in pending if isinstance(p, dict)), None) if isinstance(pending, list) else None
        if first is not None:
            dlg = ExternalApprovalDialog(win, first, win)
            win.external_approval = dlg
            shown.append(dlg)
            dlg.open()

    win.engine.execute("external.approval.list", {}, on_reply=done, on_error=lambda _m: None)
    return shown[0] if shown else None
