"""The decision of the first-start PostgreSQL offer (CFA4-DATA-PG-001 §2.8, D-4; no Qt, no GPU)."""

from __future__ import annotations

from typing import Any

from cfa4_qt.db_offer import OFFER, OK, TOO_OLD, UNAVAILABLE, classify, installs_server


def reply(state: str, can_apply: bool = True) -> dict[str, Any]:
    return {"ok": True, "components": [{"check": {"component": "postgresql", "state": state, "details": [], "guidance": [], "can_apply": can_apply}}]}


def test_a_set_up_server_of_18_or_newer_says_nothing() -> None:
    assert classify(reply("ok")) == OK


def test_a_missing_server_or_cluster_is_offered() -> None:
    assert classify(reply("missing")) == OFFER


def test_an_older_server_is_only_reported_never_offered() -> None:
    assert classify(reply("missing", can_apply=False)) == TOO_OLD


def test_odd_answers_show_nothing_and_never_raise() -> None:
    odds: list[Any] = [None, 5, [], {}, {"components": 3}, {"components": [None, 4, {"check": 1}]},
                {"components": [{"check": {"component": "gpu-access", "state": "missing", "can_apply": True}}]},
                reply("pending_logout"), reply("not_checked")]
    for odd in odds:
        assert classify(odd) == UNAVAILABLE


def test_the_plan_that_installs_the_server_is_told_from_the_cluster_only_plan() -> None:
    apt = ["1. Install", "   $ apt-get install -y postgresql postgresql-18-pgvector", "2. Set up", "   $ cfa4-db-setup --os-user a"]
    only = ["1. Set up", "   $ cfa4-db-setup --os-user a"]
    assert installs_server(apt) and not installs_server(only) and not installs_server([])
