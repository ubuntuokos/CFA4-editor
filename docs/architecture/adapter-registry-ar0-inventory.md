# CFA4-TECH-ADAPTATION-MASTER-001 — F0 / AR-0: belső adapterleltár és licencmátrix

**Dátum:** 2026-12-22 (leltár); igazítva 2026-12-27 a jóváhagyott `CFA4-TECH-ADAPTATION-MASTER-001` 1.3 és `CFA4-ADAPTER-REGISTRY-001` 1.1 szerint  
**Alap:** `ubuntuokos/CFA4-editor` `main` @ `bd67a4a6e06dc01437e04635db0cdd93a6cc1573` (eredeti leltár); a `crates/adapters` azóta a `main`-en van  
**Módszer:** csak olvasás (fájlrendszer, `Cargo.toml`, `Cargo.lock`, forrás, `docs/`). Fordítás, `cargo build` / `check` / `test` és `cargo deny` ebben a körben nem futott.  
**Terv:** `CFA4-TECH-ADAPTATION-MASTER-001` 1.3 (4., 9., 10. és 12. fejezet) és `CFA4-ADAPTER-REGISTRY-001` 1.1. A kanonikus tervhely az `ubuntuokos/CFA4-Plans` tároló. Ez a leltár a belső backendeket írja le, és szétválasztja az Adapter Registry (render- és médiabackendek) valamint az AI-nyilvántartások (`ai.runtime_provider`, `cfa4-ai-model-registry`) hatókörét.  
**Séma:** a tervezett render- és médiaazonosítók a `cfa4.adapter/v1` konvenciót követik (`cfa4.<terület>.<név>`). Az Adapter Registry **nem** az AI-runtime-ok nyilvántartása.

Hatókörön kívül, a terv szerint: Unsloth és más külső projektek integrációja; az OxiMedia nem renderelőmotor-jelölt (`docs/excluded-technologies.md` EX-049). A `crates/metrics` CIEDE2000/SSIM átírása Apache-2.0 eredetű, nyilvántartott (`docs/licensing.md` §5); ez nem média-backend.

---

## 0. Darabszámok

| Csoport | Darab | Megjegyzés |
|---|---:|---|
| `crates/route` katalógussor (`catalog::CATALOG`) | 25 | 22 egyedi backend-azonosító; 16 `Implemented`, 9 `Planned` |
| Natív kodek-, konténer- és felirat-crate a lenti 1.3 táblában | 99 | a `crates/` alatti formátum-crate-ek; a hub `crates/codecs` külön |
| `workers/` könyvtár | 3 | `usd-import`, `usd-probe`, `vdb` |
| További külön folyamatú végrehajtó a repóban | 10 | 2.2 tábla |
| Magréteg-útvonal a feladat listáján | 11 | mind létezik; `crates/adapters` a leltár után bekerült, L1 |
| Modellkatalógus / letöltési rekord | 6 | Whisper tiny/base/small, Silero VAD, Kokoro-82M, YuNet |
| `Cargo.lock` `[[package]]` | 1037 | workspace + külső; a 2026-10-25-i SBOM 473 külső csomagot rögzített, azóta a lock nőtt |
| Workspace crate + app | 190 + 5 | `crates/*`, `apps/*` |

---

## 1. Belső backendek és médiaútvonalak

### 1.1 Választás

A saját Rust-motor az elsődleges út. A kiegészítő háttereket a hívó nem közvetlenül éri el: a `crates/route` (`cfa4-route`, L1) választ, a `crates/route/routing.toml` sorrendje, a `/sys` eszközfelmérés és a felhasználói `~/.config/cfa4/routing.toml` alapján (ADR 0004, ADR 0005). Alapsorrend a kodekcsaládokban: saját hardveres és szoftveres út → FFmpeg 9 → GStreamer.

Tényleges `Router::register` hívások a `main`-en:

| Hely | Mit regisztrál |
|---|---|
| `crates/platform/src/routes.rs` | `nvdec`, `vaapi` (dekód), `nvenc`, `software`, `wgpu`, `cpu-compositor` |
| `crates/engine/src/media_route.rs` | `media.fallback`: `software`, majd a bekapcsolt `ffmpeg` / `gstreamer` |
| `crates/ffmpeg/src/route.rs` | `ffmpeg` és `ffmpeg-amf` route-backend; a kódolási feladatot a backend ma elutasítja |
| `apps/cfa4-cli/src/settings_cmd.rs` | a katalógus `Implemented` soraihoz megjelenítési stub (`Listed`) |

A `crates/media` fallback-lánca (`register_fallback`) az FFmpeg-et a GStreamer elé teszi. A saját motor minden fájlt elsőként nyit.

### 1.2 `routing.toml` / `CATALOG` — tervezett `adapter_id`

Képességjelölés: D = dekód, E = kódolás, R = render/megjelenítés, A = hang/MI, C = számítás.

Az Adapter Registry a **render- és médiabackendek** nyilvántartása. Az `ai` család sorai **nem** Adapter Registry `adapter_id`-k: az AI-runtime-ok az `ai.runtime_provider` táblában, a modell- és AI-workermanifestek a `cfa4-ai-model-registry`-ben vannak. Egy `ai_worker` sor az Adapter Registryben szükség esetén csak olvasható, származtatott leíró.

Kanonikus képességazonosító az SDK `capability.id` (például `AU-010` beszédgenerálás, `AU-035` beszédfelismerés). A pontozott nevek álnevek. A `video.decode.h264` és a `video.decode.hevc` átmeneti álnév marad; ez a leltár nem talál ki hozzájuk SDK-azonosítót.

| Család | Backend id | Érettség | Otthon | Képesség | Nyilvántartás | Tervezett azonosító | `kind` |
|---|---|---|---|---|---|---|
| display | `wgpu` | Implemented | `crates/gpu` | R: WGSL kompozit, effekt, LUT, maszk, átmenet | Adapter Registry | `cfa4.render.wgpu` | `in_process` |
| display | `cpu-compositor` | Implemented | `crates/render` | R: CPU referencia-kompozitor | Adapter Registry | `cfa4.render.cpu-compositor` | `in_process` |
| codec_decode | `nvdec` | Implemented | `crates/platform/src/nvdec` | D: H.264, HEVC Main/Main 10; NVIDIA | Adapter Registry | `cfa4.decode.nvdec` | `in_process` |
| codec_decode | `vaapi` | Implemented | `crates/platform/src/vaapi` | D: H.264, HEVC; AMD/Intel/nouveau | Adapter Registry | `cfa4.decode.vaapi` | `in_process` |
| codec_decode | `software` | Implemented | `crates/codecs` | D: saját Rust dekóderek | Adapter Registry | `cfa4.decode.software` | `in_process` |
| codec_decode | `ffmpeg-amf` | Implemented | `crates/ffmpeg/src/amf.rs` | D: H.264, HEVC, AV1, VP9 AMF-fel; AMD | Adapter Registry | `cfa4.decode.ffmpeg-amf` | `system_library` |
| codec_decode | `vvdec` | Implemented | `crates/codecs` + `packaging/vvc-decode` | D: H.266/VVC külön folyamat | Adapter Registry | `cfa4.decode.vvdec` | `native_worker` |
| codec_decode | `ffmpeg` | Implemented | `crates/ffmpeg` | D: amit a motor nem nyit | Adapter Registry | `cfa4.decode.ffmpeg` | `system_library` |
| codec_decode | `gstreamer` | Implemented | `crates/gstreamer` | D/probe: amit a motor és az FFmpeg sem nyit | Adapter Registry | `cfa4.decode.gstreamer` | `system_library` |
| codec_decode | `gstreamer-vulkan-video` | Planned | `crates/gstreamer` | D: Vulkan Video | Adapter Registry | `cfa4.decode.gstreamer-vulkan-video` | `system_library` |
| codec_encode | `nvenc` | Implemented | `crates/platform/src/nvenc` | E: H.264, HEVC; NVIDIA | Adapter Registry | `cfa4.encode.nvenc` | `in_process` |
| codec_encode | `vaapi` | Planned | `crates/platform/src/vaapi` | E: még nincs | Adapter Registry | `cfa4.encode.vaapi` | `in_process` |
| codec_encode | `software` | Implemented | `crates/h264enc`, `prores`, `dnx`, `apv` | E: beépített kódolók | Adapter Registry | `cfa4.encode.software` | `in_process` |
| codec_encode | `ffmpeg` | Planned | ADR 0005 | E: a route ma elutasítja | Adapter Registry | `cfa4.encode.ffmpeg` | `system_library` |
| codec_encode | `ffmpeg-libvvenc` | Planned | ADR 0013 | E: VVC, restricted extras | Adapter Registry | `cfa4.encode.ffmpeg-libvvenc` | `system_library` |
| codec_encode | `gstreamer-va` | Planned | `crates/gstreamer` | E: VA kódolók | Adapter Registry | `cfa4.encode.gstreamer-va` | `system_library` |
| ai | `candle-cpu` | Implemented | `crates/speech`, `crates/tts` | A: Whisper (`AU-035`) és Kokoro (`AU-010`), candle CPU | `ai.runtime_provider` / `cfa4-ai-model-registry` | nem Adapter Registry bejegyzés | — |
| ai | `openvino-npu` | Planned | `crates/platform` | A | `ai.runtime_provider` | nem Adapter Registry bejegyzés | — |
| ai | `burn-cuda` | Planned | `crates/speech`, `crates/tts` | A | `ai.runtime_provider` | nem Adapter Registry bejegyzés | — |
| ai | `burn-rocm` | Planned | `crates/speech`, `crates/tts` | A | `ai.runtime_provider` | nem Adapter Registry bejegyzés | — |
| ai | `migraphx` | Planned | `CFA4-AI_modules` (külön tároló) | A | `ai.runtime_provider` / `cfa4-ai-model-registry` | csak olvasható `ai_worker` leíró, ha kell | `ai_worker` |
| ai | `pytorch-rocm` | Planned | `CFA4-AI_modules` | A | `ai.runtime_provider` / `cfa4-ai-model-registry` | csak olvasható `ai_worker` leíró, ha kell | `ai_worker` |
| ai | `burn-vulkan` | Planned | `crates/speech`, `crates/tts` | A | `ai.runtime_provider` | nem Adapter Registry bejegyzés | — |
| compute | `cpu` | Implemented | `crates/engine`, `crates/audio-dsp` | C | Adapter Registry | `cfa4.compute.cpu` | `in_process` |
| compute | `wgpu-compute` | Planned | `crates/gpu` | C | Adapter Registry | `cfa4.compute.wgpu` | `in_process` |

Feladatsorok a szállított táblában: `ai.speech.whisper`, `qc.crosscheck` (csak `ffmpeg`), `video.decode.vvc` (`vvdec`, majd `ffmpeg`), `video.encode.vvc` (`ffmpeg-libvvenc`). A `media.fallback` feladat a motorban van (`FALLBACK_TASK`), a szállított `routing.toml`-ban nincs külön sor.

### 1.3 GPU, FFmpeg, GStreamer

| Elem | Útvonal | Rögzített verzió | Képesség ma |
|---|---|---|---|
| wgpu + WGSL | `crates/gpu` (`composite.wgsl`, `fx.wgsl`, `lut.wgsl`, `mask.wgsl`, `objmask.wgsl`, `transition.wgsl`, `unpack8.wgsl`, `unpack16.wgsl`) | `wgpu` 30.0.2 (`Cargo.lock`); `crates/gpu/Cargo.toml`: `wgpu = "30"` | GPU kompozit és export (`export_renderer.rs`); Vulkan |
| CPU oracle | `crates/render` | workspace 0.10.0 | referencia-render, effektek, átmenetek |
| FFmpeg háttér | `crates/ffmpeg`, feature `ffmpeg` alapból ki | a rögzített CFA4 FFmpeg (`packaging/ffmpeg-version.env`: `CFA4_FFMPEG_VERSION`, `CFA4_FFMPEG_MIN_VERSION`, prebuilt tag) | probe, discover, natív bitmélységű dekód; kódolás a route-ban még nincs |
| FFmpeg kötés | `vendor/ffmpeg-bindings/{rsmedia,rsmpeg,rusty_ffmpeg}` | rsmedia 0.7.1, rsmpeg/rusty_ffmpeg 0.18.1 (a kötés a rögzített FFmpeg ABI-jához készült) | dinamikus link a GPL-3 FFmpeg-hez |
| GStreamer háttér | `crates/gstreamer`, feature `gstreamer` alapból ki | gstreamer-rs 0.25.4 / 0.25.2 | probe és discover; a megnyitás a feature-rel; VA/Vulkan elemek a katalógusban tervezettek |
| AMF fejlécek | `packaging/ffmpeg-version.env` | AMF v1.5.3, commit `57ee0cfb…` | csak fejléc, MIT; a runtime a felhasználó AMD driveréből jön |

### 1.4 Natív kodek-, konténer- és felirat-crate-ek

Mind a 99 crate létezik a `crates/` alatt. A workspace alaplicence `GPL-3.0-or-later`. Ahol a `Cargo.toml` összetett SPDX-et ad, a portolt rész licence is szerepel; ezek a `docs/licensing.md` §5 nyilvántartásában vannak, és a GPL-3 kapun `compatible`.

Képesség: D dekód, E kódolás, X demux/mux vagy dokumentum, P csak parser (képdekód külön folyamat).

| Crate | Képesség | SPDX (`Cargo.toml`) | Tervezett `adapter_id` |
|---|---|---|---|
| `crates/isobmff` | X demux+mux | GPL-3.0-or-later | `cfa4.container.isobmff` |
| `crates/matroska` | X demux+mux | GPL-3.0-or-later | `cfa4.container.matroska` |
| `crates/mxf` | X demux+mux | GPL-3.0-or-later | `cfa4.container.mxf` |
| `crates/cfb` | X olvas+ír | GPL-3.0-or-later | `cfa4.container.cfb` |
| `crates/mpegts` | X demux+mux | GPL-3.0-or-later | `cfa4.container.mpegts` |
| `crates/st2110` | X RTP/SDP formátum, socket nélkül | GPL-3.0-or-later | `cfa4.container.st2110` |
| `crates/ogg` | X demux | GPL-3.0-or-later | `cfa4.container.ogg` |
| `crates/avi` | X demux | GPL-3.0-or-later | `cfa4.container.avi` |
| `crates/heif` | X olvas | GPL-3.0-or-later | `cfa4.container.heif` |
| `crates/dcp` | X dokumentum | GPL-3.0-or-later | `cfa4.document.dcp` |
| `crates/dvd` | X authoring | GPL-3.0-or-later | `cfa4.container.dvd` |
| `crates/bluray` | X authoring, AACS nélkül | GPL-3.0-or-later | `cfa4.container.bluray` |
| `crates/h264` | D | GPL-3.0-or-later | `cfa4.codec.h264` |
| `crates/h264enc` | E | GPL-3.0-or-later | `cfa4.codec.h264enc` |
| `crates/hevc` | D | GPL-3.0-or-later | `cfa4.codec.hevc` |
| `crates/vp8` | D | GPL-3.0-or-later | `cfa4.codec.vp8` |
| `crates/vp9` | D+E | GPL-3.0-or-later | `cfa4.codec.vp9` |
| `crates/av1` | D | GPL-3.0-or-later | `cfa4.codec.av1` |
| `crates/av2` | P; dekód: `packaging/av2-decode` | GPL-3.0-or-later | `cfa4.codec.av2-parse` |
| `crates/vvc` | P; dekód: VVdeC | GPL-3.0-or-later | `cfa4.codec.vvc-parse` |
| `crates/mpeg2v` | D+E | GPL-3.0-or-later | `cfa4.codec.mpeg2v` |
| `crates/dv` | D+E | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.dv` |
| `crates/lcevc` | D | GPL-3.0-or-later AND BSD-3-Clause-Clear | `cfa4.codec.lcevc` |
| `crates/prores` | D+E | GPL-3.0-or-later | `cfa4.codec.prores` |
| `crates/dnx` | D+E | GPL-3.0-or-later | `cfa4.codec.dnx` |
| `crates/apv` | D+E | GPL-3.0-or-later | `cfa4.codec.apv` |
| `crates/dng` | D | GPL-3.0-or-later | `cfa4.codec.dng` |
| `crates/cineform` | D+E | GPL-3.0-or-later | `cfa4.codec.cineform` |
| `crates/hap` | D | GPL-3.0-or-later | `cfa4.codec.hap` |
| `crates/dirac` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.dirac` |
| `crates/ffv1` | D | GPL-3.0-or-later | `cfa4.codec.ffv1` |
| `crates/huffyuv` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.huffyuv` |
| `crates/msvideo` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.msvideo` |
| `crates/bink` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.bink` |
| `crates/lagarith` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.lagarith` |
| `crates/utvideo` | D | GPL-3.0-or-later | `cfa4.codec.utvideo` |
| `crates/magicyuv` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.magicyuv` |
| `crates/realvideo` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.realvideo` |
| `crates/realmedia` | X demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.container.realmedia` |
| `crates/svq1` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.svq1` |
| `crates/svq3` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.svq3` |
| `crates/cinepak` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.cinepak` |
| `crates/msmpeg4` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.msmpeg4` |
| `crates/indeo` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.indeo` |
| `crates/indeo3` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.indeo3` |
| `crates/indeo45` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.indeo45` |
| `crates/flic` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.flic` |
| `crates/thp` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.thp` |
| `crates/mobiclip` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.mobiclip` |
| `crates/theora` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.theora` |
| `crates/canopus` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.canopus` |
| `crates/sstp` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.sstp` |
| `crates/cavs` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.cavs` |
| `crates/avs2` | D | GPL-3.0-or-later | `cfa4.codec.avs2` |
| `crates/avs3` | D | GPL-3.0-or-later | `cfa4.codec.avs3` |
| `crates/evc` | D | GPL-3.0-or-later AND BSD-3-Clause | `cfa4.codec.evc` |
| `crates/jxl` | D | GPL-3.0-or-later AND (MIT OR Apache-2.0) | `cfa4.codec.jxl` |
| `crates/j2k` | D+E | GPL-3.0-or-later | `cfa4.codec.j2k` |
| `crates/amv` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.amv` |
| `crates/roq` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.roq` |
| `crates/mve` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.mve` |
| `crates/smacker` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.smacker` |
| `crates/aac` | D+E | GPL-3.0-or-later | `cfa4.codec.aac` |
| `crates/ac3` | D | GPL-3.0-or-later | `cfa4.codec.ac3` |
| `crates/dts` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.dts` |
| `crates/auro` | D | GPL-3.0-or-later AND Apache-2.0 | `cfa4.codec.auro` |
| `crates/truehd` | D | GPL-3.0-or-later AND Apache-2.0 | `cfa4.codec.truehd` |
| `crates/iab` | D + renderer + writer | GPL-3.0-or-later | `cfa4.codec.iab` |
| `crates/mpa` | D | GPL-3.0-or-later | `cfa4.codec.mpa` |
| `crates/opus` | D+E | GPL-3.0-or-later | `cfa4.codec.opus` |
| `crates/flac` | E | GPL-3.0-or-later | `cfa4.codec.flac` |
| `crates/speex` | D | GPL-3.0-or-later | `cfa4.codec.speex` |
| `crates/adpcm` | D | GPL-3.0-or-later | `cfa4.codec.adpcm` |
| `crates/amr` | D | GPL-3.0-or-later | `cfa4.codec.amr` |
| `crates/g729` | D | GPL-3.0-or-later | `cfa4.codec.g729` |
| `crates/mace` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.mace` |
| `crates/truespeech` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.truespeech` |
| `crates/ilbc` | D | GPL-3.0-or-later AND BSD-3-Clause | `cfa4.codec.ilbc` |
| `crates/qcelp` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.qcelp` |
| `crates/tta` | D | GPL-3.0-or-later AND LGPL-3.0-only | `cfa4.codec.tta` |
| `crates/twinvq` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.twinvq` |
| `crates/yamaha-oki` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.yamaha-oki` |
| `crates/nstream` | D + demux | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.nstream` |
| `crates/adx` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.adx` |
| `crates/hca` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.hca` |
| `crates/shorten` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.shorten` |
| `crates/tak` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.tak` |
| `crates/musepack` | D | GPL-3.0-or-later AND BSD-3-Clause | `cfa4.codec.musepack` |
| `crates/acm` | D | GPL-3.0-or-later AND ISC AND LGPL-2.1-or-later | `cfa4.codec.acm` |
| `crates/ape` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.ape` |
| `crates/wavpack` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.wavpack` |
| `crates/qdmc` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.qdmc` |
| `crates/qdm2` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.qdm2` |
| `crates/realaudio` | D | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.realaudio` |
| `crates/dsd` | D + DSF írás | GPL-3.0-or-later | `cfa4.codec.dsd` |
| `crates/atracenc` | E | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.atracenc` |
| `crates/dvbsub` | D felirat | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.dvbsub` |
| `crates/vobsub` | D felirat | GPL-3.0-or-later AND LGPL-2.1-or-later | `cfa4.codec.vobsub` |
| `crates/pgs` | D felirat | GPL-3.0-or-later | `cfa4.codec.pgs` |

Hub és kapcsolódó média-crate-ek, nem külön route-backendek: `crates/codecs` (L2 dekóder-regiszter), `crates/media` (L1 `MediaSource` + fallback), `crates/export` (L3), `crates/media-ops` (L5, allow-listázott ffmpeg-skill, külön Python folyamat), `crates/obs` + `apps/cfa4-studio-host` (élő stúdió), `crates/capture` (HAL, provider nélkül), `crates/platform` (L5 FFI).

A `docs/architecture.md` §1 összefoglaló L0-sora rövidebb, mint a tényleges `crates/` lista (például `vp8`, `flac`, `j2k`, `avi` a rövid sorban nincs). A leltár a fájlrendszert követi.

---

## 2. Izolált workerek és külön folyamatok

### 2.1 `workers/`

Mindhárom C++ worker. A CFA4-kód `GPL-3.0-or-later`. IPC: **egy parancs folyamatonként**, argv, **egyetlen JSON objektum a stdout-on**; hiba: `{"error":"..."}` és kilépési kód 2. Ez **nem** `cfa4-ai-protocol`: nincs handshake, heartbeat, cancel-üzenet, `shm` puffer, JSON-lines munkamenet. A támogatott worker-protokoll tartomány **1–5**; a jelenlegi SDK-protokoll az **5**. A `cfa4-ai-protocol` crate a `CFA4-editor` egyetlen `Cargo.toml`-jában sem függőség.

| Worker | Host crate | Indító | Külső könyvtár | Tervezett `adapter_id` | Protokoll 1–5 |
|---|---|---|---|---|---|
| `workers/usd-probe` (`cfa4-usd-probe`) | `crates/usd-probe` | `cfa4-usd-probe-launch` | OpenUSD 26.11.1, TOST-1.0 | `cfa4.worker.usd-probe` | még nem beszéli |
| `workers/usd-import` (`cfa4-usd-import`) | `crates/usd-import` | ugyanaz a probe-launcher | OpenUSD 26.11.1, TOST-1.0 | `cfa4.worker.usd-import` | még nem beszéli |
| `workers/vdb` (`cfa4-vdb-worker`) | `crates/vdb` | `cfa4-vdb-launch` | rendszer OpenVDB | `cfa4.worker.vdb` | még nem beszéli; a tile I/O `CFXTILE1` mellékfájl |

Pin: `packaging/usd-version.env` (commit `96c1989167d2aaab5bd34627f32a321a6b79866b`, forrás SHA-256 `6577d11b…`). A workerek opcionálisak, a cargo/CI nem fordítja őket.

### 2.2 További külön folyamatok

| Végrehajtó | Útvonal | IPC | Nyilvántartás | Tervezett azonosító | Protokoll 1–5 |
|---|---|---|---|---|---|
| VVdeC segéd | `packaging/vvc-decode/cfa4-vvc-decode.c` | frame protocol v1, hello `CFA4VVCD` | Adapter Registry | `cfa4.decode.vvdec` | nem |
| AV2 segéd | `packaging/av2-decode/cfa4-av2-decode.c` | frame protocol v1, hello `CFA4AV2D` | Adapter Registry | `cfa4.decode.av2` | nem |
| RAW adapter | `crates/rawadapter` | keretezett stdin/stdout, protokoll v1 | Adapter Registry | `cfa4.raw.adapter` | nem |
| REDline | `crates/redline` | külső CLI, fájlok | Adapter Registry | `cfa4.raw.redline` | nem |
| DCP-o-matic | `crates/dcpomatic` | argv, `/usr/lib/cfa4/dcpomatic/` | Adapter Registry | `cfa4.dcp.dcpomatic` | nem |
| dcp_inspect | `crates/dcp-inspect` | külön Ruby folyamat, rögzített commit | Adapter Registry | `cfa4.dcp.inspect` | nem |
| Stúdió-gazda | `apps/cfa4-studio-host` | JSON lines + `cfa4-io-core` gyűrű | Adapter Registry | `cfa4.studio.host` | nem |
| Letöltő | `apps/cfa4-fetch` | egy JSON kérés, JSON lines esemény | Adapter Registry | `cfa4.fetch.downloader` | nem |
| Media-ops | `crates/media-ops` | launcher + python3 skill | Adapter Registry | `cfa4.media-ops.ffmpeg-skill` | nem |
| MI-szolgáltatás híd | `crates/engine/src/ai_runtime.rs` | loopback HTTP + token; a bináris a `CFA4-AI_modules`-ban van | `ai.runtime_provider` / `cfa4-ai-model-registry` | nem Adapter Registry bejegyzés | a híd nem worker-protokoll |

A `crates/adapters` a leltár után a `main`-re került. Nincs a lemezen: `cfa4-io-host` / DeckLink host. A `cfa4-media-host` a B4 csomagban készült el; a `crates/sandbox` `ProcessKind::MediaHost` profilja él.

`cfa4-ai-protocol` megfelelés ebben a tárolóban: **egyetlen worker sem beszéli** a 1–5 tartományt. A jelenlegi SDK-protokoll az 5. A protokoll a `CFA4-sdk` tárolóé.

---

## 3. Magrétegek kapcsolódási pontjai

Minden alábbi útvonal a `main` fájlrendszerén megvan.

| Útvonal | Crate | Réteg | Kapcsolódási pont |
|---|---|---|---|
| `crates/mi` | `cfa4-mi` | L2 | `MediaIndex`, `ContentHash`, `TimeAnchor`, `Provenance`; a `mi` séma a `crates/store`-ban |
| `crates/tasks` | `cfa4-tasks` | L2 | `Queue`, `Manager`, `budget`, `gpumem`, `journal`, `schedule`; store a `TaskBackend` |
| `crates/sandbox` | `cfa4-sandbox` | L1 | `ProcessKind`, `Profile`, `apply()`, `probe()`; launcherek és `cfa4-fetch` |
| `crates/audit` | `cfa4-audit` | L1 | `canonical_bytes`, `event_hash`; nincs adatbázis (EF-R1 hátravan) |
| `crates/approval` | `cfa4-approval` | L2 | `ApprovalLedger`, `Approved`, `TimelineAdapter`; E1 `plan.prepare/commit` még nincs |
| `crates/surface` | `cfa4-surface` | L5 | MIDI/HID I/O; `cfa4-cli serve` `surface.*` |
| `crates/surface-adapters` | `cfa4-surface-adapters` | L5 | `cfa4-surface-adapter` JSON-lines; `cfa4-cli surfaces --adapter` |
| `crates/surface-catalog` | `cfa4-surface-catalog` | L1 | TOML eszközkatalógus, nincs eszköz-I/O |
| `crates/surface-model` | `cfa4-surface-model` | L1 | `SurfaceEvent`, MIDI, gesture típusok |
| `crates/store` | `cfa4-store` | L5 | `Store::connect`, `tasks`, `mi_*`, outbox; PostgreSQL kliens |
| `crates/engine/src/ai_runtime.rs` | `cfa4-engine` | L4 | `aiRuntime.status` / `start` / `stop`; `confirmExpert`; `CFA4_AI_SERVICE` |

`crates/adapters`: **van** (`cfa4-adapters`, L1) az AR-1/AR-2 alapcsomaggal. A route-, store- és Qt-bekötés AR-3…AR-5. Az AI-runtime-ok továbbra sem ennek a crate-nek a nyilvántartása.

---

## 4. Modellek és manifestek

R4.7: a CFA4 alkalmazást terjeszt, modellt nem. A `git ls-files` szerint a repóban **nincs** `.onnx`, `.safetensors`, `.gguf`, `.pt`, `.pth`, `.ckpt`. A hat `crates/codecs/tests/data/theora/*.bin` kodek-tesztadat, nem modellsúly.

| Katalógus | Fájl | Letöltő | Tárolás | Súly a csomagban |
|---|---|---|---|---|
| Whisper tiny / base / small | `crates/speech/src/models.rs` | `cfa4-fetch`, licenc-elfogadás után | `<data>/models/<id>/` | nincs |
| Silero VAD | `crates/speech/src/vad/silero.rs` | ugyanígy, feature `silero` | modellek könyvtára | nincs |
| Kokoro-82M + hangcsomagok | `crates/tts/src/catalog.rs` | `cfa4-fetch` | `<data>/models/kokoro-82m/` | nincs |
| YuNet | `crates/face/src/lib.rs` `MODEL` | `face.downloadModel` | `<models>/yunet/` | nincs |
| Letöltő folyamat | `apps/cfa4-fetch`, `crates/fetch-client` | HTTPS, SHA-256, sandbox `fetch` | — | a folyamat igen, a súly nem |

`ATTRIBUTION.md` „Downloaded at runtime” szakasza ma csak a Whisper súlyokat sorolja. A Kokoro, a Silero és a YuNet a crate-katalógusban licenccel szerepel, a központi attribúciós táblában nem. Ez dokumentációs hiány, nem becsomagolt súly.

A Model Manager kanonikus terve a `CFA4-AI_modules` tárolóban van; ebben a leltárban csak az editor oldali katalógusok szerepelnek.

---

## 5. SPDX licencmátrix (`GPL-3.0-or-later` kapu)

Állapot: `compatible` = a rögzített licenc a `docs/licensing.md` és a `deny.toml` szerint GPL-3-mal összefér; `pending_review` = a licenc ismert, de a bizonyíték hiányos vagy a dokumentum eltér; `incompatible` = nem használható.

A workspace 190 crate-je közül a többség `license.workspace = true`. Összetett SPDX: 46× `AND LGPL-2.1-or-later`, és a 1.4 tábla további AND-sorai. Egyik workspace-crate licence sem AGPL, GPL-2.0-only vagy ismeretlen.

| Komponens | Rögzített verzió | SPDX | GPL-3 állapot | Bizonyíték / megjegyzés |
|---|---|---|---|---|
| CFA4 workspace (alap) | 0.10.0 | GPL-3.0-or-later | compatible | `Cargo.toml` `[workspace.package]` |
| Összetett licencű kodek-crate-ek | 0.10.0 | lásd 1.4 | compatible | LGPL/BSD/MIT/Apache/ISC ágak; `docs/licensing.md` §5 |
| `wgpu` | 30.0.2 | MIT OR Apache-2.0 | compatible | lock verzió; a 2026-10-25-i leltár a 30.0.1-et így rögzítette; a 30.0.2 SPDX-ét ez a kör nem olvasta újra crates.io-ról |
| `gstreamer` kötés | 0.25.4 | MIT OR Apache-2.0 | compatible | `crates/gstreamer/Cargo.toml` megjegyzés; inventory JSON |
| Rendszer-GStreamer | Ubuntu csomag | LGPL-2.1-or-later | compatible | ADR 0002, ADR 0005; dinamikus, nem csomagolt |
| CFA4 FFmpeg build | `packaging/ffmpeg-version.env` (`CFA4_FFMPEG_PREBUILT_TAG`) | GPL-3.0-or-later | compatible | `docs/ffmpeg.md`; nincs nonfree, nincs x264/x265 az alapbuildben |
| `rsmedia` / `rsmpeg` / `rusty_ffmpeg` | 0.7.1 / 0.18.1 | MIT OR Apache-2.0; MIT; MIT | compatible | `vendor/ffmpeg-bindings/*/Cargo.toml` |
| `candle-core`, `candle-nn` | 0.11.1 | MIT OR Apache-2.0 | compatible | lock; a régi inventory 0.9.2-t ugyanígy jelölte |
| `tract-onnx` | 0.23.11 | MIT OR Apache-2.0 | compatible | `crates/speech/Cargo.toml`, `crates/face/Cargo.toml` |
| `ureq` / `rustls` | 3.6.0 / 0.23.49 | MIT OR Apache-2.0; Apache-2.0 OR ISC OR MIT | compatible | lock; `apps/cfa4-fetch` |
| `tokio-postgres` | 0.7.19 | MIT OR Apache-2.0 | compatible | `crates/store` |
| PostgreSQL szerver | rendszer | PostgreSQL License | compatible | `crates/store/src/lib.rs`; kliens, nem linkelt szerverkód |
| `self_cell` | 1.3.0 | Apache-2.0 OR GPL-2.0-only | compatible | az Apache-2.0 ág választandó; GPL-2.0-only ág nem (`docs/audit/F1-01-SBOM-2026-10-25.md`) |
| PySide6 / Qt 6 | `>=6.10,<7` | LGPL-3.0 | compatible | `docs/licensing.md` §6, `pyproject.toml` |
| OpenUSD | 26.11.1 | TOST-1.0 | compatible | SB-G7 döntés, `docs/plans/CFA4-OPENUSD-SOURCEBUILD-001-S6-ZAROJELENTES.md`; külön folyamat; védjegyszakasz feltételekkel |
| oneTBB (USD mag) | 2021.12.0 | Apache-2.0 | compatible | `packaging/usd-version.env` |
| OpenVDB worker README | — | Apache-2.0 (szöveg) | pending_review | `workers/vdb/README.md` és `crates/vdb` Apache-2.0-t ír; a DNEG-terv MÓD-5 szerint az Ubuntu 26.04 `libopenvdb` 10.0.1 upstreamje **MPL-2.0**. Mindkettő GPL-3-kompatibilis; a ténylegesen linkelt csomag SPDX-ét ez a kör nem olvasta a 26.04 `copyright` fájlból |
| VVdeC | v3.2.1, `cb1a3ef` | BSD-3-Clause-Clear | compatible | `packaging/vvc-decode/vvdec.json`; restricted extras |
| DCP-o-matic csomag | 2.18.51 | GPL-2.0-or-later (és a §3 tábla többi sora) | compatible | `docs/licensing.md` §3; csak `.deb`, külön folyamat |
| libobs | 33.0.1 | GPL-2.0-or-later | compatible | `docs/licensing.md` §5; `cfa4-studio-host` |
| dcp_inspect | rögzített commit | GPL-3.0-or-later | compatible | `crates/dcp-inspect/README.md` |
| Whisper súly | HF revíziók a katalógusban | MIT; HF konverzió Apache-2.0 | compatible | `crates/speech/src/models.rs`; nincs a repóban |
| Silero VAD | v6.2.3 ONNX | MIT | compatible | `crates/speech/src/vad/silero.rs` |
| YuNet | `dca340aa…` | BSD-3-Clause | compatible | `crates/face/src/lib.rs` |
| Kokoro-82M | `f3ff3571…` | Apache-2.0 (modellkártya) | pending_review | `crates/tts/src/catalog.rs`: a HF repóban nincs külön LICENSE fájl; a súly nincs a csomagban |
| CMUdict | `74790861…` | BSD-style | compatible | `crates/tts/src/catalog.rs` |
| Blackmagic RAW / DeckLink | felhasználó telepíti | zárt SDK + GPL-3 §7 kivétel | compatible | `docs/licensing.md` §4; a CFA4 nem szállítja; DeckLink host a `main`-en nincs |
| NVIDIA NVENC/NVDEC, AMD AMF runtime | driver | zárt, felhasználói driver | compatible | nem része a CFA4-nek; `docs/licensing.md` §4 |
| OxiMedia mint motor | — | — | incompatible mint backend | EX-049 kizárva; csak a metrics átírás marad |
| Unsloth | — | — | nincs a repóban | hatókörön kívül |

Külső Rust-függőség: a `Cargo.lock` 1037 csomagot tartalmaz. A `deny.toml` tiltja a GPL-2.0-only és az AGPL crate-függőséget. A 2026-10-25-i `docs/audit/f1-01-rust-inventory.json` 473 külső csomagot és 0 ismeretlen licencet rögzített; a lock azóta nőtt, a pillanatkép nem frissült. Ez a leltár nem futtatott új `cargo deny`-t.

---

## 6. STOP-tételek

**Nincs inkompatibilis belső komponens, és nincs ismeretlen eredetű, a repóban szállított kód.**

Két `pending_review` sor van. Ezek nem STOP-ok a belső kódkapun, mert a licenc megnevezett és a GPL-3 irányában összeférő, a hiány a bizonyíték pontossága:

1. **OpenVDB SPDX a worker README-ben** Apache-2.0, miközben a 26.04-es csomag a DNEG-jegyzet szerint 10.0.1 / MPL-2.0. Teendő AR-1 előtt: a tényleges csomag `copyright` fájljának rögzítése a mátrixban. MPL-2.0 dinamikus, kódátvétel nélküli használata a licensing szabály szerint megengedett.
2. **Kokoro-82M súlylicenc** a modellkártya Apache-2.0 állításán áll, LICENSE fájl nélkül. A súly nincs a repóban és a csomagban. A felhasználó által letöltött modellsúly ismeretlen licence **figyelmeztetés és egyszeri emberi elfogadás**, nem Adapter Registry `Enabled`-kapu és nem `BlockedByLicense`. A kód- és függőséglicenc továbbra is kizáró.

Ha a tulajdonos a F0 kaput a szó szerinti „tisztázatlan licenc = STOP” olvasattal kéri, ez a két sor `BLOCKED`. A belső CFA4-kód, a workerek CFA4-oldala és a szállított külső programok licence ismert.

---

## 7. F0 kapujelentés

**Eredmény: `PASS`**

Indoklás:

- A belső backendek, a 99 formátum-crate, a három `workers/` worker és a magrétegek útvonala a fájlrendszeren igazolt.
- A workspace licence `GPL-3.0-or-later`; összetett SPDX csak GPL-3-kompatibilis portlicenccel áll.
- Nincs becsomagolt modellsúly.
- Unsloth nincs a fában; OxiMedia nem render-backend.
- A `cfa4-ai-protocol` 1–5 (jelenlegi SDK: 5) hiánya a meglévő workereken **szerződésbeli rés**, nem licenc-STOP. Az AR-4 dolga.
- Az AI-backendek nem Adapter Registry igazságforrások; a render- és médiabackendek igen.
- A két `pending_review` sor a 6. fejezetben van; egyik sem GPL-3-inkompatibilis és egyik sem ismeretlen eredetű.

**FAIL** akkor lenne, ha a leltár hiányos vagy a kapu bizonyíték nélkül készülne. A leltár a `main` olvasásán alapul.

**BLOCKED** akkor lenne, ha belső komponens licence tisztázatlan vagy inkompatibilis lenne. Ilyen tétel nincs.

Az AR-1/AR-2 alapcsomag beolvadt. A 2026-12-27-i igazítás a jóváhagyott 1.3 / 1.1 tervekhez a nyilvántartási határt, a worker-protokoll 1–5 tartományt és a modellsúly-licenc külön kezelését rögzíti. Ez a dokumentum leltár, nem új tervfájl.

---

## 8. Ellenőrzés ebben a körben

- Kód, CI-workflow, szabályfájl és az eredeti upstream tároló fájljai nem változtak.
- `python3 scripts/ci/check_plan_index.py`: a `docs/architecture/` új fájlja nem `docs/plans/` bejegyzés, a plan-indexnek zöldnek kell maradnia.
- Rust/C++ fordítás és teszt szándékosan nem futott.
