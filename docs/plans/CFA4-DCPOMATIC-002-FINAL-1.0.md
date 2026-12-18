# CFA4-DCPOMATIC-002 – a DCP-o-matic integráció követése a 2026-12-08 utáni CFA4-változásokhoz (FINAL 1.1)

Állapot: **FINAL 1.1, a tulajdonos által jóváhagyva (2026-12-13, „jóváhagyom véglegesítsd mehet”): új 8. fejezet (K2b forrásellenőrzés, zárójelentés) és 9. fejezet (Változásnapló); az 1–7. fejezet változatlan.** Az 1.0: végleges, a tulajdonos által jóváhagyva (2026-12-11). A projektszálban a 0.1 javaslatra adott válasz: „jóváhagyom véglegesítsd”. A 4. fejezet döntései így a javaslat szerint dőltek el. A tartalom a 0.1 javaslattal azonos (R1.14a).
Készült: 2026-12-11. A 2026-12-11-i `main` @ `8a8d5a27` sem érinti a megállapításokat. Alap: `ubuntuokos/CFA4-editor` `main` @ `a2385623` (2026-12-08 13:31 UTC, az utolsó beolvasztás), összevetve a DCPOM-5 javítás (#374) utáni `3ff31b30` állapottal.
Előzmény: CFA4-DCPOMATIC-001-FINAL-1.0 (kész), CFA4-DCPVAL-LIBDCP-001 FINAL 1.0 + 1.1 (kész).

## 1. Cél

A DCP-o-matic-út (Fájl ▸ Exportálás DCP-o-matic motorral, Eszközök ▸ Videóeszközök ▸ Publikálás) a CFA4 újabb változásai mellett is helyes DCP-t adjon. Új funkció nincs a tervben.

## 2. Mit néztem meg (csak olvasás)

| Terület | Változott 12-08 óta? | Hatás a DCP-o-maticra |
|---|---|---|
| `crates/dcpomatic`, `engine/src/dcpomatic_export.rs`, `dcpomatic_*.py`, `export_dcpomatic.py`, `crates/dcp` | nem | – |
| `.github/workflows/dcpomatic.yml`, `scripts/dev/build-dcpomatic.sh` | nem | – (utolsó futás 47959435361, sikeres) |
| `packaging/ffmpeg-version.env` | csak `CFA4_FFMPEG_CACHE_REV` v9→v10 (CI-orákulum, apv_vulkan) | nincs: a DCP-o-matic építése a `CFA4_FFMPEG_VERSION`-t használja, az nem változott |
| `packaging/linux/package.sh` | Quick Clip `.desktop` | nincs |
| Menü (`main_window.py`, `window_menu.py`) | Quick Clip menüpontok | nincs: a Publikálás helye változatlan |
| `crates/dcp-validate` | új `DCP.AUX.001` szabály (SD-11), profilverziók: smpte-cinema 4, delivery-preflight 4, rdd52-bv21 2 | nincs: a DCP-o-matic tesztje a `full-integrity` profilt használja, az nem változott; a libdcp-összevetést (DCPVAL) nem érinti, a szabály opcionális |
| `AGENTS.md`, `VISION.md`, `docs/coordination.md` (editor) | nem | – (a közös szabálymag a nyitott #422-ben van, R0.7 és R1.9 bővítés; a mi átadási folyamatunkat nem változtatja) |
| CFA4-sdk, CFA4-private | nincs új commit 12-08 óta | – |
| CFA4-AI_modules | 29 commit (AI-modulok, szabálymag) | DCP-o-maticot érintő változás nincs |
| **`export/src/audio_out.rs`, `settings.rs`, `export_rows.py`** (BINAURAL-MONITOR-001 B-05) | **igen** | **igen, lásd 3.1** |
| **`export/src/dcp_out.rs`** (SD-08, 2K 96/100/120 fps) | **igen** | **kicsi, lásd 3.2** |

## 3. Megállapítások

### 3.1 A „Binaurális sztereó (fejhallgatóhoz)” kapcsoló DCP-exportnál is látszik (hiba)

- `export_rows.py`: a `binaural` sor minden hangos formátumnál látszik (`"binaural": has_audio`).
- `export.py` `_rows_shown()`: DCP-nél elrejti a `sampleRate`, `channels`, `bits` sort („a DCI rögzíti a hangot”), a `binaural`-t **nem**.
- `audio_out.rs`: bekapcsolt binaurálisnál a kimenet 2 csatorna. A DCP-o-matic mester (`master_settings`, a beállítások klónja) így 2 csatornás fejhallgató-mix lesz, amit a DCP-o-matic a mozi L/R hangszóróira tesz. A natív CFA4 DCP is 2 csatornás lesz 5.1 helyett.
- A BINAURAL-MONITOR-001 terv a binaurális exportot WAV/FLAC/AAC-ra írja (3.5, B-05), DCP-re nem. Moziban a binaurális sztereó hibás hangot ad.
- Bizonyíték: kódolvasás a `main` @ `a2385623`-on. GUI-ban nem futtattam.

### 3.2 2K nagy képfrekvencia (96/100/120 fps): a két motor eltér

- A natív DCP most 2K-ban 96, 100, 120 fps-t is ír (ST 428-11).
- A DCP-o-matic-út `FRAME_RATES` listája 24…60; a kérés `frame_rate`-et nem ad, így a DCP-o-matic maga választ (60-ig). Egy 120 fps-es sorozat DCP-o-matic-motorral csendben ≤60 fps-es DCP lesz, natív motorral 120 fps.
- Hiba nincs, de a felhasználó nem tudja meg. Hogy a DCP-o-matic 2.18.51 tud-e 96/100/120-at (a beállítás „bármely DCP-képfrekvencia” kapcsolójával), az ellenőrizendő a rögzített forrásban.

## 4. Tulajdonosi döntések (István, 2026-12-11)

| # | Kérdés | Döntés (2026-12-11, a javaslat szerint) |
|---|---|---|
| D1 | A DCP-exportnál a binaurális kapcsoló elrejtése és a motor elutasítása (natív DCP, IMF, MXF) kinek a feladata? | A BINAURAL-MONITOR-001 projekté (az ő kódja, R1.3); mi jelezzük a gazdának (R1.4). A DCP-o-matic saját fájljaiban mi védekezünk (K1). |
| D2 | Nagy képfrekvencia DCP-o-maticnál | K2a: az Összegzés sorában figyelmeztetés („a DCP-o-matic X fps-sel készíti”), ha a sorozat >60 fps. Bővítés (96/100/120 átadása) csak, ha a 2.18.51 forrása igazolja. |
| D3 | 43 nyitott PR van (R1.11: új téma csak 30 alatt vagy a tulajdonos kérésére) | A terv jóváhagyása legyen a kifejezett kérés. |

## 5. Fázisok (mindegyik külön PR, a gazda olvasztja be)

**K1 – binaurális kizárása a DCP-o-matic-útból** (`crates/engine/src/dcpomatic_export.rs`, `python/cfa4_qt/panels/export_dcpomatic.py`)
- `master_settings`: `m.audio.binaural = None`; a mester mindig a hangszóró-mix.
- `patch_params` DCP-o-matic motornál: a `binaural` beállítás nem kerül a kérésbe; a kapcsoló szürke, súgóval („DCP-hez nem”).
- Tesztek: Rust egységteszt, hogy bekapcsolt binaurális mellett is a mester csatornaszáma a sorozaté (`dcpomatic_tests.rs`); Qt-teszt, hogy DCP-o-matic motornál a kapcsoló nem engedélyezett.
- Átvétel: `cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, ruff, mypy, pytest zöld.

**K2 – nagy képfrekvencia jelzése** (`dcpomatic_export.rs` `resolve_json`, `export_dcpomatic.py` `summary`)
- K2a: `resolve` adja vissza a várható DCP-képfrekvenciát (a `FRAME_RATES` legközelebbi eleme); az Összegzés figyelmeztet, ha eltér a sorozatétól. i18n: csak új sorok (R1.10), hu + en, a többi nyelv a szokott módon.
- K2b (csak D2 után és ha a forrás igazolja): 96/100/120 a `FRAME_RATES`-be, átadás a DCP-o-matic konfigurációjában, a `dcpomatic.yml` próbája egy 96 fps-es DCP-vel.
- Átvétel: mint K1; K2b-nél a `dcpomatic.yml` futása is zöld (a lépést nézzük, nem a job színét).

**Jelzés a gazdának (nem fejlesztés):** issue „Gazda: átfedés – binaurális kapcsoló DCP-exportnál (BINAURAL-MONITOR-001 B-05)”, a 3.1 bizonyítékával, D1 szerint.

## 6. Kockázatok

- K1 és a BINAURAL-projekt javítása ugyanazt a sort érintheti (`export.py`): ezért mi az `export.py`-hoz nem nyúlunk, csak a saját fájljainkhoz.
- K2b a rögzített DCP-o-matic 2.18.51-től függ; ha nem tudja, K2a marad.

## 7. Ami nem kell

A csomagolás, a CI-workflow, a menühely, a validációs profilok, az SDK és a private repó nem igényel módosítást (2. fejezet).

## 8. K2b forrásellenőrzés és zárójelentés (2026-12-12)

### 8.1 Elvégzett fázisok

| Fázis | PR | Állapot |
|---|---|---|
| Terv | #530 | beolvasztva (23. köteg, 2026-12-12) |
| K1 – binaurális kizárása | #538 | beolvasztva (23. köteg) |
| K2a – nagy képfrekvencia jelzése | #542 | beolvasztva (23. köteg) |
| Jelzés a gazdának (D1) | issue #535 | a BINAURAL-MONITOR-001 projekté, nem a miénk |

### 8.2 K2b: igazolja-e a rögzített forrás a 96/100/120 fps-t? (D2 feltétele)

Csak olvasás, a `scripts/dev/build-dcpomatic.sh` rögzített commitjain: DCP-o-matic `920fb9b0` (v2.18.51), libdcp `891facc8` (v1.10.64).

- **DCP-o-matic CLI:** a `dcpomatic2_create --dcp-frame-rate <n>` bármilyen egész számot elfogad és ellenőrzés nélkül beállít (`src/lib/create_cli.cc` 367, 623; `Film::set_video_frame_rate`). Az automatikus választás listája 24, 25, 30, 48, 50, 60 (`src/lib/config.cc` 221–227); a `Hints::check_frame_rate` 96/100/120-at nem ismer.
- **libdcp ellenőrzés (ugyanaz a könyvtár, amellyel a DCP-o-matic ír és ellenőriz):**
  - `verify.cc` 1446–1456: a tekercs képfrekvenciája csak 24, 25, 30, 48, 50, 60, 96 lehet; **100 és 120 fps `INVALID_PICTURE_FRAME_RATE`, típusa `ERROR`** (2304., 2330. sor).
  - `verify.cc` 585–593: 2K-ban csak 24, 25, 48 megengedett; **96 fps `INVALID_PICTURE_FRAME_RATE_FOR_2K`, típusa `BV21_ERROR`** (2250., 2290. sor; ugyanígy jelöli az 50 és 60 fps-t is, amelyet a DCP-o-matic-út ma is készít).

**Eredmény:** a forrás **nem igazolja** a bővítést. 100 és 120 fps-sel a DCP-o-matic saját libdcp-je hibásnak (ERROR) minősítené a DCP-t; 96 fps csak Bv2.1-hibával menne át (mint ma az 50/60). A D2 feltétele („csak, ha a 2.18.51 forrása igazolja”) nem teljesül, R0.1 szerint a szűkebb olvasat érvényes: **K2b nem készül; a K2a figyelmeztetés marad** (a DCP-o-matic 96/100/120 fps-ből 48/50/60 fps-es DCP-t készít, a natív CFA4-motor az eredeti képfrekvenciával).

### 8.3 Zárás

A CFA4-DCPOMATIC-002 terv minden végrehajtható fázisa kész. Nincs nyitott fejlesztési feladat ebben a projektben. Ha a tulajdonos később mégis 96 fps-t kér a DCP-o-matic-úton (Bv2.1-hibával, mint az 50/60), az tervmódosítás, és új jóváhagyást igényel (R1.2).

## 9. Változásnapló

| Változat | Dátum | Változás |
|---|---|---|
| 0.1 | 2026-12-11 | javaslat |
| FINAL 1.0 | 2026-12-11 | a tulajdonos jóváhagyta („jóváhagyom véglegesítsd”) |
| FINAL 1.1 | 2026-12-13 | 8. fejezet: K2b forrásellenőrzés (nem igazolt, K2b nem készül), zárójelentés; 9. fejezet: változásnapló. A tulajdonos jóváhagyta (2026-12-13). |

