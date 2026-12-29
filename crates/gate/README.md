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

What is built: the state machine, the stage vocabulary, the rules and OBSERVE mode, `gate.*` commands, the
three `human_only` decisions, the first measured checks (`gate.measure`) and the read-only Production Board.
What is left, and what each item waits for:

- **The confirmation dialog for the three `human_only` decisions** (challenge, audit event, a GUI-only call path;
  ADR 0017 §2–6). It belongs to the Plan Review project (PLANNOTATOR, PLR-F2), which defines the shared challenge
  and the dialog; reported as an overlap (R1.4), not built here. The board shows no decision button until it exists.
- **Gate result into the approval record** (`ApprovalRecord` input): the engine has no approval ledger yet; it comes
  with the E1 transaction (ticket #49, F4's open part). `gate.get` already returns `approval: {ready, warnings}`.
- **G-2 contact-sheet check**: needs the contact-sheet artefact (`cfa4-approval::ContactSheet`) wired to the
  KEYFRAMES stage, which also waits for E1 and the timeline adapter.
- **G-7 source-media review**: subjective, a person answers it through `gate.review` (needs the dialog above).
- **AC-01…AC-22 mapping**: the detailed acceptance list is not in the repo; the mapping to tests is added when it
  is supplied (AC-14, AC-19, AC-22 first).
- **Rules beyond the first set**, added one at a time in OBSERVE mode.
- **F9 onwards** wait by plan (H-15): no AI layer or Event Fabric in the code yet; the PG driver is decided (`tokio-postgres`, FINAL-PLAN ch. 20 X-3); entry also needs AGENTIC-E1/E2 (`project_uuid`) and E5.
