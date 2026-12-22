"""Completeness gate for new interface strings (CFA4-ACCEL-G5-REMAINING-001, R5.3).

Owner decision 2026-12-19: nobody wants to work in an application that mixes languages, so a new
interface string is not "done" until the whole catalog has it: all 32 full ``i18n/<code>.tsv``.
(``en-gb`` / ``en-au`` list only the spellings that differ from the US-English source.)

* every key in ``i18n/required/*.keys`` is translated in every full catalog (100%, no 98% slack);
* a translation is not a copy of the English source (except product / technology names);
* placeholders match;
* a key with a British spelling has an ``en-gb`` entry;
* the number of Qt strings a catalog lacks never grows past ``i18n/required/baseline-missing.json``
  (shrink-only ratchet; the old gap is not this gate's job);
* a Qt literal added since the base branch must be in the key list and translated.

No Qt import and no GPU: this runs in the plain Python CI job.
"""

from __future__ import annotations

import ast
import functools
import json
import re
import subprocess
from collections.abc import Iterable, Mapping
from pathlib import Path

import pytest
from cfa4_qt.i18n import LANGUAGES, parse_catalog

ROOT = Path(__file__).resolve().parents[2]
CATALOGS = ROOT / "i18n"
REQUIRED = CATALOGS / "required"
QT = ROOT / "python" / "cfa4_qt"
PARTIAL = {"en", "en-gb", "en-au"}
FULL = sorted(set(LANGUAGES) - PARTIAL)
PLACEHOLDER = re.compile(r"\{\w+\}")
LITERAL = re.compile(r"""\b(?:tr|fmt|N_)\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)')""")
# product and technology names that keep their spelling in every language
NAMES = {
    "CFA4",
    "VA-API",
    "NVENC",
    "NVDEC",
    "Vulkan",
    "CUDA",
    "NPU",
    "OpenVINO",
    "Burn",
    "Whisper",
    "Kokoro",
    "H.264",
    "H.265",
    "HEVC",
    "AV1",
    "GPU",
    "CPU",
    "FFmpeg",
    "GStreamer",
    "AMD",
    "Intel",
    "NVIDIA",
    "MB",
}
# US spelling -> British spelling (a key containing the left word needs an en-gb entry)
BRITISH = {
    "color": "colour",
    "center": "centre",
    "gray": "grey",
    "license": "licence",
    "favorite": "favourite",
    "canceled": "cancelled",
    "analyze": "analyse",
    "behavior": "behaviour",
    "meter": "metre",
    "organize": "organise",
    "initialize": "initialise",
    "normalize": "normalise",
    "optimize": "optimise",
    "recognize": "recognise",
    "synchronize": "synchronise",
    "customize": "customise",
    "labeling": "labelling",
}


def unescape(text: str) -> str:
    return text.replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")


def read_keys(paths: Iterable[Path]) -> list[str]:
    keys: list[str] = []
    for path in sorted(paths):
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                keys.append(unescape(line))
    return keys


@functools.cache
def plain_catalog(code: str) -> dict[str, str]:
    return parse_catalog((CATALOGS / f"{code}.tsv").read_text(encoding="utf-8"))[0]


def is_name_only(text: str) -> bool:
    """True when every word of ``text`` is a product or technology name or a placeholder or a number."""
    words = re.split(r"[\s/(),:;.]+", PLACEHOLDER.sub("", text))
    return all(not w or w in NAMES or w.isdigit() or not any(c.isalpha() for c in w) for w in words)


def same_as_source_ok() -> set[tuple[str, str]]:
    """``(code, source)`` pairs whose translation is genuinely the English word (cognates)."""
    path = REQUIRED / "same-as-source.tsv"
    pairs: set[tuple[str, str]] = set()
    for line in path.read_text(encoding="utf-8").splitlines() if path.is_file() else []:
        parts = line.split("\t")
        if len(parts) == 2 and not line.startswith("#"):
            pairs.add((parts[0], unescape(parts[1])))
    return pairs


def key_problems(
    keys: Iterable[str], catalogs: Mapping[str, Mapping[str, str]], same_ok: frozenset[tuple[str, str]] = frozenset()
) -> list[str]:
    """Human-readable problems of ``keys`` against ``catalogs`` (language code -> source -> translation)."""
    problems: list[str] = []
    for key in keys:
        for code, catalog in catalogs.items():
            if code in PARTIAL:
                continue
            tr = catalog.get(key)
            if tr is None:
                problems.append(f"{code}: missing: {key!r}")
                continue
            if sorted(PLACEHOLDER.findall(tr)) != sorted(PLACEHOLDER.findall(key)):
                problems.append(f"{code}: placeholders differ: {key!r}")
            if tr == key and not is_name_only(key) and (code, key) not in same_ok:
                problems.append(f"{code}: translation is the English source: {key!r}")
        lowered = key.lower()
        if any(us in lowered for us in BRITISH) and key not in catalogs.get("en-gb", {}):
            problems.append(f"en-gb: British spelling entry missing: {key!r}")
    return problems


def qt_literals(source: str) -> set[str]:
    return {a or b for a, b in LITERAL.findall(source)}


def all_qt_literals() -> set[str]:
    found: set[str] = set()
    for path in QT.rglob("*.py"):
        tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
        for node in ast.walk(tree):
            if isinstance(node, ast.Call) and node.args:
                fn = node.func
                name = fn.id if isinstance(fn, ast.Name) else (fn.attr if isinstance(fn, ast.Attribute) else None)
                if (
                    name in ("tr", "fmt", "N_")
                    and isinstance(node.args[0], ast.Constant)
                    and isinstance(node.args[0].value, str)
                ):
                    found.add(node.args[0].value)
    return found


def missing_by_language() -> dict[str, int]:
    literals = all_qt_literals()
    return {code: sum(1 for s in literals if s not in plain_catalog(code)) for code in FULL}


def added_literals(base: str = "origin/main") -> set[str] | None:
    """Qt literals added since ``base``; None when git or the ref is unavailable."""
    try:
        out = subprocess.run(
            ["git", "diff", "-U0", f"{base}...HEAD", "--", "python/cfa4_qt"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=60,
            check=True,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    added = "\n".join(line[1:] for line in out.splitlines() if line.startswith("+") and not line.startswith("+++"))
    return qt_literals(added)


# ---- the gate's own tests: it must fail on an incomplete catalog (R2.6 spirit) -------------------


def test_the_gate_fails_on_a_missing_translation() -> None:
    catalogs = {"de": {}, "hu": {"Routes": "Útvonalak"}, "en-gb": {}}
    problems = key_problems(["Routes"], catalogs)
    assert problems == ["de: missing: 'Routes'"]


def test_the_gate_fails_on_a_copied_english_source_and_on_lost_placeholders() -> None:
    catalogs = {"de": {"Choose the device for {family}": "Choose the device for {family}", "Open {name}": "Öffnen"}}
    problems = key_problems(["Choose the device for {family}", "Open {name}"], catalogs)
    assert any("is the English source" in p for p in problems)
    assert any("placeholders differ" in p for p in problems)


def test_names_may_stay_as_they_are() -> None:
    catalogs = {"de": {"VA-API": "VA-API"}}
    assert key_problems(["VA-API"], catalogs) == []


def test_the_gate_wants_a_british_entry_for_a_us_spelling() -> None:
    catalogs = {"de": {"Gray out": "Ausgrauen"}, "en-gb": {}}
    assert key_problems(["Gray out"], catalogs) == ["en-gb: British spelling entry missing: 'Gray out'"]


# ---- the gate on the repository -----------------------------------------------------------------


def test_the_full_catalog_list_is_the_thirty_two_languages() -> None:
    assert len(FULL) == 32
    for code in FULL:
        assert (CATALOGS / f"{code}.tsv").is_file(), code
    assert (CATALOGS / "en-gb.tsv").is_file() and (CATALOGS / "en-au.tsv").is_file()


def test_every_required_key_is_in_every_full_catalog() -> None:
    keys = read_keys(REQUIRED.glob("*.keys"))
    catalogs = {code: plain_catalog(code) for code in [*FULL, "en-gb"]}
    problems = key_problems(keys, catalogs, frozenset(same_as_source_ok()))
    assert not problems, "\n".join(problems[:60])


def test_the_number_of_missing_qt_strings_never_grows() -> None:
    baseline: dict[str, int] = json.loads((REQUIRED / "baseline-missing.json").read_text(encoding="utf-8"))
    now = missing_by_language()
    grown = {c: (baseline.get(c), n) for c, n in now.items() if n > baseline.get(c, 0)}
    assert not grown, (
        f"more Qt strings lack a translation than the baseline allows (language: (baseline, now)): {grown}"
    )


def test_a_new_qt_literal_is_listed_and_translated() -> None:
    added = added_literals()
    if added is None:
        pytest.skip("no git history or origin/main to compare with")
    listed = set(read_keys(REQUIRED.glob("*.keys")))
    # an added literal is fine when every full catalog already translates it (reused text); otherwise
    # it must be in the key list, where the 32-catalog check above applies
    unlisted = sorted(s for s in added if s not in listed and not all(s in plain_catalog(c) for c in FULL))
    assert not unlisted, f"new Qt strings missing from i18n/required/*.keys: {unlisted}"
