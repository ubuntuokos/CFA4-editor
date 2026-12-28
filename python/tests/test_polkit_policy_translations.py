"""The polkit texts of the system helper are in English and Hungarian
(CFA4-HW-CONTROL-SURFACES-001, AC-12, plan 13.8.2; AGENTS.md R5.8 keeps the app's own translations in i18n/)."""

from __future__ import annotations

import xml.etree.ElementTree as ET
from pathlib import Path

POLICY = Path(__file__).resolve().parents[2] / "packaging/linux/org.cfa4.system-helper.policy"
XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"


def texts(tag: str) -> dict[str, str]:
    action = ET.parse(POLICY).getroot().find("action")
    assert action is not None
    return {e.get(XML_LANG, "en"): (e.text or "").strip() for e in action.findall(tag)}


def test_description_and_message_have_english_and_hungarian() -> None:
    for tag in ("description", "message"):
        found = texts(tag)
        assert set(found) >= {"en", "hu"}, (tag, found)
        assert all(found.values()), (tag, found)
        assert found["hu"] != found["en"], tag


def test_the_description_names_the_control_surface_rule() -> None:
    # the helper's deck-udev-rule component: both languages say so
    found = texts("description")
    assert "udev" in found["en"] and "udev" in found["hu"], found


def test_the_description_names_the_secret_vault() -> None:
    # the helper's secret-vault component (ADR-0018 §9, D-SB2): both languages say so
    found = texts("description")
    assert "vault" in found["en"] and "titoktár" in found["hu"], found


def test_the_description_names_postgresql() -> None:
    # the helper's postgresql component (CFA4-DATA-PG-001 PG-V3): both languages say so
    found = texts("description")
    assert "PostgreSQL" in found["en"] and "PostgreSQL" in found["hu"], found
