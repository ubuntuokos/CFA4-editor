"""How P0 creative entities sit next to BacklotHub without duplicating its tables."""

from __future__ import annotations

# Existing BacklotHub tables the creative schema must not recreate.
BACKLOT_TABLES_NOT_DUPLICATED = (
    "production",
    "workflow_definition",
    "workflow_instance",
    "task",
)

# Complementary tables owned by crates/store migrate component ``story``.
STORY_TABLES = (
    "creative_project",
    "creative_workflow",
    "workflow_execution",
    "workflow_step",
    "skill_version",
    "canvas_object",
    "canvas_version",
)


def production_link(production_id: str | None) -> str | None:
    """Optional BacklotHub production id stored by value (no cross-schema foreign key)."""
    if production_id is None:
        return None
    text = production_id.strip()
    if not text or len(text) > 64:
        raise ValueError("production id must be 1..64 characters")
    return text
