"""BacklotHub creative mapping stays complementary to the existing production tables."""

from cfa4_backlothub.creative.mapping import BACKLOT_TABLES_NOT_DUPLICATED, STORY_TABLES


def test_mapping_lists_the_protected_backlot_tables() -> None:
    assert "production" in BACKLOT_TABLES_NOT_DUPLICATED
    assert "workflow_definition" in BACKLOT_TABLES_NOT_DUPLICATED
    assert "workflow_instance" in BACKLOT_TABLES_NOT_DUPLICATED
    assert "task" in BACKLOT_TABLES_NOT_DUPLICATED
    assert "creative_project" in STORY_TABLES
