# ADR 0023 – Qt6 Audio Editing és Spectrogram panel szerződés (M1 alap)

**Dátum:** 2026-12-22 · **Állapot:** ELFOGADVA a `CFA4-AUDIO-LAYER-MASTER-PLAN-001` FINAL 1.1 M1 / F1 Qt-drótváz pontjával ·
**Terv:** mesterterv §5.1, M1, AC-02, AC-03, AC-20, AC-29 ·
**Érintett rész:** `python/cfa4_qt/panels/spectrogram.py`, `audio.spectrogram` engine-parancs, `cfa4-audio-dsp` STFT. A `#1122` mixer/mérő színfájljai érintetlenek.

## Szerződés

1. **Nem destruktív.** A spectrogram nézet csak olvas: nem ír projektfájlt, nem módosít klipet, nem indít exportot. A parancs `journal: false`.
2. **Egy DSP-forrás.** A magnitúdó a `cfa4-audio-dsp` STFT/FFT útján készül (Hann ablak, `Fft::forward`). Párhuzamos Python FFT tilos.
3. **Adatút.** Qt → `cfa4-cli serve` → `audio.spectrogram` → aktív szekvencia mixere (`mix_sequence`) a lejátszófej körüli korlátos ablakban, planar `f32`, szekvencia mintavétel. AI-modell nem kell (AC-03).
4. **Korlátok (ellenséges bemenet, R2.4):** FFT méret 256…2048, kettőhatvány; hop 64…FFT; legfeljebb 128 időkeret; legfeljebb 2 s mix egy hívásban. Hibás paraméter `Result` hiba, nincs pánik.
5. **Qt6 panel.** `Window ▸ Spectrogram`, PySide6, automation id-k (`spectrogram.refresh`, `spectrogram.view`, `spectrogram.status`). A panel nem kérdez Qt Multimedia eszközt; a PipeWire guard (`python/cfa4_qt/audio_backend.py`) változatlan.
6. **Lokalizáció.** Minden új felületi szöveg az `i18n/<nyelv>.tsv` katalógusokba kerül, 35 nyelvkód / 32 teljes katalógus (R5.8).
7. **M1 mélység.** Állókép a mixről a Refresh gombra. Valós idejű görgetés, sávonkénti spectrogram és szerkesztőeszközök M3.

## Következmények

- Új engine-parancs: `audio.spectrogram {seconds?, fftSize?, hop?}`.
- A mixer, az automation és a mérők érintetlenek.
- A panel zárt alapállapotban a Window menüből nyitható, a többi M1 panellel azonos dokkolással.
