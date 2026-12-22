# CFA4-VOICE-STUDIO-001 – Voice Studio Qt6 modul (VS-0 specifikáció)

| Mező | Érték |
|---|---|
| **Dokumentumazonosító** | `CFA4-VOICE-STUDIO-001` |
| **Verzió** | **1.0** |
| **Dátum** | 2026-12-22 |
| **Státusz** | VS-0 specifikáció, dokumentációs PR; implementáció (VS-1…VS-5) külön tulajdonosi jóváhagyás után |
| **Szülőterv** | `CFA4-TECH-ADAPTATION-MASTER-001` v1.2, **5.10.** fejezet (Voice Studio) és **12.** fejezet (dokumentációs kimenet: új terv `docs/plans/` alatt, VS-0-ban létrehozni) |
| **Szülőterv példánya** | a `main`-en a nyitás napján még nincs; a jóváhagyott v1.2 a nyitott [#1229](https://github.com/ubuntuokos/CFA4-editor/pull/1229) PR-ban van. Ez a fájl nem épít annak ágára (R1.5). |
| **Célrepó** | `ubuntuokos/CFA4-editor` |
| **Igazolt kódbázis-alap** | `main` @ `bd67a4a6e06dc01437e04635db0cdd93a6cc1573` (2026-12-22) |
| **Célplatform** | Ubuntu 26.04, Linux `x86_64-unknown-linux-gnu` (amd64) |
| **Licenc** | kód: `GPL-3.0-or-later`; modellsúly licence külön (R4.7, szülőterv 10.2) |
| **Hatókörön kívül** | Unsloth; külső projektek integrációja; hangklónozás; Voice Design; conlang; `audio.cpp`; új TTS/STT motor írása |

Ez a fájl a projekt **egyetlen tervfájlja** (R1.14b). A VS-0 kimenete: UX-terv, munkaterület-architektúra, `voice.*` parancsszerződés, munkacsomagok és elfogadási kritériumok. **Ez a dokumentum nem implementációs engedély.** A P2 Voice Studio munka a szülőterv 7. fejezete szerint az R1-Gate után jön; a VS-1…VS-5 csak a tulajdonos kifejezett jóváhagyásával indul.

A kanonikus tervpéldány helye az R1.14 szerint a `ubuntuokos/CFA4-Plans` tároló; ez a fájl a `CFA4-editor` `docs/plans/` másolata, a feladat szerint.

---

## 1. Cél

Egységes **hangmunkaterület** narrációhoz, szinkronhoz és felolvasáshoz, a meglévő `crates/tts`, `crates/speech`, `python/cfa4_qt/panels/tts.py` és `python/cfa4_qt/panels/voiceover.py` elemeire építve.

- A modul a CFA4 **szerves része**: ugyanaz a Rust-motor (`Session::execute`), adatmodell, parancsok, Model Manager és `crates/tasks` erőforrás-kezelő.
- **Önállóan is indítható** (`VISION.md` 7. alapelv): saját menübejegyzés, ablak, a teljes videószerkesztő-projekt megnyitása nélkül. Külön kódbázis vagy külön motor nem készül. A munka egy lépésben átadható a külön indított Voice Studio és a teljes CFA4 között.
- Elkülönül a **videós MI-felülettől** (Media Intelligence, felismerés-panelek, `aiRuntime.*` kapcsolók): a Voice Studio saját munkaterület, nem keveredik azokkal a panelekkel. Közös viszont a Model Manager (`models.*`, szülőterv 5.9) és a `crates/tasks` erőforrás-kezelő.
- Helyi-first: nincs kötelező felhő, nincs automatikus modellletöltés, nincs becsomagolt modellsúly. A beépített formáns hangok letöltés nélkül működnek.

A meglévő Text to Speech panel és a timeline voice-over felvétel **megmarad**. A Voice Studio ezeket nem törli és nem írja felül; a VS-1 után a panel a munkaterületre mutathat, a paritás (`docs/qt-parity.md`) sérülése nélkül.

---

## 2. Meglévő alapok leltára (`main` @ `bd67a4a6e0`)

A leltár csak olvasáson alapul. Ami itt „hiányzik”, az a mai `main` ténye, nem a szülőterv ígérete.

### 2.1. `crates/tts` (`cfa4-tts`, L2)

| Elem | Mai állapot | Voice Studio számára |
|---|---|---|
| `Voice` trait | szkript → mono 24 kHz `f32` | a render magja marad |
| Beépített hangok | `basic-female`, `basic-male`; formáns szintetizátor; nincs letöltés | offline tartalék; AC: ezekkel működik |
| Neurális hangok | Kokoro-82M, feature `kokoro`; 9 US English hang (`kokoro-heart` … `kokoro-sarah`) | csak felhasználói letöltés után |
| Szkript | `script.rs`: `[pause 1s]`, `[pause 500ms]`; max. 10 s / jelölő; hibás jelölő szöveg | a kanonikus szintaxis ez; lásd 3.2 |
| Korlátok | 64 KiB szkript, 30 perc hang, pace 0.5–2×, hangmagasság ±12 félhang | a `voice.*` parancsok ugyanezeket tartják |
| Nyelv | csak `en-US` | VS-0 nem bővíti a nyelvi kört |
| Katalógus | `catalog.rs`: SHA-256, revízió, licencszöveg; súly nincs a csomagban | Model Manager felé migrálandó (5.9), a Voice Studio nem tölt le maga |
| Licencjegyzet | a README: a Kokoro modellkártya Apache-2.0-t ír, a tárolóban nincs LICENSE fájl | súlylicenc `pending_review`, amíg a Model Manager / AR-0 le nem zárja |

### 2.2. `crates/speech` (`cfa4-speech`, L2)

| Elem | Mai állapot | Voice Studio számára |
|---|---|---|
| `Transcriber` | mono 16 kHz → szóidős `Transcript`, idők `Tick`-ben | szinkron-igazítás alapja |
| Whisper | feature `whisper`; szóidők DTW-vel | `voice.alignToTranscript` ezt használja |
| Silero VAD | feature `silero`; modell nincs csomagolva | `transcript.generate` `vadFilter` |
| Modellek | `models.rs`: katalógus, SHA-256; letöltés `cfa4-fetch` | közös Model Manager |
| Engine-parancs | **`transcript.generate`** (és `transcript.models` / `transcript.downloadModel`) | a szülőterv képességazonosítója `speech.transcribe`; **`speech.transcribe` engine-parancs a `main`-en nincs** |

### 2.3. Qt: `panels/tts.py` és `panels/voiceover.py`

| Elem | Mai állapot | Hiány a Voice Studiohoz |
|---|---|---|
| Text to Speech panel | dokkolt panel (`TextToSpeechPanel`, automation `panel.TextToSpeech`, `tts.*`); `tts.render` háttérjob; előnézet `tts.preview` + host `tts.previewAudio` | nem munkaterület; nincs külön indítás; nincs szinkron-igazítás |
| Szkript UI | `QPlainTextEdit` `tts.text`; „Add pause” beszúrja a `[pause 1s]` jelölőt | nincs munkaterület-szintű szerkesztő |
| Hangválasztó | `tts.voices` katalógus; Natural / Basic csoport; letöltés megerősítéssel | **nincs** Adapter Registry (`crates/adapters` a `main`-en nincs) |
| Voice-over | `VoiceOverRecorder`: Qt Multimedia rögzítés, `audio.voiceover.*`; timeline sáv fejlécéről | nincs a TTS panellel egy munkaterületen |
| Essential Sound | `panels/essential_sound.py`: keverés, loudness, repair | a Voice Studio nem helyettesíti |
| Önálló indítás mintája | `cfa4-qt --credits`, `cfa4-qt --quick-clip` + `.desktop` | `--voice-studio` nincs |
| i18n | `tr` / `fmt` / `N_`; katalógus `i18n/<kód>.tsv`; teljesség: `python/tests/test_i18n_complete.py` (32 teljes katalógus) | Voice Studio szövegek még nincsenek |

### 2.4. Engine-parancsok és undo

Minden művelet `Session::execute` (CLI, Qt, vezérlőcsatorna, MCP). A projekt `Arc<Project>`; undo egész projekt-pillanatkép (`crates/engine/src/lib.rs`).

| Mai parancs | Szerep |
|---|---|
| `tts.voices` | nyelvek, hangok, pitch, pace, szünetjelölő, csomagállapot |
| `tts.render` | szintézis háttérjobban a cache-be; **nem** változtatja a projektet |
| `tts.preview` | szintézis projektváltozás nélkül; a host `tts.previewAudio`-val játszik |
| `tts.create` / `tts.edit` | WAV + timeline-klip / újragenerálás; **egy undo-lépés** |
| `tts.inspect` | narrációs klip beállításai |
| `tts.downloadVoices` | Kokoro-csomag jobként, felhasználói megerősítés után |
| `transcript.generate` | átirat; egy undo-lépés |
| `audio.voiceover.start/sync/stop/feed/hostInput/settings` | voice-over take |
| `jobs.list` / `jobs.cancel` | job követése és megszakítása |

A `tts.render` / `tts.downloadVoices` a `crate::background::start` úton megy: a job `jobs.list`-ben látszik, `jobs.cancel` megszakítja, és a `crate::task_host` (`cfa4_tasks::Queue` + `Manager`) erőforrást kér, mielőtt a szál elindul. A szülőterv 5.10 ezt `crates/tasks` jobnak nevezi; a Voice Studio **ugyanezt a TaskHost-szerződést** használja, nem épít második sort.

### 2.5. Kapcsolódó, de még hiányzó közös rétegek

| Réteg | `main` | Következmény a Voice Studióra |
|---|---|---|
| Adapter Registry | nincs `crates/adapters`; F1 spec a nyitott [#1236](https://github.com/ubuntuokos/CFA4-editor/pull/1236) | VS-2: Registry `audio.tts.*` ha `Enabled`; addig `tts.voices` tartalék, dokumentáltan |
| Model Manager az editorban | `models.list/download/verify/remove` a `main`-en nincs; ma `tts.downloadVoices` és `transcript.downloadModel` | a Voice Studio nem tölt le; a közös felületet hívja, amint bekötött (5.9) |
| `crates/adapters` képesség | szülőterv 4.5 példája: `audio.tts.synthesize`, `speech.transcribe` | a hangválasztó ezekre szűr |

### 2.6. Hiányosságok összefoglalva

1. Nincs `python/cfa4_qt/voice_studio/` csomag és nincs `--voice-studio` indítás.
2. Nincs `voice.*` parancscsalád; a mai felület `tts.*` + `audio.voiceover.*` + `transcript.*`.
3. Nincs átirat-alapú szinkron-igazítás (`voice.alignToTranscript`).
4. A hangválasztó nem Registry-alapú.
5. A TTS panel, a voice-over és az átirat három külön belépés.
6. A szülőterv `speech.transcribe` neve és a mai `transcript.generate` parancs eltér; a spec mindkettőt rögzíti.

---

## 3. UX és munkaterület-architektúra

### 3.1. Elhelyezés

```text
python/cfa4_qt/voice_studio/
  __init__.py          # nyilvános belépés
  window.py            # önálló ablak (VISION 7.)
  workspace.py         # a teljes szerkesztő munkaterülete
  script_editor.py     # szkriptszerkesztő
  voice_picker.py      # hangválasztó
  preview.py           # előnézet
  record.py            # voice-over a meglévő VoiceOverRecorder újrahasználásával
  align.py             # átirat-igazítás nézet
  export.py            # timeline-export
```

- PySide6 / Qt 6 Widgets only (R5.7). Minden interaktív widget automation-id: `voiceStudio.*`.
- A GUI a motort `cfa4-cli serve`-en át hívja; UI-állapot serde (control channel).
- Teljes szerkesztő: Window ▸ Workspaces ▸ Voice Studio.
- Önálló: `cfa4-qt --voice-studio [PROJEKT|MÉDIA…]`; csomagolt `.desktop` (a Credits / Quick Clip mintája). Saját motor nincs.
- A videós MI panelek (Media Intelligence, arc, `aiRuntime`) **nem** részei ennek a munkaterületnek.

### 3.2. Szkriptszerkesztő

- Többsoros szerkesztő, automation-id `voiceStudio.script`.
- **Kanonikus szünetjelölő** a mai `cfa4_tts::script` szerint: `[pause 1s]`, `[pause 500ms]`, `[pause 1.5s]` (kis-nagybetű közömbös, szóköz megengedett). Egy jelölő legfeljebb 10 s. Hibás jelölő szöveg marad, nem omlaszt.
- A feladatban példaként szereplő `[pause:500ms]` alak **alias**: a VS-1 parser ugyanarra a `Pause { millis }` szegmensre képezi, a kanonikus beszúrás továbbra is `[pause 1s]` (`PAUSE_MARKER`). A meglévő TTS panel szintaxisa nem törik el.
- „Add pause” gomb: `voiceStudio.addPause`.
- Tempó: 0.5–2.0 (`voiceStudio.pace`). Hangmagasság: a mai öt fokozat (`extraLow`…`extraHigh`) **vagy** félhang −12…+12; a motor a `cfa4_tts::Params` korlátait tartja.
- Üres / csak szünet / 64 KiB fölötti szkript: a motor `VOICE_EMPTY` / `VOICE_TEXT_TOO_LONG`, a UI jelzi, nem omlik össze.

### 3.3. Hangválasztó

- Forrás, sorrendben:
  1. Adapter Registry `candidates` ahol a képesség `audio.tts.synthesize` (vagy a szülőterv szerinti `audio.tts.*`) **és** az adapter `Enabled`.
  2. Amíg a Registry nincs a `main`-en: a mai `tts.voices` katalógus (ugyanaz a hanglista).
- Minden sor mutatja: név, nyelv, motor (`basic` / `neural` / későbbi adapter), **kódlicenc**, **súlylicenc** (ha van modell), **telepítve / hiányzik**, offline-e (beépített = igen).
- `license_status` `incompatible` vagy `pending_review` adapter **nem választható** renderre (szülőterv 4.4 / 4.8). A Kokoro súly `pending_review` állapota a választóban látszik; a beépített hangok ettől függetlenül használhatók.
- Hiányzó neurális csomag: a választó a közös Model Manager / `tts.downloadVoices` megerősítő folyamatára visz; automatikus letöltés nincs.
- Automation-id: `voiceStudio.voice`.

### 3.4. Előnézet, felvétel, igazítás, export

| Funkció | UI | Motor |
|---|---|---|
| Előnézet | `voiceStudio.preview` | `voice.preview` (projektet nem ír); lejátszás a meglévő Qt Multimedia úton, a `tts.previewAudio` mintájára (`voice.previewAudio` host-parancs a serve rétegben, VS-3) |
| Hangminta | `voiceStudio.hearVoice` | `voice.preview` `sample: true` |
| Voice-over felvétel | `voiceStudio.record` | a meglévő `VoiceOverRecorder` + `audio.voiceover.*`; a Voice Studio nem ír második rögzítőt |
| Átirat-igazítás | `voiceStudio.align` | `voice.alignToTranscript`: a felvett vagy renderelt hangra `transcript.generate` / `speech.transcribe` képesség; a szavak `Tick` határai a timeline-kliphez igazodnak |
| Export | `voiceStudio.export` | `voice.render` `place: true` **vagy** a render után egy atomi elhelyezés; eredmény szerkeszthető narrációs / audió klip, **egy undo-lépés** |

Az igazítás nem ír felül meglévő klipet kérdés nélkül. Ha a cél sáv foglalt, a mai `tts.create` szabálya érvényes: szabad sáv, különben új hangsáv; meglévő klip nem íródik felül.

### 3.5. Elkülönülés és közös infrastruktúra

- Saját munkaterület / ablak; a Media Intelligence és a videós MI panelek nincsenek benne.
- Modell: közös Model Manager. A Voice Studio **nem** tartalmaz saját letöltőt, saját cache-t, saját licencpárbeszédet a közös folyamaton kívül.
- Erőforrás: minden hosszú művelet a `TaskHost` / `crates/tasks` soron megy; második GPU/RAM kezelő nincs.
- Idő: minden média- és timeline-idő `cfa4_time::Tick` (R5.10). A szünetjelölő ezredmásodperce a parserben marad, a timeline-ra Tickként kerül.

---

## 4. Engine-parancsszerződés (`Session::execute`)

Új parancsok: `voice.voices`, `voice.render`, `voice.preview`, `voice.alignToTranscript`. A UI, a CLI, a vezérlőcsatorna és az MCP ugyanazt az azonosítót hívja. Egyik sem `human_only`.

Közös szabályok:

- Minden bemenet ellenséges: hossz, tartomány, típusellenőrzés; hiba `Result`, a UI jelzi (R2.1).
- Hosszú művelet (`voice.render`, `voice.preview` ha nem cache-elt, `voice.alignToTranscript`) **job**: a válasz `{ "job": <id>, "cached": <bool> }`. Követés: `jobs.list`. Megszakítás: `jobs.cancel` `{ "job": <id> }`. `wait: true` csak teszthez / CLI-hez.
- A job a `TaskHost::admit` után indul; VRAM/RAM hiány → várakozás okkal, nem csendes kihagyás.
- Megszakított job nem ír projektet és nem hagy félkész WAV-ot a timeline-on.
- Idők a JSON-ban egész Tickek, kivéve a szkriptbeli szünet ezredmásodpercét.

### 4.1. Hibakódok

A motor a meglévő `EngineError` szöveges hibája mellett stabil `code` mezőt ad a `voice.*` válaszban / hibában (a Qt és az ügynök ezt olvassa):

| Kód | Mikor |
|---|---|
| `VOICE_UNKNOWN_VOICE` | ismeretlen `voice` azonosító |
| `VOICE_EMPTY` | a szkriptnek nincs kimondható tartalma |
| `VOICE_TEXT_TOO_LONG` | szkript > 64 KiB |
| `VOICE_AUDIO_TOO_LONG` | a hang > 30 perc lenne |
| `VOICE_BAD_PACE` | pace nem 0.5…2.0 vagy nem véges |
| `VOICE_BAD_PITCH` | pitch érvénytelen |
| `VOICE_NOT_INSTALLED` | neurális hang / beszédmodell nincs letöltve |
| `VOICE_UNAVAILABLE` | a buildből hiányzik a `kokoro` / `whisper` feature |
| `VOICE_ADAPTER_BLOCKED` | Registry adapter nem `Enabled` (licenc, platform, egészség) |
| `VOICE_NO_SEQUENCE` | timeline-művelethez nincs aktív szekvencia |
| `VOICE_TRACK_BUSY` | a kért sáv zárolt vagy foglalt |
| `VOICE_NO_AUDIO` | igazításhoz nincs hang (nincs klip / take / render) |
| `VOICE_CANCELLED` | `jobs.cancel` |
| `VOICE_JOB_FAILED` | a job hibával ért véget |
| `VOICE_BAD_PARAMS` | típus- vagy tartományhiba |

Ismeretlen vagy rossz típusú paraméter: `VOICE_BAD_PARAMS`, a projekt változatlan.

### 4.2. `voice.voices`

Lista. Nem job. Nem undo.

**Bemenet:**

```json
{ "capability": "audio.tts.synthesize" }
```

`capability` elhagyható; alapértelmezés `audio.tts.synthesize`.

**Kimenet:**

```json
{
  "source": "registry",
  "languages": [{ "id": "en-US", "name": "English (United States)" }],
  "voices": [
    {
      "id": "basic-female",
      "name": "Basic Female",
      "language": "en-US",
      "engine": "basic",
      "adapterId": "cfa4.tts.formant",
      "license": "GPL-3.0-or-later",
      "weightLicense": null,
      "licenseStatus": "compatible",
      "installed": true,
      "offline": true,
      "enabled": true
    }
  ],
  "pitches": [{ "id": "default", "label": "Default", "semitones": 0.0 }],
  "pace": { "min": 0.5, "max": 2.0, "default": 1.0 },
  "pauseMarker": "[pause 1s]",
  "pauseMarkerAlias": "[pause:1s]",
  "maxTextBytes": 65536,
  "sampleSentence": "Hello! This is how I sound when I read your script."
}
```

`source`: `"registry"` ha a Registry adott jelöltet; `"tts.voices"` a tartaléklistánál. `adapterId` a tartaléklistán `null` lehet.

### 4.3. `voice.render`

Szintézis. Alapból job. `place: false` (alap): cache / fájl, projekt nélkül. `place: true`: WAV + timeline-klip **egyetlen** undo-lépésben (`Session::edit` / a mai `tts.create` elhelyezési szabályai).

**Bemenet:**

```json
{
  "text": "Hello. [pause 500ms] Welcome.",
  "voice": "basic-female",
  "pitch": "default",
  "pace": 1.0,
  "place": false,
  "time": 0,
  "track": "A1",
  "dir": null,
  "wait": false
}
```

| Mező | Típus | Kötelező | Megjegyzés |
|---|---|---|---|
| `text` | string | igen, ha nincs `clip` | szkript |
| `voice` | string | nem | alap: `defaultVoice` |
| `pitch` | string | nem | `extraLow`…`extraHigh` |
| `pace` | number | nem | 0.5…2.0 |
| `place` | bool | nem | `true` → timeline, undo |
| `time` | Tick | nem | alap: playhead; csak `place` |
| `track` | string vagy id | nem | csak `place` |
| `dir` | string | nem | WAV könyvtár |
| `wait` | bool | nem | teszt / CLI |
| `clip` | id | nem | meglévő narráció újrarenderelése (`tts.edit` szemantika, kliphossz megmarad) |

**Kimenet (azonnali, cache):**

```json
{ "job": null, "cached": true, "seconds": 1.2, "sampleRate": 24000 }
```

**Kimenet (job indul):**

```json
{ "job": 12, "cached": false, "poll": "jobs.list", "cancel": "jobs.cancel" }
```

**Kimenet (`place: true`, kész):**

```json
{
  "job": null,
  "clip": 4,
  "item": 9,
  "track": "A1",
  "path": "Narration 1.wav",
  "undo": "Place Voice Studio clip"
}
```

`place: true` **egyetlen** undo-lépés: import + elhelyezés (+ narrációs metaadat). Megszakítás a kész `place` előtt: nincs undo-bejegyzés.

### 4.4. `voice.preview`

Szintézis projektváltozás nélkül. Job, ha nincs cache. A host a kész mintát `voice.previewAudio`-val kéri (a mai `tts.previewAudio` mintája: `{sampleRate, channels}` → meta + f32 PCM). A projekt undo-verme érintetlen.

**Bemenet:**

```json
{
  "text": "Preview me.",
  "voice": "basic-male",
  "pitch": "low",
  "pace": 1.0,
  "sample": false,
  "wait": false
}
```

`sample: true`: a `text` helyett a hang mintamondata.

**Kimenet:** mint `voice.render` `place: false`; plusz `{ "preview": true }`.

### 4.5. `voice.alignToTranscript`

Átirat-alapú szinkron. Job. A felismerés a `speech.transcribe` képességen / a mai `transcript.generate` úton fut. A szóidők `Tick`-ben jönnek (`cfa4_speech`, 16 kHz minta = 15 876 000 tick).

**Bemenet:**

```json
{
  "item": 9,
  "clip": 4,
  "model": "whisper-base",
  "language": "auto",
  "vadFilter": "energy",
  "apply": false,
  "wait": false
}
```

| Mező | Jelentés |
|---|---|
| `item` / `clip` | a Voice Studio hangja; ha mindkettő hiányzik: a kijelölt audióklip |
| `model` | beszédmodell; hiány → `VOICE_NOT_INSTALLED` |
| `language` | `auto` vagy ISO kód |
| `vadFilter` | `off` / `energy` / `silero` (mai `transcript.generate`) |
| `apply` | `false`: csak javaslat (szóhatárok, javasolt klip-In/Out). `true`: a klip határainak igazítása **egy** undo-lépésben |
| `wait` | teszt / CLI |

**Kimenet (javaslat):**

```json
{
  "job": null,
  "language": "en",
  "words": [{ "text": "Hello", "start": 0, "end": 25401600000, "speaker": 0 }],
  "suggestedIn": 0,
  "suggestedOut": 25401600000
}
```

`apply: true` csak akkor ír projektet, ha a job sikerült és nem szakították meg. Egy undo-lépés címkéje: `Align Voice Studio clip to transcript`.

Ha a beszédmodell hiányzik, a parancs **nem** tölt le; a UI a Model Manager / `transcript.downloadModel` megerősítésére visz (`licenseAccepted` kötelező).

### 4.6. Megszakítás

- `jobs.cancel` `{ "job": 12 }` minden `voice.*` jobra.
- A szintézis és a Whisper `ProgressFn` / cancel flag kooperatív; a szál `catch_unwind` alatt fut (R2.5).
- Megszakítás után `jobs.list` állapota kész + `VOICE_CANCELLED`; a cache-be csak teljes, hibátlan hang kerül.

### 4.7. Kapcsolat a mai `tts.*` parancsokkal

A `voice.*` a Voice Studio szerződése. A `tts.*` a meglévő panelé, és a VS-1…VS-4 alatt **megmarad**. A motor belül ugyanazt a `cfa4_tts` utat hívhatja. Új UI nem kap `tts.*`-only automation-id-t a Voice Studio ablakban; a régi panel azonosítói változatlanok.

---

## 5. Munkacsomagok és elfogadási kritériumok

Minden csomag külön PR, friss `main`-ből, egy téma (R1.6). VS-1…VS-5 csak VS-0 jóváhagyása és a tulajdonos indítási engedélye után. Az R1-Gate tételeit a Voice Studio nem törheti el.

### VS-0 – UX-terv és parancslista (ez a dokumentum)

- Kimenet: ez a fájl + `docs/plans/README.md` sor.
- **VS-AC-00:** a dokumentum tartalmazza a 2–5. fejezetet; a parancslista a 4. fejezet; kód nem változik.

### VS-1 – Munkaterület és szkriptszerkesztő

- `python/cfa4_qt/voice_studio/` váz; teljes szerkesztő munkaterület; `--voice-studio` önálló ablak; szkriptszerkesztő, szünet, pace, pitch.
- A motorhívás ekkor még lehet a meglévő `tts.*`, ha a `voice.*` parancsok a VS-3-ban jönnek; a UI automation-id-k már `voiceStudio.*`.
- **VS-AC-01:** offscreen Qt6: a munkaterület és az önálló ablak elindul, a szerkesztőbe írt szöveg megmarad; `[pause 500ms]` és `[pause:500ms]` ugyanazt a szünetet jelenti; a régi TTS panel továbbra is működik.

### VS-2 – Hangválasztó Registry-ből

- Lista a Registry `audio.tts.*` `Enabled` adaptereiből; tartalék: `tts.voices`, amíg a Registry nincs kész.
- Licenc- és offline-állapot látszik; blokkolt adapter nem indít rendert.
- **VS-AC-02:** beépített hangok hálózat nélkül listázódnak és választhatók; hiányzó Kokoro „nincs telepítve”; `incompatible` / `pending_review` nem indít `voice.render`-t.

### VS-3 – Render és előnézet jobként

- `voice.voices`, `voice.render` (`place: false`), `voice.preview`; TaskHost job; `jobs.list` / `jobs.cancel`; progress a UI-n.
- **VS-AC-03:** a render megszakítható; cancel után nincs cache-elt csonka hang; a GUI ablaka nem fagy; offline, beépített hanggal a preview lejátszható (ha van Qt Multimedia; nélküle a mai TTS üzenete).

### VS-4 – Timeline-export és undo

- `place: true` és `voice.alignToTranscript` `apply: true`: szerkeszthető klip, **egy** undo-lépés, `Arc<Project>` pillanatkép.
- **VS-AC-04:** export után a klip vágható / mozgatható; egy Undo visszaállítja a projektet; megszakított export nem hagy fél klipet; a timeline-integráció hibája F4 STOP (szülőterv 8. fejezet).

### VS-5 – i18n és hozzáférhetőség

- Minden új UI-szöveg `tr`/`fmt`/`N_`; fordítás csak `i18n/<kód>.tsv` (R5.8); **minden teljes katalógus 100%**.
- Billentyűzet, fókusz, accessible name a `voiceStudio.*` vezérlőkön.
- **VS-AC-05:** `python/tests/test_i18n_complete.py` zöld az új kulcsokra; offscreen Qt6 smoke (`cfa4-qt --smoke` és `cfa4-qt --voice-studio` smoke) lefut; a Voice Studio szövegei nem keverednek a videós MI panelekkel.

### 5.1. Szülőterv AC (5.10) leképezése

| Szülő AC | Hol teljesül |
|---|---|
| Offline működés a beépített hangokkal | VS-AC-02, VS-AC-03 |
| Megszakítható render | VS-AC-03, 4.6 |
| Eredmény szerkeszthető klip, egy undo-lépés | VS-AC-04 |
| Minden UI-szöveg minden teljes katalógusban | VS-AC-05 |
| Nem keveredik a videós MI-felülettel | 3.1, 3.5, VS-AC-05 |
| Közös Model Manager és erőforrás-kezelő | 3.5, 4. bevezető |

### 5.2. Licenc- és biztonsági korlátok

1. **Kódlicenc ≠ súlylicenc.** A `cfa4-tts` / `cfa4-speech` / Qt kód `GPL-3.0-or-later`. A Kokoro-82M súly a modellkártya szerint Apache-2.0, LICENSE fájl nélkül: a választó és a Model Manager külön mutatja; `pending_review` amíg a kapu le nem zárja. Whisper súly: MIT. Silero: MIT. CMUdict: BSD-szerű.
2. **Offline beépített hangok:** `basic-female`, `basic-male` letöltés és hálózat nélkül.
3. **Nincs csomagolt súly** (R4.7, szülő AC-12). A `.deb` / AppImage / Flatpak / tarball nem tartalmaz Kokoro, Whisper vagy Silero fájlt.
4. Letöltés csak felhasználói megerősítés + licencelfogadás után, `cfa4-fetch`, SHA-256. Automatikus letöltés tilos.
5. Felhasználói szkript és hang nem hagyja el a gépet. Nincs telemetria.
6. Új függőség csak GPL-3-kompatibilis (R3.3). Unsloth és külső projektkód nem kerül be.
7. Inkompatibilis vagy ismeretlen licenc: nincs engedélyezés, nincs csomagolás (szülőterv 10.3).

### 5.3. Tesztkapuk (amikor a VS-1+ implementáció elindul)

Dokumentációs VS-0 körben Rust/C++ fordítás nincs. Implementációs PR-on a szokásos kapuk: `cargo xtask ci`, workspace tesztek a feladatszabály szerint, `ruff` / `mypy` / `pytest`, `test_i18n_complete.py`, offscreen smoke. Hostile-parameter tesztek minden új `voice.*` parancsra. Cancel-teszt: a megszakítás a javítás előtt elbukna (R2.6, ha összeomlást javít; itt szerződéses AC).

---

## 6. Nyitott illesztési pontok (nem döntések)

Ezek a `main` tényei; a VS-1+ tervezésekor a tulajdonos / a Registry-projekt dönt, ez a spec nem nyit tulajdonosi döntést újra.

1. A szülőterv `speech.transcribe` képességneve ≠ a mai `transcript.generate` parancs. A Voice Studio a képességet a Registryben, a parancsot a motorban használja; új `speech.transcribe` parancsot ez a terv nem vezet be.
2. Az Adapter Registry a `main`-en nincs; a VS-2 tartaléklistája kötelező, amíg az AR-5 nincs kész.
3. A `models.*` editor-parancsok a `main`-en nincsenek; addig a meglévő `tts.downloadVoices` / `transcript.downloadModel` a közös letöltési út.
4. A `CFA4-AUDIO-LAYER-MASTER-PLAN-001` (CFA4-Plans, FINAL 1.1) tágabb Voice & Language munkaterületet ír (klónozás, conlang, `audio.cpp`). Ez a VS-0 **csak** a `CFA4-TECH-ADAPTATION-MASTER-001` 5.10 hatóköre. Átfedés: ugyanazok a `crates/tts` / `crates/speech` / Qt panelek. Ezen a szálon a tágabb hatókör nincs felvéve (R1.3).
5. A szülőterv v1.2 a nyitás napján a #1229-ben van, a `main`-en nincs.

---

## Változásnapló

| Dátum | Verzió | Változás |
|---|---|---|
| 2026-12-22 | 1.0 | VS-0 specifikáció a `CFA4-TECH-ADAPTATION-MASTER-001` v1.2 §5.10 és §12 alapján; kódbázis-leltár `main` @ `bd67a4a6e0`. |
