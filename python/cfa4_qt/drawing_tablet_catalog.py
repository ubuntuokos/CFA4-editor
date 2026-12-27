"""Drawing tablet research catalog loader (CFA4-DIGITAL-DRAWING-001 D1, section 3.4).

The catalog is versioned, sourced data (``data/drawing_tablets/catalog.json``, schema
``catalog.schema.json``). It is a research list, not a support list: a missing proof is never
``PASS``. Every field is hostile input (R2.4): an unknown field, a wrong type, an over-long text, a
duplicate id, a non-https URL or a state that claims more than the evidence allows raises
:class:`CatalogError`; nothing here panics or touches the network or the system.
"""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
MAX_BYTES = 1_048_576
MAX_ENTRIES = 500
MAX_TEXT = 2000
DATA_DIR = Path(__file__).resolve().parent / "data" / "drawing_tablets"
CATALOG_PATH = DATA_DIR / "catalog.json"

STATES = {
    "NOT_DETECTED", "DETECTED_UNVERIFIED", "SYSTEM_DRIVER_ACTIVE", "DOCUMENTED_COMPATIBLE",
    "PHYSICALLY_TESTED_PASS", "PARTIAL", "CONFLICT", "UNSUPPORTED", "UNKNOWN",
}
ROLES = {"kernel_driver", "userspace_driver", "xorg_driver", "device_database", "vendor_package", "userspace_daemon"}
R8_STATUS = {"PASS", "PARTIAL", "FAIL", "BLOCKER", "NOT_RUN"}
FEATURES = ("pen", "pressure", "tilt", "rotation", "eraser", "buttons", "pad", "touch", "multiMonitor")
_ID = re.compile(r"^[a-z0-9][a-z0-9.-]{0,63}$")
_SID = re.compile(r"^S[0-9]{1,3}[a-z]?$")
_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
_HEX4 = re.compile(r"^[0-9a-f]{4}$")
_VERSION = re.compile(r"^\d{4}-\d{2}-\d{2}\.\d{1,3}$")
_URL = re.compile(r"^https://\S{1,500}$")


class CatalogError(ValueError):
    """The catalog is not valid; the message names the field."""


def _fail(path: str, why: str) -> CatalogError:
    return CatalogError(f"{path}: {why}")


def _obj(v: Any, path: str, required: set[str], optional: frozenset[str] = frozenset()) -> dict[str, Any]:
    if not isinstance(v, dict):
        raise _fail(path, "must be an object")
    missing = required - v.keys()
    if missing:
        raise _fail(path, f"missing {sorted(missing)}")
    extra = v.keys() - required - optional
    if extra:
        raise _fail(path, f"unknown field {sorted(extra)}")
    return v


def _text(v: Any, path: str, *, empty_ok: bool = False) -> str:
    if not isinstance(v, str) or len(v) > MAX_TEXT or (not v and not empty_ok):
        raise _fail(path, f"must be a text of 1..{MAX_TEXT} characters")
    return v


def _match(v: Any, rx: re.Pattern[str], path: str) -> str:
    if not isinstance(v, str) or not rx.match(v):
        raise _fail(path, f"does not match {rx.pattern}")
    return v


def _enum(v: Any, allowed: set[str] | tuple[str, ...], path: str) -> str:
    if not isinstance(v, str) or v not in allowed:
        raise _fail(path, f"must be one of {sorted(allowed)}")
    return v


def _list(v: Any, path: str, max_items: int) -> list[Any]:
    if not isinstance(v, list) or len(v) > max_items:
        raise _fail(path, f"must be a list of at most {max_items}")
    return v


def _sources(v: Any, path: str, min_items: int) -> None:
    items = _list(v, path, 50)
    if len(items) < min_items:
        raise _fail(path, f"needs at least {min_items} source")
    for i, s in enumerate(items):
        p = f"{path}[{i}]"
        s = _obj(s, p, {"id", "url", "checked", "note"})
        _match(s["id"], _SID, p + ".id")
        _match(s["url"], _URL, p + ".url")
        _match(s["checked"], _DATE, p + ".checked")
        _text(s["note"], p + ".note")


def _physical(v: Any, path: str) -> None:
    v = _obj(v, path, {"status", "note"})
    _enum(v["status"], {"NOT_RUN", "PASS", "PARTIAL", "FAIL"}, path + ".status")
    _text(v["note"], path + ".note")


def _component(e: dict[str, Any], path: str) -> None:
    _obj(e, path, {"id", "kind", "name", "vendor", "role", "sessions", "license", "ubuntuPackage", "officialUrl",
                   "redistribution", "state", "limitations", "sources", "r8", "physicalTest"})
    _text(e["name"], path + ".name")
    if e["vendor"] is not None:
        _text(e["vendor"], path + ".vendor")
    _enum(e["role"], ROLES, path + ".role")
    sessions = _list(e["sessions"], path + ".sessions", 2)
    if not sessions or len(set(map(str, sessions))) != len(sessions):
        raise _fail(path + ".sessions", "needs one or two distinct sessions")
    for s in sessions:
        _enum(s, {"wayland", "x11"}, path + ".sessions")
    lic = _obj(e["license"], path + ".license", {"spdx", "check", "evidence"})
    if lic["spdx"] is not None:
        _text(lic["spdx"], path + ".license.spdx")
    _enum(lic["check"], {"verified", "partial", "unverified"}, path + ".license.check")
    _text(lic["evidence"], path + ".license.evidence")
    if lic["spdx"] is None and lic["check"] != "unverified":
        raise _fail(path + ".license", "an unknown licence must be 'unverified'")
    pkg = e["ubuntuPackage"]
    if pkg is not None:
        pkg = _obj(pkg, path + ".ubuntuPackage", {"name", "version", "release", "evidence"})
        for k in pkg:
            _text(pkg[k], f"{path}.ubuntuPackage.{k}")
    _match(e["officialUrl"], _URL, path + ".officialUrl")
    if e["redistribution"] != "never":
        raise _fail(path + ".redistribution", "CFA4 never redistributes a driver (R3.4)")
    _enum(e["state"], STATES, path + ".state")
    for i, t in enumerate(_list(e["limitations"], path + ".limitations", 50)):
        _text(t, f"{path}.limitations[{i}]")
    _sources(e["sources"], path + ".sources", 1)
    r8 = _obj(e["r8"], path + ".r8", {f"R8.{i}" for i in range(1, 8)})
    for k, v in r8.items():
        v = _obj(v, f"{path}.r8.{k}", {"status", "evidence"})
        _enum(v["status"], R8_STATUS, f"{path}.r8.{k}.status")
        _text(v["evidence"], f"{path}.r8.{k}.evidence", empty_ok=True)
        if v["status"] in {"PASS", "PARTIAL", "BLOCKER", "FAIL"} and not v["evidence"]:
            raise _fail(f"{path}.r8.{k}", "a result without evidence is not allowed")
    _physical(e["physicalTest"], path + ".physicalTest")
    if e["state"] == "PHYSICALLY_TESTED_PASS" and e["physicalTest"]["status"] != "PASS":
        raise _fail(path + ".state", "PHYSICALLY_TESTED_PASS needs a passed physical test")


def _family(e: dict[str, Any], path: str) -> None:
    _obj(e, path, {"id", "kind", "name", "vendor", "models", "usb", "connection", "features", "state",
                   "researchNote", "sources", "physicalTest"})
    _text(e["name"], path + ".name")
    _text(e["vendor"], path + ".vendor")
    models = _list(e["models"], path + ".models", 100)
    if not models:
        raise _fail(path + ".models", "needs at least one model name")
    for m in models:
        _text(m, path + ".models")
    usb = _obj(e["usb"], path + ".usb", {"vid", "pid", "ambiguous"})
    for k in ("vid", "pid"):
        if usb[k] is not None:
            _match(usb[k], _HEX4, f"{path}.usb.{k}")
    if not isinstance(usb["ambiguous"], bool):
        raise _fail(path + ".usb.ambiguous", "must be true or false")
    if (usb["vid"] is None) != (usb["pid"] is None):
        raise _fail(path + ".usb", "vid and pid are both known or both unknown")
    conn = _list(e["connection"], path + ".connection", 3)
    if len(set(map(str, conn))) != len(conn):
        raise _fail(path + ".connection", "duplicate value")
    for c in conn:
        _enum(c, {"usb", "wireless_receiver", "bluetooth"}, path + ".connection")
    feats = _obj(e["features"], path + ".features", set(FEATURES))
    for k, v in feats.items():
        _enum(v, {"known", "unknown", "unsupported"}, f"{path}.features.{k}")
    _enum(e["state"], STATES, path + ".state")
    _text(e["researchNote"], path + ".researchNote")
    _sources(e["sources"], path + ".sources", 0)
    _physical(e["physicalTest"], path + ".physicalTest")
    if e["state"] in {"DOCUMENTED_COMPATIBLE", "PHYSICALLY_TESTED_PASS"} and not e["sources"]:
        raise _fail(path + ".state", "a compatibility claim needs a source")
    if e["state"] == "PHYSICALLY_TESTED_PASS" and e["physicalTest"]["status"] != "PASS":
        raise _fail(path + ".state", "PHYSICALLY_TESTED_PASS needs a passed physical test")


def validate(data: Any) -> dict[str, Any]:
    """Return ``data`` if it is a valid catalog, else raise :class:`CatalogError`."""
    top = _obj(data, "catalog", {"schemaVersion", "catalogVersion", "checked", "note", "entries"})
    if top["schemaVersion"] != SCHEMA_VERSION or isinstance(top["schemaVersion"], bool):
        raise _fail("catalog.schemaVersion", f"only version {SCHEMA_VERSION} is understood")
    _match(top["catalogVersion"], _VERSION, "catalog.catalogVersion")
    _match(top["checked"], _DATE, "catalog.checked")
    _text(top["note"], "catalog.note")
    seen: set[str] = set()
    for i, e in enumerate(_list(top["entries"], "catalog.entries", MAX_ENTRIES)):
        path = f"catalog.entries[{i}]"
        if not isinstance(e, dict):
            raise _fail(path, "must be an object")
        eid = _match(e.get("id"), _ID, path + ".id")
        if eid in seen:
            raise _fail(path + ".id", f"duplicate id {eid!r}")
        seen.add(eid)
        kind = e.get("kind")
        if kind == "component":
            _component(e, path)
        elif kind == "family":
            _family(e, path)
        else:
            raise _fail(path + ".kind", "must be 'component' or 'family'")
    return top


def load_catalog(path: Path | None = None) -> dict[str, Any]:
    """Read and validate the catalog file; any problem raises :class:`CatalogError`."""
    p = path or CATALOG_PATH
    try:
        size = p.stat().st_size
        if size > MAX_BYTES:
            raise CatalogError(f"{p.name}: larger than {MAX_BYTES} bytes")
        raw = p.read_text(encoding="utf-8")
        data = json.loads(raw)
    except CatalogError:
        raise
    except (OSError, UnicodeDecodeError, ValueError, RecursionError) as exc:
        raise CatalogError(f"{p.name}: cannot read: {type(exc).__name__}") from exc
    return validate(data)
