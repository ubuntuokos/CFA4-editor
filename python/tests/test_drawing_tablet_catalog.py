"""CFA4-DIGITAL-DRAWING-001 D1: the drawing tablet research catalog (section 3.4)."""

from __future__ import annotations

import copy
import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt import drawing_tablet_catalog as cat

SCHEMA = cat.DATA_DIR / "catalog.schema.json"


def _data() -> dict[str, Any]:
    data: dict[str, Any] = json.loads(cat.CATALOG_PATH.read_text(encoding="utf-8"))
    return data


def test_shipped_catalog_is_valid_and_not_a_support_list() -> None:
    data = cat.load_catalog()
    ids = [e["id"] for e in data["entries"]]
    assert len(ids) == len(set(ids)) and len(ids) >= 10
    for e in data["entries"]:
        assert e["state"] != "PHYSICALLY_TESTED_PASS"
        assert e["physicalTest"]["status"] == "NOT_RUN"
        if e["kind"] == "component":
            assert e["redistribution"] == "never"
            assert all(v["status"] != "PASS" or v["evidence"] for v in e["r8"].values())


def test_json_schema_agrees_when_jsonschema_is_installed() -> None:
    jsonschema = pytest.importorskip("jsonschema")
    schema = json.loads(SCHEMA.read_text(encoding="utf-8"))
    jsonschema.Draft202012Validator.check_schema(schema)
    jsonschema.validate(_data(), schema)


@pytest.mark.parametrize("mutate", [
    lambda d: d.update(extra=1),
    lambda d: d.update(schemaVersion=2),
    lambda d: d.update(schemaVersion=True),
    lambda d: d.update(catalogVersion="x"),
    lambda d: d["entries"].append(copy.deepcopy(d["entries"][0])),
    lambda d: d["entries"][0].update(unknownField=1),
    lambda d: d["entries"][0].update(redistribution="allowed"),
    lambda d: d["entries"][0].update(state="PHYSICALLY_TESTED_PASS"),
    lambda d: d["entries"][0].update(officialUrl="http://example.org/x"),
    lambda d: d["entries"][0].update(name="x" * 2001),
    lambda d: d["entries"][0].update(sessions=["wayland", "wayland"]),
    lambda d: d["entries"][0]["r8"]["R8.1"].update(evidence=""),
    lambda d: d["entries"][0]["r8"].pop("R8.7"),
    lambda d: d["entries"][0]["sources"][0].update(url="javascript:alert(1)"),
    lambda d: d["entries"][-1]["usb"].update(vid="0x56a"),
    lambda d: d["entries"][-1]["usb"].update(vid="056a"),
    lambda d: d["entries"][-1]["features"].update(pressure="yes"),
    lambda d: d["entries"][-1].update(kind="other"),
    lambda d: d.update(entries="nope"),
    lambda d: d.update(entries=[None]),
    lambda d: d.update(entries=[{}] * 501),
])
def test_hostile_catalog_is_rejected_with_an_error_not_a_crash(mutate: Callable[[dict[str, Any]], object]) -> None:
    d = _data()
    mutate(d)
    with pytest.raises(cat.CatalogError):
        cat.validate(d)


@pytest.mark.parametrize("value", [None, 1, "x", [], float("nan")])
def test_non_object_top_level_is_rejected(value: object) -> None:
    with pytest.raises(cat.CatalogError):
        cat.validate(value)


def test_unreadable_or_oversized_or_deeply_nested_files_are_errors(tmp_path: Path) -> None:
    with pytest.raises(cat.CatalogError):
        cat.load_catalog(tmp_path / "missing.json")
    bad = tmp_path / "bad.json"
    bad.write_text("{not json", encoding="utf-8")
    with pytest.raises(cat.CatalogError):
        cat.load_catalog(bad)
    big = tmp_path / "big.json"
    big.write_bytes(b" " * (cat.MAX_BYTES + 1))
    with pytest.raises(cat.CatalogError):
        cat.load_catalog(big)
    deep = tmp_path / "deep.json"
    deep.write_text("[" * 200000 + "]" * 200000, encoding="utf-8")
    with pytest.raises(cat.CatalogError):
        cat.load_catalog(deep)
    binary = tmp_path / "bin.json"
    binary.write_bytes(b"\xff\xfe\x00")
    with pytest.raises(cat.CatalogError):
        cat.load_catalog(binary)
