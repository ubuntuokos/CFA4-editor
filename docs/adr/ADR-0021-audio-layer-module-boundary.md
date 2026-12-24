# ADR 0021 – Audio Layer modulhatár (D1) és MIDI-gazda szétválasztás (U8)

**Dátum:** 2026-12-22 · **Állapot:** ELFOGADVA a `CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1 tulajdonosi jóváhagyásával (István, 2026-12-22, D1–D10 + U1–U8); F1 szerződés, ez a fájl kódot nem ír elő a D1/U8 határon túl ·
**Terv:** `CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1, D1, U8, §2.2, §5.2 ·
**Érintett rész:** `CFA4-editor` crate- és Qt6-határ; `CFA4-AI_modules` motorhatár. A nyitott `#910`–`#912`, `#946`, `#981` PR-ek fájljaihoz ez az ADR nem nyúl.

## Háttér

A mesterterv két aktív kódrepót rögzít. Az F0 audit (`CFA4-editor` `main` `bd67a4a6`) szerint a DSP, a mixer, a Qt6 panelek és a vezérlőfelület-MIDI már az editorban vannak; a Model Manager, az `ai-jobs`, a `runtime-supervisor` és a `conlang` az AI_modules oldalon él. A Whisper / Kokoro / Silero CPU-tartalék ma még az editor `crates/speech` és `crates/tts` crate-jeiben van.

## Döntés – D1 két-repós modulhatár

1. **`ubuntuokos/CFA4-editor` gazdája:** DSP (`cfa4-audio-dsp`), DAW engine, idővonal, mixer, MIDI/kotta (későbbi M4), hangszer-host (M4, R8 után), Qt6 (`python/cfa4_qt/`), `cfa4-cli serve`.
2. **`ubuntuokos/CFA4-AI_modules` gazdája:** `audio.cpp` adapter, TTS/STT/Voice Design/Foley motoradapterek, `ai-models` / `ai-jobs` / `ai-runtime-api` / `runtime-supervisor` / `ai-store`, `conlang` motor.
3. **Átmeneti CPU-tartalék az editorban (D4):** a meglévő Whisper, Kokoro-82M és Silero VAD az editorban marad, amíg a worker-út egyenértékűsége nincs igazolva. Új AI-motor nem kerül az editorba; második Model Manager, második GPU-ütemező, SQLite és donor UI tilos.
4. **Qt6 csak `cfa4-cli serve` parancsokkal** beszél a motorral (R5.9 / ADR F8). Új audiofelület a `python/cfa4_qt/` alá kerül.
5. **M1 editor-munka** (ez a PR): `cfa4-cli` `neural-voices` + `silero` feature, `tts.downloadVoices` `licenseAccepted` + `human_only`, D8 resample, spectrogram alap. `audio.cpp`, Voice Design, klónozás, kotta, LV2/CLAP nem M1.

## Döntés – U8 MIDI-gazda szétválasztás

1. **Vezérlő-MIDI gazdája** változatlanul a `CONTROL-SURFACE-001` / `HW-CONTROL-SURFACES-001` E9: ALSA sequencer vezérlőfelület, Mackie/HUI (Q4), HID jog/shuttle. Crate-ek: `cfa4-surface*`, `cfa4-alsa-announce`.
2. **Zenei MIDI** (Piano Roll, Event List, kotta, hangszer-routing) új editor-réteg, javasolt név `cfa4-midi` (L2), **M4**. Nem duplikálja a vezérlőfelület-MIDI-t, és nem veszi át annak ALSA-portjait.
3. Egy MIDI-esemény vagy vezérlő (fader, transport), vagy zenei hang; a két gazda szerződése külön marad.

## Következmények

- Az editor M1 PR-je nem módosítja a `#910`–`#912` (`ai.job.approve`, AgentHost, vendored `ai-runtime-api`), `#946` (`WorkerTranscriber`), `#981` (`aiRuntime` modellek) és `#1122` (mixer/mérők színei) fájljait, kivéve a megosztott `commands.rs` `HUMAN_ONLY` lista egy soros bővítését (`tts.downloadVoices`), saját sor hozzáadásával, átrendezés nélkül (R1.10).
- `tts.downloadVoices` `human_only` felvétele a tulajdonos FINAL 1.1 / R5.12 kérése; a lista a parancsregiszterben él (ADR 0017 §8).
- A Qt GUI a `human_only` parancsot csak a saját felhasználói gesztusútján hívhatja (`engine.executeHuman` a `cfa4-cli serve` szülőfolyamatában). A vezérlőcsatorna, az MCP, a CLI és az `engine.execute` elutasítja.

## Nem része

- `audio.cpp` C ABI (D2) – AI_modules F2.
- PostgreSQL `ai.voice_*` séma – F3.
- Zenei MIDI crate – M4.
