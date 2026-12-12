# SUBTITLE-STUDIO-F1-SPEC-001 — F1: modell és szerződések (jóváhagyásra)

Dátum: 2026-12-12 · Alap: SUBTITLE-STUDIO-PLAN-001 FINAL 1.2 §5, §6, §10 (F1) · F0 audit: PR #606 (jóváhagyva)
Állapot: jóváhagyva (István, 2026-12-12). Tartalom a jóváhagyott fájllal azonos; a `cue_uuid` javaslat érvényes, a 6.1 pont (ADR 0006 jobséma) az F5 kapuja.
Indítás: István 2026-12-12: az F1 azonnal indul (a D2 „Qt6 után” sorrendet ez felülírja, R0.2).

## 1. Kiindulás (a main mai kódja)

- `crates/project/src/caption.rs`: `Caption {id: ClipId, start, duration: Tick, text, speaker, cue_id: Option<String>, settings: String}`; `CaptionTrack {id: TrackId, name, format, language: String, style: CaptionStyle, enabled, locked, sync_lock, captions, vtt_blocks}`; `CaptionFormat {Subtitle, Cea608, Cea708, Teletext}`.
- Projektfájl: `crates/format`, burkolóval, `SCHEMA_VERSION = MIGRATIONS.len()+1`, egylépéses migrációk; újabb fájlt a régi build tisztán elutasít.
- Átirat: `transcript.rs` (`Word {text,start,end,speaker,confidence}`); narráció: `narration.rs` + `tts.*` parancsok.
- Minden új mező `#[serde(default)]`, a meglévő mezők neve és jelentése nem változik (AC-23).

## 2. Adatmodell-bővítés (FINAL 1.2 §5 → konkrét mezők)

### 2.1. Sáv (`CaptionTrack`)
| Új mező | Típus | Megjegyzés |
|---|---|---|
| `role` | enum `Normal, Sdh, ForcedNarrative, Alternative, Commentary` | alap: `Normal` |
| `language` | marad `String`, érték BCP 47; ellenőrzés íráskor, a régi szabad szöveg érintetlen marad | |
| `source_track` | `Option<TrackId>` | fordításnál a forrássáv |
| `binding` | enum `Project` \| `Clip { clip_id, source_time_origin: Tick }` | időkapcsolat; alap `Project` |
| `styles` | `Vec<NamedStyle>` (név + ASS-kompatibilis stílus) | a `style: CaptionStyle` sávstílus marad alapértelmezettnek |
| `extra` | `ExtraStore` (lásd 2.3) | formátumspecifikus megőrzés |
| `revision` | `u64`, alap 0 | dokumentumrevízió (3. fejezet) |
| `change_log` | korlátos `Vec<ChangeEntry>` | cue-szintű napló; felső korlát (javaslat 10 000 bejegyzés, a régi pruning), R2.4 |

A **fájlformátum nem sávtulajdonság**: az export-formátum az exportbeállításban él. A `CaptionFormat` marad a *szolgáltatás* (608/708 csatorna, Teletext) jelzője; az ASS-réteg a cue `layer` mezője. Így a három fogalom (fájlformátum, szolgáltatás, réteg) nem keveredik.

### 2.2. Cue (`Caption`)
| Új mező | Típus | Megjegyzés |
|---|---|---|
| `cue_uuid` | UUIDv7 `String` | stabil azonosító oda-vissza úton (AC-15); a meglévő `cue_id` (VTT azonosító) változatlan marad, a kettő külön |
| `style_name` | `Option<String>` | hivatkozás `styles`-ra |
| `style_override` | `Option<CueStyleOverride>` | cue-szintű felülírás (ASS: margók, `\pos`-szerű pozíció, színek) |
| `layer` | `i32`, alap 0 | ASS-réteg |
| `word_times` | `Vec<WordTime {start,end: Tick, confidence: f32}>`, alap üres | szó/szótag idő; az átiratból (`transcript::Word`) átvehető; bizonytalanság 0..1 |
| `review` | enum `Draft, NeedsReview, NeedsFix, Approved` | szerkesztői állapot |
| `edit_lock` | `bool` | szerkesztésvédelem, **külön** a `review`-tól |
| `translation_state` | enum `Current, Stale, NotApplicable` | külön az időzítéstől |
| `timing_state` | enum `Current, Stale` | időeltolás nem teszi `Stale`-lé a fordítást |
| `narration_stale` | `bool` | szövegváltozás után a narráció elavult (AC-19) |
| `origin` | `Option<Origin>` | automatikus művelet eredete (motor, modell, beállítás-hash, forrásrevízió) |

Szabály: a szöveg módosítása a származtatott fordítást és narrációt `Stale`-re állítja; a `start`/`duration` módosítása csak `timing_state`-et. A régi revízió a naplóban/revíziótárban megmarad.

### 2.3. Kiegészítő tár (AC-02, AC-23)
`ExtraStore`: formátum-címkézett, ismeretlen elemeket sértetlenül őrző tár: `ass_script_info` (rendezett kulcs–érték sorok), `ass_unknown_lines`, `ttml_attrs`, `vtt_blocks` (a meglévő mező belekerülhet az F2-ben, a régi mező olvasása megmarad). Korlátok: elemszám és bájt (R2.4); túllépéskor veszteségjelentés, nem csendes levágás.

## 3. Revízió és egyidejű szerkesztés (FINAL 1.2 §5.1, AC-16)

1. `revision: u64` sávonként; minden módosító parancs `expected_revision: Option<u64>` paramétert fogad (hiányában a hívó explicit „bárhová” jelzést ad; alapértelmezés a **kötelező** megadás a külső belépéseknél: CLI, vezérlőcsatorna, MCP).
2. Eltérésnél a parancs `CONFLICT_STALE_REVISION` hibával elutasít (a hibakód angol, a felület fordít, mint az ADR-0016 `CONFLICT_STALE_VERSION`); semmi nem íródik. A hiba tartalmazza a hívó revízióját, az aktuálisat és a cue-szintű különbséglistát.
3. Feloldás három úton: (a) ellenőrzött újraalkalmazás, ha a mezőszintű változások nem érintik ugyanazt a cue-mezőt (ADR-0016 3. pont: különböző mezők összefésülhetők); (b) külön munkaváltozat; (c) kézi döntés. Kemény mezők (`review`, `edit_lock`, jóváhagyás) **fail-closed**: elavult revíziónál nem fésülődnek.
4. `ChangeEntry {op_id: UUIDv7, cue_uuid, mezők, szereplő, idő, base_revision, origin}`; az `op_id` idempotens ismétlést tesz lehetővé (ADR-0016 2. pont).
5. A BacklotHub/ADR-0016 és az AI-oldali projektverzió-ellenőrzés mintája azonos; a közös megvalósítás az F2 elején egyeztetendő a gazdával (R1.4), nem itt dől el.
6. Történeti revíziók: undo/redo és a projektfájl-szintű Auto-Save marad; a cue-szintű revíziótár az F2 feladata, korlátos.

## 4. Projektséma-emelés terve (AC-23)

- Új séma: `SCHEMA_VERSION` +1, egy új egylépéses migráció: a meglévő feliratsávokra alapértékeket tölt (`role=Normal`, `binding=Project`, üres `styles/extra`, `revision=0`, cue-onként `cue_uuid` generálás, `review=Draft`, `translation_state=NotApplicable`, `timing_state=Current`).
- Tartalom változatlan marad: a `text`, `start`, `duration`, `speaker`, `cue_id`, `settings`, `vtt_blocks` bájtra azonos.
- Régi build az újabb fájlt a meglévő „újabb séma” hibával utasítja el (nincs csendes csonkolás).
- Tesztek (F2 kapu): meglévő `.fcproj` golden fixture betöltés → mentés → újratöltés azonos tartalom; a `crates/golden/tests/legacy_project.rs` mintájára; migráció-fuzz `catch_unwind` alatt (R2.5); a `uuid` előállítás csak a migrációban, determinisztikus teszt-magvakkal.

## 5. Caption → Narration átadási szerződés (FINAL 1.2 §6, AC-17…AC-21)

Egy JSON-szerződés (`cfa4.caption-narration/1`), kérés és válasz. Mezőnevek a `Narration`/`tts.*` mezőihez igazítva, ahol van megfelelő:

**Kérés:** `request_id` (UUIDv7), `project_id`, `caption_doc` (sávazonosító), `caption_revision`, `cues[] {cue_uuid, text (jóváhagyott), language (BCP 47), speaker, window {start, duration: Tick}, time_base}`, `voice {ref, entitlement_ref?}`, `engine {id, model, settings}`, `cancel_id`, `retry_of?`.
**Válasz:** `request_id`, `status` (`accepted|rejected|failed|cancelled`), `error_code?`, `audio {asset_id, revision}`, `actual_duration`, `cue_mapping[] {cue_uuid, offset, duration}`, `timing_deviation[]`, `quality_report`, `loss_report`.

Szabályok:
- A kérés **rögzített** `caption_revision`-re hivatkozik; csak `review=Approved` szöveg indulhat (konfigurálható), az eredmény ahhoz visszaköthető (AC-17).
- Időtúllépés látható jelzés a cue-n (`timing_deviation`), a szöveg és az idővonal nem módosul magától (AC-18).
- Szövegváltozás után a régi narráció marad, `narration_stale=true` (AC-19).
- Hiányzó motor, kiesés, megszakítás: nincs automatikus szolgáltatóváltás és nincs részleges elfogadás; a hibakód és az állapot a válaszban (AC-20).
- Az átadási csomag visszanyitható; az `asset_id`/revízió feloldható, különben `unresolved` jelzés (AC-21).
- A CFA3 SDK/adatbázis/Temporal/HRB nem függőség (FINAL 1.2 §6 vége).

## 6. Nyitott kérdések (a tervet nem módosítják, jóváhagyáskor jelzendők)

1. **ADR 0006 AI-réteg jobsémája**: az `CFA4-AI_modules` repó nincs csatolva; az itteni ADR-0006 BacklotHub/PostgreSQL. A §5 mezőnevei ezért a meglévő `tts.*` / `Narration` kódhoz igazodnak, a jobséma-illesztés az F5 kapuja. Csatolhatom olvasásra?
2. **Cue-azonosító**: a javasolt `cue_uuid` új mező; a `Caption.id: ClipId` marad belső azonosító. Alternatíva: a `ClipId` stabillá tétele. Javaslat: külön `cue_uuid` (a ClipId a motorban újraszámozódhat).
3. **Napló korlátja** (10 000) és a `kötelező expected_revision` a külső belépéseknél: javaslat, az F2 kapuban mérendő.
4. KDENLIVE-PLAN KDN-26–33 tételek mezőigénye (QC-előbeállítás): ha új mezőt kérnek, a gazda egyeztet (R1.4).

## 7. F1 átvételi feltételek (a FINAL 1.2 F1-sorához)

- [ ] Az 5. és 6. fejezet mezői specifikálva (2., 5. pont)
- [ ] Projektséma-emelés terve és tesztterve (4. pont)
- [ ] Revízió-, review-állapotok, egyidejű szerkesztés (2.2, 3. pont)
- [ ] AC-16, AC-19, AC-20, AC-23 megvalósíthatóságának tesztje megtervezve
- [ ] Tulajdonosi jóváhagyás → F2 indulhat

Az F2 (motor: modellbővítés, ASS/SSA olvasó-író fuzzal, kiegészítő tár, veszteségjelentés, revízióellenőrzött parancsok) csak a jelen specifikáció jóváhagyása után indul (R1.1, R1.2).
