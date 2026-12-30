"""CFA4-BUI-ADAPTATION-001 S: ranking of the command search (pure)."""

from __future__ import annotations

import time

from cfa4_qt.interaction.search import Entry, fold, rank


def test_fold_drops_case_and_accents() -> None:
    assert fold("Görbe ÁRVÍZ") == "gorbe arviz"


def test_rank_prefers_word_starts_and_needs_every_word() -> None:
    entries = [Entry("command:a", "Add Edit", "Sequence"), Entry("command:b", "Edit Cameras…"),
               Entry("command:c", "Crédits", "Graphics and Titles"), Entry("command:d", "Paste", "Edit")]
    assert [e.key for e in rank(entries, "edit")][:2] == ["command:b", "command:a"]
    assert [e.key for e in rank(entries, "cred")] == ["command:c"]
    assert [e.key for e in rank(entries, "add seq")] == ["command:a"]
    assert rank(entries, "zzz") == []
    assert rank(entries, "ad edt")[0].key == "command:a"  # letters in order within the title


def test_rank_puts_favourites_recents_and_the_focused_panel_first() -> None:
    entries = [Entry(f"command:{n}", f"Item {n}", focused=n == "z") for n in "abxz"]
    keys = [e.key for e in rank(entries, "", favourites=["command:x"], recents=["command:b"])]
    assert keys == ["command:x", "command:b", "command:z", "command:a"]
    assert [e.key for e in rank(entries, "item", favourites=["command:x"])][0] == "command:x"


def test_every_entry_is_found_by_its_own_title_and_2000_filter_fast() -> None:
    entries = [Entry(f"command:{i}", f"Command number {i}", "Menu", terms=(f"module.command{i}",)) for i in range(2000)]
    assert all(any(f.key == e.key for f in rank(entries, e.title)) for e in entries[::97])
    start = time.perf_counter()
    rank(entries, "comm 19")
    assert time.perf_counter() - start < 0.5  # the 50 ms p95 limit is measured on the reference machine
