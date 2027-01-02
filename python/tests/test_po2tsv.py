"""KDN-64: the Kdenlive .po reader takes only safe, missing, multi-word rows."""

from __future__ import annotations

from pathlib import Path

from cfa4_devtools import po2tsv

PO = '''# SPDX-FileCopyrightText: 2024 Jane Doe <jane@example.org>
msgid ""
msgstr ""
"Language: de\\n"

msgid "Ask me later"
msgstr "Später fragen"

msgid "min"
msgstr "Min"

#, fuzzy
msgid "Not sure yet"
msgstr "Unsicher"

msgctxt "menu"
msgid "Open project"
msgstr "Projekt öffnen"

msgid "Already there"
msgstr "Schon da"

msgid "Keep {count} items"
msgstr "Behalte Elemente"

msgid "Same words"
msgstr "Same words"
'''


def _setup(tmp_path: Path) -> tuple[Path, Path]:
    i18n = tmp_path / "i18n"
    po = tmp_path / "po" / "de"
    i18n.mkdir()
    po.mkdir(parents=True)
    (po / "kdenlive.po").write_text(PO, encoding="utf-8")
    rows = "\tAsk me later\tAsk me later\n\tmin\tmin\n\tNot sure yet\tx\n\tOpen project\tx\n"
    rows += "\tKeep {count} items\tx\n\tSame words\tx\n\tAlready there\tBereits da\n"
    (i18n / "de.tsv").write_text("# de\n" + rows.replace("\tAsk me later\tAsk me later\n", ""), encoding="utf-8")
    (i18n / "en.tsv").write_text(rows, encoding="utf-8")
    (i18n / "de.tsv.attribution").write_text("asset:        de.tsv\n", encoding="utf-8")
    return i18n, tmp_path / "po"


def test_only_a_missing_multi_word_message_with_matching_placeholders_is_taken(tmp_path: Path) -> None:
    i18n, po = _setup(tmp_path)
    result = po2tsv.plan(po, i18n)
    assert result["de"][0] == [("Ask me later", "Später fragen")]
    assert result["de"][1] == ["Jane Doe"]  # the name, never the e-mail address


def test_apply_appends_and_credits_and_never_replaces(tmp_path: Path) -> None:
    i18n, po = _setup(tmp_path)
    po2tsv.apply(po2tsv.plan(po, i18n), i18n)
    text = (i18n / "de.tsv").read_text(encoding="utf-8")
    assert "\tAsk me later\tSpäter fragen\n" in text
    assert text.count("Already there") == 1 and "Bereits da" in text
    side = (i18n / "de.tsv.attribution").read_text(encoding="utf-8")
    assert "Jane Doe" in side and "jane@example.org" not in side and "LicenseRef-KDE-Accepted-GPL" in side
    po2tsv.apply(po2tsv.plan(po, i18n), i18n)  # a second run adds nothing more
    assert (i18n / "de.tsv.attribution").read_text(encoding="utf-8").count("source-2:") == 1
    assert (i18n / "de.tsv").read_text(encoding="utf-8").count("Später fragen") == 1
