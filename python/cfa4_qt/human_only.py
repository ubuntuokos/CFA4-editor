"""Widgets whose value only the person may change (``human_only``, ADR 0017, R5.12): they carry this
property, and the control channel refuses pointer and keyboard input on them."""

HUMAN_ONLY_PROPERTY = "cfa4HumanOnly"

# The name the vendored skill window marks its widgets with (CFA4-SKILLS-PLAN-001 chapter 16): the same property.
HUMAN_ONLY = HUMAN_ONLY_PROPERTY
