# ADR 0022 – Belső mintavételi út (D8 / U7)

**Dátum:** 2026-12-22 · **Állapot:** ELFOGADVA a `CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1 D8 + U7 döntésével (István, 2026-12-22) ·
**Terv:** `CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1 D8, U7, AC-05 ·
**Érintett rész:** `cfa4-audio-dsp::resample`, `crates/engine` narráció (`tts.create` / `tts.edit`), szekvencia `sample_rate`. Ez az ADR a meglévő 44,1 / 88,2 / 96 / 176,4 kHz utakat nem szűkíti.

## Döntés

1. **Belső feldolgozás:** `32-bit float planar` (`cfa4_frame::AudioBuffer`, `cfa4-audio-dsp`).
2. **Alapértelmezett projekt-mintavétel:** `48 kHz` (`SequenceSettings::sample_rate` alapértéke).
3. **Megőrzött utak:** 44,1 / 88,2 / 96 / 176,4 kHz projektmintavétel, DSD (`CFA4-FFMPEG-9.1-001` F2h-2) és IAB (`ST2098-IAB`) változatlan. Export: választható 16/24/32-bit WAV, FLAC, Opus, AAC – M1 nem szűkíti.
4. **TTS kimenet:** a `cfa4-tts` motor továbbra is mono 24 kHz `f32`. A mixer elé, a WAV megírása előtt a narráció a **szekvencia mintavételi frekvenciájára** konvertálódik a meglévő `cfa4_audio_dsp::resample::StreamResampler` úttal (`resample_planar`). A beszédidő `Tick`-ben marad (R5.10); a mintaszám a célráta szerint változik.
5. **Azonos ráta:** ha a TTS ráta már egyezik a szekvenciáéval, nincs konverzió.
6. **Előnézet:** `tts.preview` a motor 24 kHz-es puffere marad; a Qt `tts.previewAudio` a kimeneti eszköz rátájára viszi, mint eddig.

## Következmények

- Új narrációs WAV a szekvencia rátáján készül (alap 48 kHz), 32-bit float mono.
- A mixer a média saját rátáját továbbra is a szekvencia rátájára olvassa; a 24 kHz-es köztes fájl nem kerül a mixerbe.
- Egységteszt: 24 kHz → 48 kHz planar út, hossz és véges minták; engine teszt: a létrehozott narráció WAV rátája a szekvencia rátája.

## Nem része

- Új resampler-algoritmus (marad a meglévő lineáris `StreamResampler`).
- DSD/IAB mintavételi változás.
