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
- **`gate.review`, `gate.promote`, `gate.notApplicable`** are decisions of a person: they must be `human_only` (R5.12), which needs the owner's approval to extend `HUMAN_ONLY` (decision card asked). Not built until then.
- **Production Board** view in the Qt GUI (name per H-22): after the commands.
- **The measurements themselves** (contact-sheet check, tempo distribution, slideshow risk, repeated variant) as
  engine checks that call `record_run`: next F8 PRs; this crate only holds the verdict logic.
- **AC-01…AC-22 mapping**: the detailed acceptance list is not in the repo; the mapping to tests is added when
  the commands exist (AC-14, AC-19, AC-22 first).
- **Gate-to-approval wiring** in the engine (`ApprovalRecord` input): with the commands.
