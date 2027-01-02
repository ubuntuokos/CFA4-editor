# Where developers keep downloaded AI models

Owner's decision (2027-01-02): every development session and every test downloads AI models into **one folder**,
`/opt/AI-modells/CFA4` (spelled exactly so), never scattered across repositories, `target/` or temporary folders.

- **Default:** `/opt/AI-modells/CFA4`. **Override:** `$CFA4_MODELS_DIR` (the cloud CI and any machine without
  `/opt/AI-modells` use it); tests and scripts never create the folder.
- **Layout:** `<root>/<model-id>/<files>`, for example `<root>/whisper-tiny/`, `<root>/silero-vad/`.
- Tests and scripts search `$CFA4_MODELS_DIR`, then `/opt/AI-modells/CFA4`, then (last resort, existing copy only)
  `<repo>/target/models`. Tests never download; a missing model prints SKIPPED.
- The product's own model store stays the user's choice (no silent default, AC-25).
- The implementation (`cfa4_speech::models::dev_model_roots`, `scripts/dev/models-dir.sh`) lives in CFA4-AI_modules.
