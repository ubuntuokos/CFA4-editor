# CFA4 Shaders – repó-értékelések összefoglalója (2026-10-26 – 11-13)

**Állapot:** tervezet, jóváhagyásra (R1.14a). Jóváhagyás után változatlanul a CFA4-editor `docs/plans/` alá kerül.
**Miért:** az eredeti értékelések a régi tárolóhoz kötött artifactokban és munkajegyzetekben vannak. Ez az összefoglaló rögzíti, mit néztünk át, mi lett a döntés, és mi került be a CFA4-be. Ellenőrizve a CFA4-editor `main`-jén (`f57c0347`, 2026-12-06).
**Közös szabályok** (tulajdonosi döntések, 2026-10-26): minden effekt a menüből (Effects panel) érhető el; az AI-alapú ötletek az AI-tervbe kerülnek (`docs/gaps.md` G12), a nem-AI tételek sorban elkészülnek; idegen kódot csak GPL-3-kompatibilis licenccel, egyébként tiszta szobás újraírással.

Külön dokumentumban: [Cinema Shader Pack](CINEMA-SHADER-PACK-2026-10-26.md), [glitch-effect](GLITCH-EFFECT-REVIEW-2026-10-26.md), [datamosh](DATAMOSH-2026-11-15.md).

## 1. Áttekintés

| Forrás | Mit néztünk | Döntés | Ami bekerült a CFA4-be | AI-tétel (G12) |
|---|---|---|---|---|
| VoidXH/Cinema-Shader-Pack | 29 MPC-HC HLSL shader | licence nem GPL-kompatibilis: tiszta szobás újraírás; anaglif kimarad | S1–S5: Szemcsere, Sztereó → 2D, Sztereó parallaxis, Six-Point Pin, 4 mpv GLSL shader (`packaging/mpv-shaders/`) | – |
| github.com/topics/glitch-effect | 86 repó | saját Glitch-csomag (glitchESP, X-PostProcessing alapján), valódi datamosh saját H.264-gyel | bit crush, blocks, databend, VHS, scanline és tile jitter (CPU + WGSL), Scramble szövegeffekt, alakos Pixelate, Datamosh átmenet, Datamosh Bloom, „Clean Blocks” kapcsoló | alanyra maszkolt glitch, ütemre szinkron glitch |
| github.com/topics/visual-effects | a 20 kiemelt repó | „Creative Looks” csomag saját kóddal (noisemaker, vfx-js ötletek alapján) | Film Grain, Halftone, Dither, CRT, Oil Paint (Kuwahara), Pixel Sort | – |
| github.com/topics/explainer-videos | 26 repó | easing-, kamera- és papíreffektek saját kóddal (lumina, papercut-explainer ötletek) | easing presetek, Film Gate, Particles, Keyhole és Burn Away átmenet, olvashatósági ellenőrzés, Camera Shake, Rack Focus, Spotlight preset, Tear Away és Stamp Cut átmenet | karaoke szókiemelés (Word Highlight) |
| github.com/topics/marketing-video | 22 repó | nincs átvehető kód, csak munkafolyamat-ötletek | ütem-markerek, közösségi safe zone-ok, közösségi kimeneti csomag, Auto Reframe parancs, kiadás előtti ellenőrzés, tömeges változatok táblázatból, szöveganimátorok (`docs/marketing-tools.md`) | promó első vágás, AI-átnézés, felvételválogatás, generált B-roll, állókép-animálás |
| EffectsSDK/video-effects-sdk-web | zárt, fizetős web-SDK | semmi nem vehető át, csak ötletek | Skin Smoothing, Low Light, Auto Color/Contrast/Levels, Temporal Denoise, PiP-sarok és Split Screen presetek | portré-világítás, átlátszó/képernyő háttér, arckövető Auto Reframe, 3D avatar, SGZ low light |
| Dathinel/rodaje-transiciones | 45 CC0 átmenet-preset | csak paraméterpresetek hasznosak | átlós Slide, negatív zoomos Motion Camera, Grunge Feather | – |
| zzkt/slitscan | GPL-3.0 Racket + ffmpeg szkript | nincs átvehető algoritmus, natív újraírás | Slit Scan effekt (Video Effects ▸ Time) | – |
| mdaemon-technologies/video-effects | LGPL-2.1 böngészős háttérelmosás | a lényeg a szegmentáló modell | – | háttérelmosás/-csere (Robust Video Matting, MODNet) |
| Anil-matcha/Video-to-Audio-API | licenc nélküli, zárt felhős API | semmi nem vehető át; a háttérmodell (MMAudio) súlyai CC BY-NC | – | AI foley, parkolva (CFA4-AI_modules `docs/plans/CFA4-AI-FOLEY-MMAUDIO-2026-10-26.md`) |

## 2. Kerülendő források (mindegyik értékelésből)

- Licenc miatt: glitchGL (fizetős kettős licenc), GPL-2.0-only repók, licenc nélküli repók (csak ötletnek), noisemaker `tunnel` effektje (CC BY-NC-SA), VisionDepth3D (zárt EULA), Remotion (fizetős céges licenc), jeffs_math_explainer_videos (licenc-kiegészítés).
- Biztonság miatt (valószínű kártevő-csali): blimpish-appendicitis915/GESTURE-FX, Vyond-Opti-Community repók, Westleighinauspicious5506/agent-skill-remotion-motion-graphics, creekperfumerhike/VideoScribe-Pro.

## 3. Állapot

Mindegyik értékelés nem-AI tétele bent van a `main`-ben, és a menüből elérhető (`crates/project/src/effect.rs`: `every_effect_is_in_a_folder_the_effects_panel_shows`). Nyitott csak az AI-terv (G12) és a halasztott fizikai teszt (DM4, `docs/development/deferred-physical-tests.md`).

## Jóváhagyásra

- Megfelel-e így, és kerülhet-e változatlanul a CFA4-editor `docs/plans/SHADERS-REPO-REVIEWS-2026-12-06.md` alá?
