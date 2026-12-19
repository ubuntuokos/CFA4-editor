# cfa4-gate

Production gate engine (layer L2), phase F8 of `CFA4-FINAL-PLAN` (decision B). Pure logic: no UI, no provider,
no file or clock. Rust only, `unsafe` forbidden, no `unwrap`/`expect`/`panic!` outside tests.

- **Seven stages** (closed vocabulary, `Stage`): REF, STORY, CHARACTER, KEYFRAMES, CLIPS, AUDIO, FINAL. Each lists
  the signals it may observe (`Stage::signals`).
- **States**: NOT_STARTED, READY, RUNNING, WAITING_FOR_MEDIA, PASS, PASS_WITH_WARNINGS, BLOCKED, REVIEW_PENDING,
  REVIEW_PASS, REVIEW_FAIL, NOT_APPLICABLE (only with a written justification). A later stage starts only when
  every earlier one is passed or not applicable.
- **BLOCK -> FIX -> RECHECK**: `set_artifact` bumps the revision when the hash changes; every run and review of that
  and later stages is then invalid (the snapshot of artefact hashes no longer matches).
- **Measured vs subjective** (W-3 audit table, `audit_table`): a measured rule answers PASS/WARN/BLOCK, a subjective
  one only asks a review question. FINAL (and any stage with a subjective rule, or with no rule at all) needs a
  human review; no machine result is ever a full PASS there.
- **OBSERVE mode** (H-17): every rule starts in OBSERVE; its BLOCK is stored as a WARN with `observed_block`.
  `promote_rule` makes it ENFORCE.
- **Tack after three blocked rounds** (W-4): `needs_tack`.
- **Without a provider**: missing media is WAITING_FOR_MEDIA, never a pass (`set_media_missing`).
- **Beat grid** as metadata (`set_beat_grid`), optional input from the audio analysis.
- **Approval hand-off**: `approval_input` yields the stage states and warnings for the S1 approval record, and
  refuses until every stage is passed (FINAL included).

First rule set: G-2 contact sheet, G-7 tempo distribution / slideshow risk / repeated variant / source-media review,
all in OBSERVE mode.

## Open items (registered, not forgotten)

- **Engine commands**: `gate.get/setArtifact/run/mediaMissing/beatGrid` are built (stored in the sequence item's metadata).
- **`gate.review`, `gate.promote`, `gate.notApplicable`** are built as `human_only` (owner approval 2026-12-14). The GUI confirmation dialog (challenge, audit event, ADR 0017 §5–6) comes with the Production Board.
- **Production Board** (name per H-22): the read-only Qt panel is built (`python/cfa4_qt/panels/production_board.py`). The confirmation dialog for the three `human_only` decisions (challenge, audit event, a GUI-only call path; ADR 0017 §2–6) is not built: it is shared with the Plan Review (F3) and has no button on the board until it exists.
- **Measurements**: tempo distribution, slideshow risk and repeated variant are built (`measure.rs`, `gate.measure`). Not built: the G-2 contact-sheet check (needs the contact-sheet artefact of the approval crate wired to a stage) and the G-7 source-media review (subjective: a person answers it).
- **AC-01…AC-22 mapping**: the detailed acceptance list is not in the repo; the mapping to tests is added when
  the commands exist (AC-14, AC-19, AC-22 first).
- **Gate-to-approval wiring** in the engine (`ApprovalRecord` input): with the commands.
