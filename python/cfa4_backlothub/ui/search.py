"""The search page (G2-07 section 8): one box for free text, a type chooser, a few ready-made filters, the hits with a highlighted snippet.

The page only calls ``backlot.search.*`` commands. A hit opens in the window (a task in the task list, an element as a task filter,
a production on its dashboard); a comment opens the thing it belongs to.
"""

from __future__ import annotations

import html
from typing import Any

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QCheckBox, QComboBox, QHBoxLayout, QInputDialog, QLabel, QLineEdit, QListWidget, QListWidgetItem, QPushButton, QSplitter, QTreeWidget,
    QTreeWidgetItem, QVBoxLayout, QWidget,
)

from cfa4_qt.i18n import N_, tr

from .backend import Backend, BackendError

DEBOUNCE_MS = 250
PAGE = 25
_TYPE_NAMES = {
    "production": N_("Production"), "organization": N_("Organization"), "entity": N_("Element"), "task": N_("Task"), "comment": N_("Comment"),
    "person": N_("Person"),
}
_RELATION_NAMES = {
    "parent": N_("Parent"), "children": N_("Children"), "links": N_("Linked"), "tasks": N_("Tasks"), "comments": N_("Comments"), "entity": N_("Element"),
    "subtasks": N_("Subtasks"), "depends_on": N_("Waits for"), "blocks": N_("Blocks"), "top_level": N_("Top level"), "subject": N_("Belongs to"),
}  # the relation names of backlot.search.related, shown in the related list
_FILTERS = (("open", N_("Open")), ("overdue", N_("Overdue")), ("mine", N_("Mine")))  # ready-made task filters (field names of the task type)


def type_name(code: str) -> str:
    known = _TYPE_NAMES.get(code)
    return tr(known) if known else code


def snippet_html(snippet: str) -> str:
    """The server marks matches with ``[[`` and ``]]``; everything else is escaped, so stored text never becomes markup."""
    return html.escape(snippet).replace("[[", "<b>").replace("]]", "</b>")


class SearchPage(QWidget):
    open_hit = Signal(str, str, object)  # type, id, production id (or None)
    failed = Signal(str)

    def __init__(self, backend: Backend) -> None:
        super().__init__()
        self.setObjectName("backlot.search")
        self.backend = backend
        self.production_id: str | None = None
        self._next: str | None = None
        self._types: list[str] = []

        self.text = QLineEdit()
        self.text.setObjectName("backlot.search.text")
        self.text.setPlaceholderText(tr(N_("Search tasks, elements, comments…")))
        self.text.setClearButtonEnabled(True)
        self.scope = QComboBox()
        self.scope.setObjectName("backlot.search.type")
        self.here = QCheckBox(tr(N_("This production only")))
        self.here.setObjectName("backlot.search.production")
        self.here.setChecked(True)
        self.filters: dict[str, QCheckBox] = {}
        for key, name in _FILTERS:
            box = QCheckBox(tr(name))
            box.setObjectName(f"backlot.search.filter.{key}")
            self.filters[key] = box
        self.facets = QLabel()
        self.facets.setObjectName("backlot.search.facets")
        self.saved = QComboBox()
        self.saved.setObjectName("backlot.search.saved")
        self.save_btn = QPushButton(tr(N_("Save search")))
        self.save_btn.setObjectName("backlot.search.save")
        self.delete_btn = QPushButton(tr(N_("Delete saved")))
        self.delete_btn.setObjectName("backlot.search.delete")
        self.results = QTreeWidget()
        self.results.setObjectName("backlot.search.results")
        self.results.setHeaderLabels([tr(N_("Type")), tr(N_("Title")), tr(N_("Code")), tr(N_("Status"))])
        self.results.setRootIsDecorated(False)
        self.more = QPushButton(tr(N_("More results")))
        self.more.setObjectName("backlot.search.more")
        self.more.hide()
        self.snippet = QLabel()
        self.snippet.setObjectName("backlot.search.snippet")
        self.snippet.setWordWrap(True)
        self.snippet.setTextFormat(Qt.TextFormat.RichText)
        self.related = QListWidget()
        self.related.setObjectName("backlot.search.related")
        self.note = QLabel()
        self.note.setObjectName("backlot.search.note")

        top = QHBoxLayout()
        top.addWidget(self.text, 1)
        top.addWidget(self.scope)
        top.addWidget(self.here)
        flt = QHBoxLayout()
        for box in self.filters.values():
            flt.addWidget(box)
        flt.addStretch(1)
        flt.addWidget(self.saved)
        flt.addWidget(self.save_btn)
        flt.addWidget(self.delete_btn)
        side = QWidget()
        side_l = QVBoxLayout(side)
        side_l.addWidget(self.snippet)
        side_l.addWidget(QLabel(tr(N_("Related"))))
        side_l.addWidget(self.related, 1)
        split = QSplitter(Qt.Orientation.Horizontal)
        left = QWidget()
        left_l = QVBoxLayout(left)
        left_l.setContentsMargins(0, 0, 0, 0)
        left_l.addWidget(self.results, 1)
        left_l.addWidget(self.more)
        split.addWidget(left)
        split.addWidget(side)
        split.setSizes([640, 340])
        lay = QVBoxLayout(self)
        lay.addLayout(top)
        lay.addLayout(flt)
        lay.addWidget(self.facets)
        lay.addWidget(split, 1)
        lay.addWidget(self.note)

        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.setInterval(DEBOUNCE_MS)
        self._timer.timeout.connect(self.search)
        self.text.textChanged.connect(lambda _t: self._timer.start())
        self.text.returnPressed.connect(self.search)
        self.scope.currentIndexChanged.connect(lambda _i: self._scope_changed())
        self.here.toggled.connect(lambda _c: self._scope_changed(reload_saved=True))
        for box in self.filters.values():
            box.toggled.connect(lambda _c: self.search())
        self.more.clicked.connect(self._load_more)
        self.results.currentItemChanged.connect(self._selected)
        self.results.itemActivated.connect(lambda item, _c: self._activate(item))
        self.related.itemActivated.connect(self._related_activated)
        self.saved.activated.connect(lambda _i: self._run_saved())
        self.save_btn.clicked.connect(self._save_clicked)
        self.delete_btn.clicked.connect(self.delete_saved)
        self._load_types()
        self._scope_changed()

    # --- set-up
    def _load_types(self) -> None:
        try:
            listed = self.backend.call("backlot.search.types")["types"]
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        self._types = [t["type"] for t in listed]
        self.scope.blockSignals(True)
        self.scope.clear()
        self.scope.addItem(tr(N_("All types")), None)
        for code in self._types:
            self.scope.addItem(type_name(code), code)
        self.scope.blockSignals(False)

    def set_production(self, production_id: str | None) -> None:
        self.production_id = production_id
        self._scope_changed(reload_saved=True)

    def focus_text(self) -> None:
        self.text.setFocus()
        self.text.selectAll()

    def _scope_changed(self, reload_saved: bool = False) -> None:
        is_task = self.scope.currentData() == "task"
        for box in self.filters.values():
            box.setEnabled(is_task)
            if not is_task:
                box.blockSignals(True)
                box.setChecked(False)
                box.blockSignals(False)
        self.here.setEnabled(self.production_id is not None)
        if reload_saved or self.saved.count() == 0:
            self._load_saved()
        self.search()

    # --- the query
    def _scope_production(self) -> str | None:
        return self.production_id if self.here.isChecked() else None

    def query_params(self) -> dict[str, Any]:
        params: dict[str, Any] = {"limit": PAGE, "facets": True}
        if self.text.text().strip():
            params["text"] = self.text.text().strip()
        if self.scope.currentData():
            params["types"] = [self.scope.currentData()]
        production = self._scope_production()
        if production:
            params["production_id"] = production
        conditions = [{"field": key, "op": "eq", "value": True} for key, box in self.filters.items() if box.isChecked()]
        if conditions and self.scope.currentData() == "task":
            params["where"] = {"all": conditions}
        return params

    def search(self) -> None:
        self._timer.stop()
        self._show(self._call("backlot.search.query", self.query_params()), append=False)

    def _load_more(self) -> None:
        if self._next:
            self._show(self._call("backlot.search.query", {**self.query_params(), "after": self._next, "facets": False}), append=True)

    def _call(self, command: str, params: dict[str, Any]) -> dict[str, Any] | None:
        try:
            result: dict[str, Any] = self.backend.call(command, params)
            self.note.clear()
            return result
        except BackendError as exc:
            self.note.setText(exc.message())
            self.failed.emit(exc.message())
            return None

    def _show(self, out: dict[str, Any] | None, *, append: bool) -> None:
        if out is None:
            return
        if not append:
            self.results.clear()
            self.snippet.clear()
            self.related.clear()
        for hit in out["hits"]:
            item = QTreeWidgetItem([type_name(hit["type"]), hit["title"] or "", hit["code"] or "", hit["status"] or ""])
            item.setData(0, Qt.ItemDataRole.UserRole, hit)
            self.results.addTopLevelItem(item)
        self._next = out.get("next")
        self.more.setVisible(bool(self._next))
        if out.get("facets") is not None:
            self.facets.setText("   ".join(f"{type_name(k)}: {v['count']}{'+' if v['capped'] else ''}" for k, v in out["facets"].items() if v["count"]))
        if not self.results.topLevelItemCount():
            self.note.setText(tr(N_("Nothing found.")))
        elif not append and self.results.currentItem() is None:
            first = self.results.topLevelItem(0)
            if first is not None:
                self.results.setCurrentItem(first)

    # --- a hit
    def _hit(self, item: QTreeWidgetItem | None) -> dict[str, Any] | None:
        data = item.data(0, Qt.ItemDataRole.UserRole) if item else None
        return data if isinstance(data, dict) else None

    def _selected(self, item: QTreeWidgetItem | None, _prev: object = None) -> None:
        hit = self._hit(item)
        self.related.clear()
        self.snippet.setText(snippet_html(hit["snippet"]) if hit and hit.get("snippet") else "")
        if hit is None:
            return
        out = self._call("backlot.search.related", {"type": hit["type"], "id": hit["id"]})
        if out is None:
            return
        for name, items in out["relations"].items():
            for rel in items:
                label = f"{tr(_RELATION_NAMES[name]) if name in _RELATION_NAMES else name}: {rel['code'] + ' ' if rel.get('code') else ''}{rel.get('title') or ''}".strip()
                entry = QListWidgetItem(label)
                entry.setData(Qt.ItemDataRole.UserRole, {"type": rel["type"], "id": rel["id"], "production_id": hit.get("production_id")})
                self.related.addItem(entry)

    def _activate(self, item: QTreeWidgetItem | None) -> None:
        hit = self._hit(item)
        if hit is None:
            return
        if hit["type"] == "comment":  # a comment opens what it belongs to
            out = self._call("backlot.search.related", {"type": "comment", "id": hit["id"]})
            subject = ((out or {}).get("relations") or {}).get("subject") or []
            if subject:
                self.open_hit.emit(str(subject[0]["type"]), str(subject[0]["id"]), hit.get("production_id"))
            return
        self.open_hit.emit(hit["type"], hit["id"], hit.get("production_id"))

    def _related_activated(self, item: QListWidgetItem) -> None:
        data = item.data(Qt.ItemDataRole.UserRole)
        if isinstance(data, dict) and data.get("type") != "comment":
            self.open_hit.emit(str(data["type"]), str(data["id"]), data.get("production_id"))

    # --- saved searches
    def _load_saved(self) -> None:
        self.saved.blockSignals(True)
        self.saved.clear()
        self.saved.addItem(tr(N_("Saved searches")), None)
        production = self._scope_production()
        try:
            for s in self.backend.call("backlot.search.saved.list", {"production_id": production} if production else {})["searches"]:
                self.saved.addItem(s["name"] + ("" if s["mine"] else " · " + tr(N_("shared"))), s)
        except BackendError as exc:
            self.failed.emit(exc.message())
        self.saved.blockSignals(False)
        self.delete_btn.setEnabled(self.saved.count() > 1)

    def _save_clicked(self) -> None:
        name, accepted = QInputDialog.getText(self, tr(N_("Save search")), tr(N_("Name of the search")))
        if accepted and name.strip():
            self.save_current(name.strip())

    def save_current(self, name: str, shared: bool = False) -> dict[str, Any] | None:
        params = self.query_params()
        query = {k: params[k] for k in ("text", "types", "where") if k in params}
        body: dict[str, Any] = {"name": name, "query": query, "shared": shared}
        if params.get("production_id"):
            body["production_id"] = params["production_id"]
        saved = self._call("backlot.search.saved.save", body)
        self._load_saved()
        return saved

    def _run_saved(self) -> None:
        saved = self.saved.currentData()
        if not isinstance(saved, dict):
            return
        query = saved["query"]
        self.text.blockSignals(True)
        self.text.setText(query.get("text", ""))
        self.text.blockSignals(False)
        wanted = (query.get("types") or [None])[0]
        self.scope.blockSignals(True)
        self.scope.setCurrentIndex(max(0, self.scope.findData(wanted)))
        self.scope.blockSignals(False)
        fields = {c.get("field") for c in (query.get("where") or {}).get("all", []) if isinstance(c, dict)}
        for key, box in self.filters.items():
            box.blockSignals(True)
            box.setEnabled(wanted == "task")
            box.setChecked(key in fields)
            box.blockSignals(False)
        self._show(self._call("backlot.search.saved.run", {"id": saved["id"], "limit": PAGE, "facets": True}), append=False)

    def delete_saved(self) -> None:
        saved = self.saved.currentData()
        if isinstance(saved, dict) and saved.get("mine"):
            self._call("backlot.search.saved.delete", {"id": saved["id"]})
            self._load_saved()

    def ui_state(self) -> dict[str, Any]:
        return {
            "text": self.text.text(), "type": self.scope.currentData(), "here": self.here.isChecked(),
            "filters": [k for k, b in self.filters.items() if b.isChecked()],
            "hits": [self._hit(self.results.topLevelItem(i)) for i in range(self.results.topLevelItemCount())],
            "next": self._next, "facets": self.facets.text(),
        }  # fmt: skip
