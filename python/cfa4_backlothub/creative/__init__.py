"""Creative Workflow complementary mapping (CFA4-CREATIVE-AI-WORKFLOW-001 P0).

The durable rows live in the shared PostgreSQL cluster's ``story`` schema (``crates/store``).
This package does not create ``backlot.production``, ``workflow_definition``,
``workflow_instance``, ``task`` or ``cfa4_audit`` tables.
"""

from .mapping import BACKLOT_TABLES_NOT_DUPLICATED, STORY_TABLES, production_link

__all__ = ["BACKLOT_TABLES_NOT_DUPLICATED", "STORY_TABLES", "production_link"]
