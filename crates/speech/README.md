# cfa4-speech

Speech-to-text for CFA4's Text panel ▸ Transcript (L2). User-facing behaviour, commands and
model handling: [docs/transcripts.md](../../docs/transcripts.md).

- `Transcriber` trait (mono 16 kHz in, word-timed `cfa4_project::Transcript` out) and
  `FixedTranscriber` for tests and agents.
- `models`: Whisper model catalogue (pinned revisions, SHA-256, sizes, licences) and the check of
  installed files. Downloads run in the confined `cfa4-fetch` process the engine starts
  (CFA4-SECURITY-001 D5); this crate has no network code. Weights are never bundled.
- No model inference lives here (AI-MOVE phase 4): Whisper and Silero VAD run in the AI worker process
  of CFA4-AI_modules, reached through `cfa4-ai-workers`.
- `vad::silero`: the Silero VAD model record and the window-to-voiced rule. The model
  (MIT, about 2.8 MB) is never bundled: the record `vad::silero::MODEL` (source, licence, pinned URL
  and SHA-256) is what the host shows before the user's one-time acceptance and the download; the
  file is checked against its SHA-256 by the worker, and a missing model is an error, never a
  fallback to the energy detector. The record is the hand-over point for the model manager
  (CFA4-MODEL-MANAGER-001), which will own the store and the acceptance.
- `prefilter`: the Whisper pre-filter. `speech_segments` turns one voiced flag per frame (energy or Silero) into padded, merged speech stretches; `transcribe_segments` hands only those to a `Transcriber` and shifts the words back to media time. Used by `transcript.generate {vadFilter}`.
- `mel`, `vad`, `diarize`: log-mel front end, word-bound tightening, MFCC-clustering speaker labels.
