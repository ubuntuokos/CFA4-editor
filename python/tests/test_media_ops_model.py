"""Media Operations panel logic (CFA4-FFMPEG-SKILL-PLAN-001 F4: L3, L4, L5, L7, L8; I18N-1, I18N-4, I18N-5, I18N-6):
every error kind, doctor check, operation and parameter has a text, numbers and file names are sent canonically,
and the tools' free text never reaches a template."""

from __future__ import annotations

import os
import re
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from cfa4_qt import media_ops_model as M  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "crates" / "media-ops" / "src"


def snake(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def rust_error_kinds() -> set[str]:
    """The 6 refusals (error.rs `kind()`) and the 8 failures (outcome.rs `Kind`), read from the Rust source."""
    refusals = set(re.findall(r'=> "([a-z_]+)"', (SRC / "error.rs").read_text()))
    body = (SRC / "outcome.rs").read_text()
    enum = re.search(r"pub enum Kind \{(.*?)\n\}", body, re.S)
    assert enum is not None
    failures = {snake(v) for v in re.findall(r"^\s{4}([A-Z][A-Za-z]+),", enum.group(1), re.M)}
    return refusals | failures


def test_every_error_kind_of_the_runner_has_a_template() -> None:
    kinds = rust_error_kinds()
    assert len(kinds) == 14, kinds
    assert kinds == set(M.ERROR_TEMPLATES)


def test_every_doctor_check_has_a_label() -> None:
    ids = set(re.findall(r'check\("([a-z.]+)"', (SRC / "runtime.rs").read_text()))
    ids |= set(re.findall(r'id: "([a-z.]+)"', (SRC / "runtime.rs").read_text()))
    assert ids and ids <= set(M.DOCTOR_LABELS), ids - set(M.DOCTOR_LABELS)


def test_every_operation_and_parameter_has_a_label() -> None:
    catalog = (SRC / "catalog.rs").read_text()
    ops = re.findall(r'name: "([a-z]+)"', catalog)
    assert set(ops) == set(M.OPERATION_LABELS) == set(M.PARAM_LABELS)
    for block in re.split(r"\n    Operation \{", catalog)[1:]:
        op = re.search(r'name: "([a-z]+)"', block)
        assert op is not None
        keys = set(re.findall(r'(?:flag|int|num)\("([A-Za-z]+)"', block)) | set(re.findall(r'key: "([A-Za-z]+)"', block))
        assert keys == set(M.PARAM_LABELS[op.group(1)]), op.group(1)


def test_every_choice_of_the_catalog_has_a_word_or_is_a_name() -> None:
    catalog = (SRC / "catalog.rs").read_text()
    words = set(re.findall(r'Choice\(&\[((?:"[a-z]+",?\s*)+)\]', catalog))
    flat = {w for group in words for w in re.findall(r'"([a-z]+)"', group)}
    assert flat <= set(M.CHOICE_LABELS)


def test_error_text_fills_the_placeholders_and_never_fails() -> None:
    assert "cut" not in M.error_text("cancelled")
    assert M.error_text("unknown_param", op="cut", key="start") == 'The operation “Cut” has no setting “Start”.'
    assert "Start" in M.error_text("bad_param", op="cut", key="start")
    assert M.error_text("an_unknown_kind") == "The operation did not complete."
    assert M.error_text(None) == "The operation did not complete."
    # a key of an operation the panel does not know is shown as it is
    assert "zzz" in M.error_text("bad_param", op="cut", key="zzz")


def test_details_are_english_cut_clean_and_never_split_a_character() -> None:
    assert M.details("plain text") == "plain text"
    assert "\x1b" not in M.details("a\x1b[31mred\x00")
    assert M.details(123) == ""
    long = "é" * 5000
    cut = M.details(long)
    assert len(cut.encode("utf-8")) <= M.DETAILS_LIMIT + len("…".encode())
    assert cut.endswith("…") and "\ufffd" not in cut
    # a lone surrogate (a bad encoding) is replaced, not raised
    assert M.details("a\udcffb") == "a\ufffdb"


def test_a_file_name_that_is_not_utf8_is_refused_and_others_pass() -> None:
    bad = os.fsdecode(b"/media/\xff\xfe.mov")
    assert not M.utf8_ok(bad)
    for good in ("/media/árvíztűrő tükörfúrógép.mov", "/媒体/日本語 ファイル.mov", "/медиа/клип 1.mov", "/a b/c.mov"):
        assert M.utf8_ok(good)


@pytest.mark.parametrize(
    ("locale", "text", "value"),
    [("hu_HU", "0,5", 0.5), ("de_DE", "-23,5", -23.5), ("en_US", "0.5", 0.5), ("hu_HU", "48000", 48000.0)],
)
def test_numbers_are_read_with_the_users_locale_and_sent_with_a_point(locale: str, text: str, value: float) -> None:
    from PySide6.QtCore import QLocale

    number = M.parse_number(text, QLocale(locale))
    assert number == value
    sent = M.canonical_number(number)
    assert sent == value
    assert "," not in str(sent)


@pytest.mark.parametrize(("locale", "text"), [("en_US", "1,5"), ("hu_HU", "1 000"), ("de_DE", "1.000,5"), ("en_US", "abc"), ("en_US", "1e3"), ("en_US", "nan")])
def test_a_value_that_cannot_be_read_is_refused_not_guessed(locale: str, text: str) -> None:
    from PySide6.QtCore import QLocale

    with pytest.raises(M.NumberError):
        M.parse_number(text, QLocale(locale))


def test_times_use_a_point_and_refuse_a_mixed_or_foreign_text() -> None:
    from PySide6.QtCore import QLocale

    hu, en = QLocale("hu_HU"), QLocale("en_US")
    assert M.canonical_time("1,5", hu) == "1.5"
    assert M.canonical_time("00:01:02.5", en) == "00:01:02.5"
    for bad in ("1,5.5", "1;5", "-3", "ten"):
        with pytest.raises(M.NumberError):
            M.canonical_time(bad, hu)


def test_a_job_takes_the_engines_answers() -> None:
    job = M.Job(op="cut", inputs=["/a.mov"], output="/o.mov", id=3)
    job.apply({"status": "running", "message": "Running"}, 1.0)
    assert job.state == "running" and not job.final()
    job.apply({"status": "done", "report": {"outcome": {"completed": True}, "committed": ["/o.mov"]}}, 2.0)
    assert job.state == "done" and job.committed == ["/o.mov"] and job.summary() == ""

    rejected = M.Job(op="cut", inputs=[], output="")
    rejected.apply({"status": "rejected", "error": {"kind": "bad_param", "message": "cut: parameter `start`: x", "op": "cut", "key": "start"}}, 1.0)
    assert rejected.state == "rejected" and rejected.error_kind == "bad_param"
    assert "Start" in rejected.summary() and "parameter `start`" in rejected.detail

    failed = M.Job(op="export", inputs=[], output="")
    failed.apply({"status": "failed", "report": {"outcome": {"completed": False, "kind": "source_changed", "message": "changed", "skillReason": "r"}, "stderrTail": "tail"}}, 1.0)
    assert failed.error_kind == "source_changed" and failed.detail == "changed\nr\ntail"

    cancelled = M.Job(op="export", inputs=[], output="")
    cancelled.apply({"status": "cancelled", "report": {"outcome": {"completed": False, "kind": "cancelled", "message": "m"}}}, 1.0)
    assert cancelled.state == "cancelled" and cancelled.error_kind == "cancelled"


def test_a_hostile_answer_does_not_raise() -> None:
    job = M.Job(op="cut", inputs=[], output="")
    job.apply({"status": 5, "error": "text", "report": [1, 2]}, 1.0)
    assert job.state == "failed"
    job.apply({"status": "failed", "error": {"kind": ["x"], "message": 7}}, 1.0)
    assert job.error_kind == "failed"


def test_the_request_leaves_out_what_is_off_and_keeps_paths_as_given() -> None:
    op = {"operation": "cut"}
    request = M.build_request(op, ["/m/árvíz klip.mov"], "/w", "/w/ki.mov", {"start": "1.5", "accurate": False, "segments": "", "tolerance": 0.04})
    assert request == {
        "operation": "cut",
        "inputs": ["/m/árvíz klip.mov"],
        "params": {"start": "1.5", "tolerance": 0.04},
        "readRoots": ["/m"],
        "workDir": "/w",
        "output": "/w/ki.mov",
    }
