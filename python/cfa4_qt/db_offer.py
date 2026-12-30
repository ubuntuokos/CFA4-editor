"""The first-start offer of the PostgreSQL database (CFA4-DATA-PG-001 §2.8, D-4; no Qt).

The task queue and the AI features keep their data in a PostgreSQL database (D-18a). On the first start the
editor asks the system helper about its ``postgresql`` component (``system.components``) and decides:

* ``ok``: a PostgreSQL 18 or newer is there and the CFA4 cluster is set up: nothing to say;
* ``offer``: the server is missing, or the cluster is not set up yet: the dialog shows the helper's own plan
  (``system.plan``) and runs it only after the user approves it (``system.apply``, then ``pkexec`` asks for
  the password);
* ``too_old``: a server older than 18 is installed: CFA4 never changes or upgrades it; the editor runs, the
  task queue and the AI features stay off, and there is no silent fallback;
* ``unavailable``: the helper is not part of this build, or it did not answer: nothing is shown.

The answer of the helper is parsed here without Qt, so the decision is tested in the plain Python job.
"""

from __future__ import annotations

from typing import Any

COMPONENT = "postgresql"
OK, OFFER, TOO_OLD, UNAVAILABLE = "ok", "offer", "too_old", "unavailable"
# the QSettings key where "Don't ask again" is remembered
DECLINED_KEY = "database/offerDeclined"


def _check_of(reply: Any) -> dict[str, Any] | None:
    """The ``check`` of the ``postgresql`` component in a ``system.components`` answer."""
    comps = reply.get("components") if isinstance(reply, dict) else None
    for c in comps if isinstance(comps, list) else []:
        check = c.get("check") if isinstance(c, dict) else None
        if isinstance(check, dict) and check.get("component") == COMPONENT:
            return check
    return None


def classify(reply: Any) -> str:
    """``ok`` / ``offer`` / ``too_old`` / ``unavailable``; odd or partial answers never raise."""
    check = _check_of(reply)
    if check is None:
        return UNAVAILABLE
    state = check.get("state")
    if state == "ok":
        return OK
    if state == "missing":
        return OFFER if check.get("can_apply") is True else TOO_OLD
    return UNAVAILABLE


def installs_server(lines: list[str]) -> bool:
    """True when the plan lines (``settings_system.plan_lines``) install the server packages (an ``apt-get``
    command), not only the cluster."""
    return any(line.lstrip().startswith("$ apt-get ") for line in lines)
