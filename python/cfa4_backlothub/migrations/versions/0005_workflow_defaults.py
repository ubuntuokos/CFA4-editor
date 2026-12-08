"""Workflow Engine base flows (G2-04 sections 2, 9): the production flow and the structural element flows, active.

Seeds a status list for structural elements (the 3rd step left their ``status_id`` empty) and one shared, active definition for
the production and for every structural element type. The ids are derived (uuid5) so the migration is repeatable.

Revision ID: 0005
Revises: 0004
"""

from __future__ import annotations

import hashlib
import json
import uuid
from typing import Any

import sqlalchemy as sa
from alembic import op

revision = "0005"
down_revision = "0004"
branch_labels = None
depends_on = None

_NS = uuid.UUID("5d6c1a9e-3b7e-5c0a-9f55-0c0a0f4a7b01")  # the namespace of the 0001 seed ids
_SEED_ACTOR = "system:migration"
_STRUCTURAL = ["season", "unit", "episode", "spot", "sequence", "scene", "shot"]
_ELEMENT_STATUSES = [
    ("waiting", 1, "planned"), ("wip", 2, "active"), ("pending_review", 3, "active"),
    ("approved", 4, "closed"), ("retake", 5, "active"), ("omitted", 6, "cancelled"),
]  # fmt: skip


def _id(*parts: str) -> str:
    return str(uuid.uuid5(_NS, "/".join(parts)))


def _digest(raw: Any) -> bytes:
    """The same bytes as ``workflow.definition.digest`` (kept here so an old migration never depends on later code)."""
    canonical = json.dumps(raw, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
    return hashlib.sha256(b"cfa4-backlot-workflow/v1\x00" + canonical).digest()


def production_flow() -> dict[str, Any]:
    states = ["development", "pre_production", "production", "post_production", "delivered", "closed", "on_hold", "cancelled"]
    roles = ["owner", "producer"]

    def tr(code: str, src: Any, to: str, **more: Any) -> dict[str, Any]:
        return {"code": code, "command": f"backlot.production.{code}", "from": src, "to": to, "roles": roles, **more}

    return {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "production"}, "states": states, "initial": "development",
        "terminal": ["closed", "cancelled"],
        "transitions": [
            tr("start_pre_production", ["development"], "pre_production"),
            tr("start_production", ["pre_production"], "production"),
            tr("start_post_production", ["production"], "post_production"),
            tr("deliver", ["post_production"], "delivered"),
            tr("close", ["delivered"], "closed"),
            tr("reopen", ["delivered"], "post_production", comment_required=True),
            tr("hold", ["development", "pre_production", "production", "post_production"], "on_hold", comment_required=True),
            tr("resume_development", ["on_hold"], "development"),
            tr("resume_pre_production", ["on_hold"], "pre_production"),
            tr("resume_production", ["on_hold"], "production"),
            tr("resume_post_production", ["on_hold"], "post_production"),
            tr("cancel", "*", "cancelled", comment_required=True),
        ],
    }  # fmt: skip


def element_flow(type_code: str) -> dict[str, Any]:
    def cmd(action: str) -> str:
        return f"backlot.{type_code}.{action}"

    return {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "entity", "entity_type": type_code},
        "states": [s for s, _, _ in _ELEMENT_STATUSES], "initial": "waiting", "terminal": ["approved", "omitted"],
        "transitions": [
            {"code": "start", "command": cmd("start"), "from": ["waiting", "retake"], "to": "wip"},
            {"code": "submit", "command": cmd("submit"), "from": ["wip"], "to": "pending_review"},
            {"code": "approve", "command": cmd("approve"), "from": ["pending_review"], "to": "approved", "roles": ["producer", "owner"]},
            {"code": "request_changes", "command": cmd("request_changes"), "from": ["pending_review"], "to": "retake",
             "roles": ["producer", "owner"], "comment_required": True},
            {"code": "omit", "command": cmd("omit"), "from": "*", "to": "omitted",
             "guard": {"not": {"has_children_in_state": {"category": "active"}}}},
        ],
    }  # fmt: skip


def _insert_definition(code: str, kind: str, type_code: str | None, raw: dict[str, Any]) -> None:
    op.execute(
        sa.text(
            "INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, target_type_id, state, definition, "
            "digest, activated_at, created_by, updated_by) VALUES (CAST(:id AS uuid), :code, 1, NULL, :kind, "
            "(SELECT id FROM backlot.entity_type WHERE code = :type), 'active', CAST(:d AS jsonb), :digest, now(), :a, :a)"
        ).bindparams(id=_id("workflow_definition", code), code=code, kind=kind, type=type_code, d=json.dumps(raw), digest=_digest(raw), a=_SEED_ACTOR)
    )


def upgrade() -> None:
    list_id = _id("status_list", "structure_default")
    op.execute(
        sa.text(
            "INSERT INTO backlot.status_list (id, code, target, created_by, updated_by) VALUES (CAST(:id AS uuid), 'structure_default', 'entity', :a, :a)"
        ).bindparams(id=list_id, a=_SEED_ACTOR)
    )
    for code, ordinal, category in _ELEMENT_STATUSES:
        op.execute(
            sa.text(
                "INSERT INTO backlot.status (id, status_list_id, code, label_key, ordinal, category, created_by, updated_by) "
                "VALUES (CAST(:id AS uuid), CAST(:sl AS uuid), :code, :label, :ord, :cat, :a, :a)"
            ).bindparams(id=_id("status", "structure_default", code), sl=list_id, code=code, label=f"status.element.{code}", ord=ordinal, cat=category, a=_SEED_ACTOR)
        )
    op.execute(
        sa.text("UPDATE backlot.entity_type SET status_list_id = CAST(:sl AS uuid) WHERE kind = 'structural' AND status_list_id IS NULL").bindparams(sl=list_id)
    )
    # Fail closed (G2-04 section 9): a production whose status the base flow does not know stops the migration, and is listed.
    states = production_flow()["states"]
    stuck = op.get_bind().execute(
        sa.text("SELECT p.code, s.code FROM backlot.production p JOIN backlot.status s ON s.id = p.status_id WHERE s.code <> ALL(:states) ORDER BY p.code"),
        {"states": states},
    ).all()
    if stuck:
        listing = ", ".join(f"{p} ({s})" for p, s in stuck)
        raise RuntimeError(f"WF_MIGRATION_UNMAPPED_STATE: productions with a status the production flow does not have: {listing}")
    _insert_definition("production_default", "production", None, production_flow())
    for type_code in _STRUCTURAL:
        _insert_definition(f"{type_code}_default", "entity", type_code, element_flow(type_code))
    # Existing elements (created before this step) get the first status.
    op.execute(
        sa.text(
            "UPDATE backlot.production_entity e SET status_id = CAST(:st AS uuid) FROM backlot.entity_type et "
            "WHERE et.id = e.entity_type_id AND et.status_list_id = CAST(:sl AS uuid) AND e.status_id IS NULL"
        ).bindparams(st=_id("status", "structure_default", "waiting"), sl=list_id)
    )
    # Every existing production and element follows its base flow from now on. ``state_entered_at`` is the last status change in
    # the audit trail, else the row's last update (never "now": a deadline must not restart because of the migration).
    op.execute(
        """
        INSERT INTO backlot.workflow_instance (subject_kind, subject_id, production_id, definition_id, state_entered_at)
        SELECT 'production', p.id, p.id, d.id, COALESCE((SELECT max(a.occurred_at) FROM cfa4_audit.event a
                   WHERE a.subject_type = 'production' AND a.subject_id = p.id
                     AND a.action IN ('production.created', 'production.status.changed')), p.updated_at)
        FROM backlot.production p
        JOIN backlot.workflow_definition d ON d.target_kind = 'production' AND d.state = 'active' AND d.production_id IS NULL
        UNION ALL
        SELECT 'entity', e.id, e.production_id, d.id, COALESCE((SELECT max(a.occurred_at) FROM cfa4_audit.event a
                   WHERE a.subject_type = 'entity' AND a.subject_id = e.id AND a.action = 'structure.entity.created'), e.updated_at)
        FROM backlot.production_entity e
        JOIN backlot.workflow_definition d ON d.target_kind = 'entity' AND d.target_type_id = e.entity_type_id AND d.state = 'active'
        WHERE e.status_id IS NOT NULL"""
    )
    op.execute(
        """
        INSERT INTO backlot.workflow_state_period (subject_kind, subject_id, status_code, entered_at)
        SELECT i.subject_kind, i.subject_id, s.code, i.state_entered_at
        FROM backlot.workflow_instance i
        JOIN LATERAL (
            SELECT status_id FROM backlot.production WHERE i.subject_kind = 'production' AND id = i.subject_id
            UNION ALL
            SELECT status_id FROM backlot.production_entity WHERE i.subject_kind = 'entity' AND id = i.subject_id
        ) cur ON true
        JOIN backlot.status s ON s.id = cur.status_id"""
    )


def downgrade() -> None:
    # The seeded definitions are activated (immutable), so the guard trigger is lifted for this one revert.
    op.execute("ALTER TABLE backlot.workflow_definition DISABLE TRIGGER workflow_definition_guard")
    op.execute("DELETE FROM backlot.workflow_instance")
    op.execute("DELETE FROM backlot.workflow_state_period")
    op.execute("DELETE FROM backlot.workflow_definition WHERE created_by = 'system:migration'")
    op.execute("ALTER TABLE backlot.workflow_definition ENABLE TRIGGER workflow_definition_guard")
    op.execute("UPDATE backlot.production_entity SET status_id = NULL WHERE status_id IN (SELECT id FROM backlot.status WHERE status_list_id = CAST('" + _id("status_list", "structure_default") + "' AS uuid))")
    op.execute("UPDATE backlot.entity_type SET status_list_id = NULL WHERE status_list_id = CAST('" + _id("status_list", "structure_default") + "' AS uuid)")
    op.execute("DELETE FROM backlot.status WHERE status_list_id = CAST('" + _id("status_list", "structure_default") + "' AS uuid)")
    op.execute("DELETE FROM backlot.status_list WHERE id = CAST('" + _id("status_list", "structure_default") + "' AS uuid)")
