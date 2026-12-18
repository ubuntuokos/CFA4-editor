# CFA4-MEDIA-INTELLIGENCE-001 — a projekt tervfájlja (összevont, 1.0)

**Státusz:** JÓVÁHAGYVA István által 2026-12-18-án (döntési kártya: „Mindkettő jóváhagyva”: az összevont tervfájl és az F0.5–F0.8 tervek). Az R1.14b szerinti egyetlen tervfájl: a projekt korábbi, külön fájlban élő dokumentumait **változatlan szöveggel**, fejezetekként fogja össze (a címsorok egy szinttel lejjebb kerültek, más nem változott). A régi fájlok törlődtek, a `docs/plans/README.md` jegyzék frissült (R1.14a). Fejlesztés csak a jóváhagyott fejezetek szerint folyik.

## Tartalom

- A. Végrehajtási terv 0.1 (jóváhagyva 2026-11-24)
- B. FINAL 2.0 (a tulajdonos eredeti terve, a CFA4-döntésekhez igazítva)
- C. F0.2 komponensleltár
- D. F0 hézagrendezés
- E. F0.5–F0.8 licenc- és méréstervek (jóváhagyva 2026-12-18)
- F. Állapot- és hiányjelentés (2026-12, jelentés)
- G. Repóelhelyezés-ellenőrzés (jóváhagyva: E1–E4)
- H. Végrehajtási állapot (2026-12-18)
- I. Változásnapló


---

## A. Végrehajtási terv 0.1 (jóváhagyva 2026-11-24)

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — Végrehajtási terv 0.1 (JÓVÁHAGYVA 2026-11-24)

**Státusz:** JÓVÁHAGYVA István által 2026-11-24-én, a javítások és kiegészítések átvezetése után (H1–H10 javaslatok, D1–D8 az ajánlás szerint, F0.1/H1/D2 törölve, 2.4 és 9. pont beírva). **Az F0 dokumentumai kész; a fejlesztés (F1) 2026-11-25-től kezdhető** (István jóváhagyta a [hézagrendezési tervet](CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md), és kimondta: kezdhető a fejlesztés). Az F0.5–F0.8 ([licenc- és méréstervek](CFA4-MEDIA-INTELLIGENCE-001-F0-5-8-LICENC-MERES-TERV-0.1.md)) jóváhagyása párhuzamosan nyitott; az F2 (magyar ASR kapu) és az F3 (modellek) ezekre épül.
**Készült:** 2026-11-24, a `main` fe96750a állapota alapján. **Tulajdonos:** ubuntuokos.
**Forma:** Markdown-fájl, nem PR (István szabálya: a tervet sosem PR-ben nyújtjuk be, hanem jóváhagyásra .md-ben).
**Alap:** [`docs/plans/CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md`](../../docs/plans/CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md) (jóváhagyott, a `main`-ben van). Ez a dokumentum **nem írja át** a FINAL 2.0-t: a célokat, a képességeket (DM-01–18, MI-01–18), a fázisokat és az elfogadási teszteket (AC-01–20) változatlanul hagyja, és ráépít egy végrehajtható ütemet, a repó mai állapotának leltárát és a döntési pontokat.

---

### 1. Fő megállapítás

1. **A Media Intelligence terv már létezik a repóban**: FINAL 2.0, jóváhagyva, a `main`-ben (#1558, 2026-11-22, a CFA4 mai szabályaihoz igazítva). Végrehajtási engedély **nincs**.
2. **Kód még nincs**: nincs `cfa4-mi-*` crate, és a `mi` PostgreSQL-séma sincs a migrációkban (`crates/store/src/migrate.rs` csak a `tasks`, `ai`, `cache` sémát hozza létre).
3. A terv több alap-összetevője **már megvan** (átirat, jelenetfelismerés, feladatsor, tároló, útválasztó, homokozó), ezért a hiányzó rész főleg az **összekötés, az index és a keresés**, nem az AI-modellek megírása.
4. Amit a feladat kulcsszavai közül kerestem (sajtófigyelés, média monitoring): **a repóban a „Media Intelligence” kizárólag a helyi multimédia-kereső és tartalomértelmező rendszert jelenti**, nem külső sajtófigyelést. Ha István sajtófigyelést is szeretne, az új hatókör (lásd D8).

### 2. Mi van már a repóban (leltár)

#### 2.1 Tervek és döntések

| Forrás | Mit mond a Media Intelligence-ről |
|---|---|
| `docs/plans/CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md` | A teljes terv: 18 CFA3-képesség, 18 funkció, 15 logikai modul, séma, keresés, graph, Qt6 UI, fázisok F0–F5, 20 elfogadási teszt, 20 munkacsomag. Fejlesztés NINCS engedélyezve. |
| `docs/plans/CFA4-TASKSTORE-PG-001.md` §4 | A `mi` séma és a pgvector: `mi.asset`, `mi.segment`, `mi.transcript`, `mi.tag`, `mi.embedding_model`, `mi.embedding`; modellenkénti részleges HNSW; indexelés `tasks` feladatként (P2/P1). Ütemlépés: **PG-4**. |
| `docs/plans/CFA4-DATA-PG-001-1.0.md` §4.5 | A `mi` séma részletes oszlopai, `mi.project_link`, `mi.face_consent`, D-6 (modellenkénti DDL futásidőben, `SET ROLE cfa4_owner_mi`). |
| `docs/adr/ADR-0006-backlothub-postgresql.md` | PostgreSQL 18 + pgvector a `cfa4` klaszterben, `cfa4-store`. |
| `docs/plans/CFA4-AI-MODEL-TRAINING-001.md` | D5: a Media Intelligence hivatkozása; TR-F10 integráció (magyar lekérdezés-értelmezés, metaadat). Az `mi` séma függőség (PG-4). |
| `docs/gaps.md` G12, `docs/target-app-parity.md` | „media-intelligence search” hiányzó funkcióként. |
| `docs/plans/OBJECT-MASK-PLAN-001`, `CFA4-VIDEO-EXTERNAL-SOURCES-001`, `CFA4-GREENSCREEN-…`, `CFA4-VVC-PLAN-001`, `CFA4-DNEG-…` | Mellékes említések (objektumcímkék, forrásnyilvántartás), nincs önálló MI-követelmény. |

#### 2.2 Kód, amire építeni lehet

| Összetevő | Hely | Állapot (a README/kód alapján, mérés nélkül) |
|---|---|---|
| Beszédfelismerés, szóidők, diarizáció, VAD | `crates/speech` (`cfa4-speech`) | Whisper candle-on (feature `whisper`, alapból ki), Silero VAD, MFCC-klaszteres beszélőcímkék, előszűrő. **Magyar WER nincs mérve.** A kiadásokban az átirat ki van kapcsolva (G19). |
| Jelenethatár-felismerés | `crates/engine/src/scene_detect.rs` | Megvan, tesztekkel. |
| Objektumkövetés | `crates/objtrack` | Megvan (alap a MI-04/MI-06-hoz, nem detektor). |
| Feladatsor, ütemező, erőforrás-keretek | `crates/tasks`, `crates/store/src/tasks` | Megvan (P1/P2 osztályok, ellenőrzőpont, GPU-memória). |
| PostgreSQL-tároló, migrációk, szerepek | `crates/store` | `tasks`, `ai`, `cache` séma kész; **`mi` nincs**; pgvector-kezelés nincs. |
| Útválasztó (CPU/GPU/FFmpeg/GStreamer) | `crates/route` | Megvan. |
| Homokozó a modell-workereknek | `crates/sandbox` | Megvan (Landlock, seccomp). |
| Letöltő a modellekhez | `cfa4-fetch` (`crates/fetch-client`) | Megvan, jóváhagyásos letöltés. |
| Qt6 felület, `cfa4-cli serve` | `python/cfa4_qt/` | Megvan a keret; **MI-panel nincs**. |
| Jelenlegi keresés | `transcript.search` (`docs/transcripts.md`) | Csak kifejezés-egyezés a `.fcproj`-ban. |

#### 2.3 PR-ok, issue-k, ágak

- **#1558** (MI-PLAN, lezárva/beolvasztva): a FINAL 2.0 a repóban. **#1564** (nyitott „Gazda:” issue): a #1558, #1561 és az AI_modules #58 átadása; a #1558 azóta beolvasztva.
- **#1656** (nyitott): AI-TRAIN D5 hivatkozás a Media Intelligence tervre.
- **#710/#711**: PG-0 és AI-TRAIN (PostgreSQL-adatréteg).
- **Ágak:** nincs `mi`/`media-intelligence` nevű fejlesztési ág; nincs nyitott MI-implementációs PR.

#### 2.4 Referenciabemenetek az FA3/CFA3 docs mappákból (kereséshez kapcsolódó leírások)

**Státusz:** István kérésére (2026-11-24) kigyűjtve a `ubuntuokos/Final-Architecture-v3.0` `docs/` és a `ubuntuokos/CFA3-CinenemFoundArchitecture3` `docs/` mappájából. **Csak referencia, nem bizonyíték és nem követelmény**: a fájlok maguk is „nincs fizikai megvalósítás ellenőrizve” jellegű tervek, a CFA4 szabályai (VISION, AGENTS.md) felülírják őket. A ChatGPT-hivatkozásokból és a belőlük érkezett feltöltésekből semmi nem került át. A CFA3 `docs/` mappában keresési tartalom nincs (csak irányítási és donor-dokumentumok).

| Forrás (FA3 `docs/`) | Mit mond a kereséshez | Hasznosítás a CFA4-ben |
|---|---|---|
| `FA3-KNOWLEDGE-HYBRID-RETRIEVAL-001.md` | Lánc: RetrievalPlan → szolgáltató → jelölthalmaz → bizonyíték-fúzió → RetrievalTrace. A multimodális bemenet SourceRegion, MediaSegment, TemporalSpan, CrossModalRelation rekordokra vetül; a bináris média az artifact-tárban marad. | Egyezik a FINAL 2.0 §7 (strukturált terv, bizonyíték) és §6 (szegmens/időhorgony) gondolatával; az F0.4 sémajavaslat nevezéktani összevetése. |
| `shared-module-pattern-donor-catalogue.md` (Knowledge Retrieval, Multimodal Source) | Forrástudatos RAG, beágyazás, hibrid keresés, újrarangsorolás, provenance; eredeti + származtatott reprezentációk időbeli illesztéssel. **Elvetett hibák:** rögzített globális chunk-méret/top-k; generáló modell beágyazásként; „videóértés” egyetlen középső képkockából; a natív hangút és az átiratból származót össze kell tartani külön; a modell-kimenet nem futtathat parancsot; a prompt-injection-jelzés nem ad jogosultságot. | F0.6 benchmark és F3 vizuális index tervezési ellenőrzőlista (nincs fix top-k; videóhoz többképkockás mintavétel; külön hang- és átirat-út). |
| `production-import-selective-donor-research-2026-09-29.md` | Az eredeti nyelvű átirat forráshoz kötött, külön verziózott köztes adat; közös szegmensazonosítók; szó/cue/időkód-illesztés előzi meg a fordítást; a kimentett állókép megtartja a forrás PTS-ét és a racionális időalapot. | Egyezik a FINAL 2.0 §6 Tick/PTS elvével; F1 anchor- és időalap-terv. |
| `obsidian-integration.md` | Az index, a darabok (chunk) és a beágyazások **újraépíthető, származtatott vetületek**, nem hiteles adat. Indexelés: tartalomhash, chunk/beágyazás-lineage, tombstone; kötelező időszakos teljes egyeztetés (a figyelő csak trigger); hiányos metaadat fail-closed. | Egyezik a `mi` séma „tisztán származtatott” elvével; F1 újraindexelési és tombstone-szabályok. |
| `pageindex-mcp-current-host.md` | Dokumentumindex/-lekérés szolgáltatói felület (metaadat, struktúra, oldaltartalom); a felhős szolgáltató feltöltése kifejezett jóváhagyáshoz kötött. | Csak minta a Document Bridge-hez (F4); a CFA4 offline-first, felhős út nem része. |
| `donor-change-history-specifications-2026-10-02.md` | Provenance/lineage referenciák (SLSA, in-toto, OpenTelemetry, OpenLineage); explicit forrás→cél lineage, nem „mindenki mindenkivel” élek. | F0.4 provenance-osztályok és `evidence` tábla tervezése; nem függőség. |
| `donor-odbc-sql-vector-media-2026-09-29.md`, `github-video-editor-and-clip-donor-curation-2026-09-28.md` | Csak donor-nyilvántartás (kódot nem lehet átvenni jóváhagyás nélkül; több AGPL, csak minta). | Nem használjuk; a CFA4 licencszabályai (AGENTS.md) az irányadók. |

### 3. Hézagok és ellentmondások (amit a végrehajtás előtt rendezni kell)

> **Elfogadva (István, 2026-11-24):** a H1–H10 hézagokra adott javaslatok elfogadva.


| # | Hézag | Hatás | Javasolt kezelés |
|---|---|---|---|
| H1 | ~~CFA3-szerződések rögzítése~~ **Törölve (István, 2026-11-24):** a ChatGPT-eredetű források nem használhatók; a DM-01–18 csak a repóbeli FINAL 2.0 szövegéből él tovább, külső forrásra hivatkozás nélkül. | – | – |
| H2 | A FINAL 2.0 sémacsoportjai (graph, documents, evidence, revisions, collections, feedback) **nincsenek** a TASKSTORE/DATA-PG `mi` sémában. | A séma bővítése a DATA-PG projektet érinti. | F0.4: sémabővítési javaslat, egyeztetés a DATA-PG-vel (coordination §2.8). |
| H3 | A FINAL 2.0 15 `cfa4-mi-*` modulja logikai felosztás; a meglévő crate-ek (`speech`, `objtrack`, `store`, `tasks`, `route`, `sandbox`) részben ugyanazt fedik. | Felesleges új crate-ek, rétegsértés. | F0.3: crate-térkép `cargo xtask layers` szerint, §4.2 javaslata. |
| H4 | **Nincs magyar benchmark** (ASR WER, lexikai és szemantikus Recall@K). A FINAL 2.0 célszámai „nem mért tények”. | Nem lehet kapukat zárni. | F0.6: korpusz és mérési módszer, referenciagépen. |
| H5 | Az átirat a kiadásokban ki van kapcsolva (G19); a Whisper candle-on CPU-n lassú lehet nagy anyagon. | Az L1 index költsége ismeretlen. | F0.6 mérés a referenciagépen; a modell nem csomagolt, a felhasználó tölti le. |
| H6 | A pgvector-kezelés a `cfa4-store`-ban hiányzik (bővítmény-ellenőrzés, `halfvec`, modellenkénti index). | PG-4 előfeltétel. | F1, a PG-4 lépésnél (csak az `mi` séma kapja a D-6 szerinti jogkiterjesztést). |
| H7 | Nyitott kérdés a `.fcproj`-ban: van-e **stabil projektazonosító** (DATA-PG 4.5, `mi.project_link`). | Projektközi keresés (MI-13), jogosultság. | F0.4 kérdése a DATA-PG projekthez. |
| H8 | A **többfelhasználós jogosultság** a BacklotHub-bal együtt dől el (FINAL 2.0 §11, [nyitott]). | AC-14 részben függ tőle. | Első kiadás: egy helyi klaszter, projektizoláció; a tenant-szint későbbi döntés (D5). |
| H9 | Az ACS-erőforráskezelő specifikációja nincs a repóban (DATA-PG 4.5 is [nyitott]-nak jelöli). | A VRAM/RAM-keretek forrása homályos. | A `cfa4-tasks` jelenlegi erőforrás-keretét használjuk; az ACS-hivatkozást F0 tisztázza. |
| H10 | **Szabályütközés a tervek helyére:** coordination.md §2.11 szerint a CFA4-tervek helye `docs/plans/`, PR-rel; István szabálya szerint a tervet jóváhagyásra .md-ben adjuk, nem PR-ben. | Ellentmondó eljárás. | Ez a dokumentum István szabálya szerint .md-ben készült. Jóváhagyás után a `docs/plans/`-ba kerülés külön tulajdonosi kérdés (D7). |

### 4. Javasolt végrehajtási terv

#### 4.1 Elvek (a FINAL 2.0-ból, változatlanul)

Offline-first; CPU-only kötelező, GPU/NPU opcionális és gyártófüggetlen; magyar elsőbbség; nem destruktív; a `mi` séma tisztán származtatott adat (a `.fcproj` nyer); az AI-worker nem írhat autoritatív adatot; a keresés nem függ kötelező LLM-től; a UI és a kodekvalidáció elsőbbséget élvez, a MI nem blokkolhatja a korai kiadást. AGENTS.md §0 (nincs összeomlás): minden bemenet ellenséges, `Result` mindenhol, hostile-teszt az új parancsokra.

#### 4.2 Crate-térkép (javaslat, F0.3-ban véglegesítendő)

A cél: a 15 logikai modul közül minél kevesebb új crate. Javaslat:

| Felelősség | Hova kerül |
|---|---|
| ASR, szóidők, beszélők (`mi-speech`) | meglévő `cfa4-speech`; az MI csak adapter |
| Jelenet (`mi-vision` egy része) | meglévő `scene_detect`; embedding/OCR/objektum külön worker |
| Tárolás, migráció, indexgeneráció (`mi-storage`) | `cfa4-store`, új `mi` migrációk |
| Indexer, ütemező, checkpoint (`mi-indexer`) | `cfa4-tasks` feladatfajta (`kind = index`) |
| Modellek, erőforrás (`mi-models`) | meglévő modellkezelő (ADR 0008) és `cfa4-tasks` keretek |
| Mag, API, lekérdezés, keresés, provenance, revízió | **egy új crate: `cfa4-mi`** (belső modulokkal; később bontható, ha a rétegszabályok megkövetelik) |
| Gráf, Document Bridge | F4-ben; először PostgreSQL kapcsolattáblák, külön crate csak szükség esetén |
| Qt6 panel (`mi-qt`) | `python/cfa4_qt/` (nem Rust crate) |

Minden hozzáférés a motor parancsain át (`cfa4-cli serve`), minden widget automatizálási azonosítóval (CLAUDE.md: „everything is a command”, „everything is agent-drivable”).

#### 4.3 Fázisok

A FINAL 2.0 F0–F5 fázisait követjük; a méretezés relatív (S ≈ napok, M ≈ 1–2 hét, L ≈ több hét), **becslés, nem mérés**.

**F0 — Audit, szerződések, benchmark (kapu: G0)** — csak dokumentáció és mérés, fejlesztői kód nincs.

| ID | Feladat | Kimenet | Méret |
|---|---|---|---|
| F0.1 | ~~CFA3-szerződések rögzítése~~ **Törölve** (István, 2026-11-24). Helyette lásd a 2.4 pontot: az FA3/CFA3 docs kereséshez kapcsolódó leírásai csak referenciabemenetek, az F0.2 leltár része. | – | – |
| F0.2 | CFA4 komponensleltár (DEV-01): ez a terv 2.2. pontjának mélyítése, a tényleges API-k és hiányok; a 2.4 pont referenciabemeneteinek leképezése a `mi` sémára | leltár a `docs/`-ban | S |
| F0.3 | Crate-térkép és rétegellenőrzés (H3) | döntésjegyzék, `cargo xtask layers` szerint | S |
| F0.4 | `mi` sémabővítés javaslata (H2, H7) a DATA-PG-vel egyeztetve | séma-javaslat, nyitott kérdések listája | M |
| F0.5 | Modelljelöltek licenc- és forrásellenőrzése (FINAL 2.0 §5): minden modellnél `code/dependencies/weights/dataset` | licenctáblázat, AGENTS.md szerint | M |
| F0.6 | **Magyar benchmark** (H4, H5): korpusz, mérési módszer, referenciagépes alapmérés (ASR WER, lexikai és szemantikus Recall@K, p95 keresési idő) | benchmark-leírás és alapmérés; a FINAL 2.0 §13 célszámai ellenében | M–L |
| F0.7 | Magyar lekérdezés-feldolgozás kutatása: ragozás, ékezet nélküli alak, szinonima (pl. szótövezés vagy lexikai index), filmes szakkifejezések | döntési javaslat a „magyar lexikai réteg”-ről | M |
| F0.8 | Fizikai tesztek tervezése (referenciagép, CPU-only futás); kihagyott fizikai teszt a `deferred-physical-tests.md`-be (coordination §2.14) | tesztterv | S |

**G0 kapu:** a megvalósítási szerződések jóváhagyhatók; a tulajdonos jóváhagyja az F1-et.

**F1 — Stabil indexalap (kapu: G1):** canonical ID és anchorok (DM-02, DM-06, DM-07), `mi` migrációk és pgvector-kezelés (PG-4), metaadat-index (L0, MI-01), importált feliratok indexelése, jogosultság és provenance-osztályok, inkrementális újraindexelés (DM-12), egységes Universal Search API és CLI. Kimenet: metaadat- és szövegkeresés CLI-ből, `Tick` időalappal, VFR-helyességgel (AC-13).

**F2 — Első kiadható képesség (kapuk: G2/G3):** magyar ASR → átirat-index (L1), jelenetek, magyar lexikai keresés (AC-01–03), Qt6 dokkolható panel, Source Monitor/Timeline ugrás (AC-12), gyűjtemények és találatátadás (DM-16/17), revíziók (DM-09). **Ez a javasolt első önállóan kiadható szint** (FINAL 2.0 §1).

**F3 — Vizuális és hang (kapu: G4):** szöveg- és képbeágyazás (modellenkénti HNSW), CLAP-típusú hangkeresés, OCR, objektumok (Apache/MIT detektor az alap; AGPL-es YOLO csak opcionális külön worker), automatikus címkék, duplikáció. Modellek a felhasználó letöltésével; arcbeágyazás alapból kikapcsolva.

**F4 — Dokumentum és gráf (kapu: G5):** Document Bridge (forgatókönyv, shotlista, SRT/VTT/ASS, EDL/OTIO, PDF/DOCX), tudásgráf PostgreSQL-táblákban, összetett lekérdezés (`AND/OR/NOT/BEFORE/AFTER/OVERLAPS/WITHIN`), compare/diff.

**F5 — Kiadás (kapu: G6):** CPU/GPU-fallback (AC-10/11), VFR-regresszió, biztonság és homokozó, csomagok (.deb, AppImage, Flatpak, tar.gz), Wayland- és X11-ellenőrzés.

#### 4.4 Javasolt szeletelés a PR-okhoz (csak jóváhagyás után)

Egy PR = egy téma, az F0 dokumentum-PR-jai külön, a kód csak G0 után: `MI-F0.x` dokumentumok → `MI-F1.x` migráció + `cfa4-mi` váz → `MI-F1.x` ID/anchor → … Minden commit egy feladatazonosítóval; a nagy PR-ok szétválasztva; a `Cargo.toml`/`Cargo.lock` és az `i18n/*.tsv` közös fájloknál csak a saját sor. CodeRabbit csak ott kell, ahol a coordination §2.9 kockázatosnak mondja (pl. `crates/platform`, kodek-crate, szabályfájl, CI).

### 5. Elfogadás és mérés

- Elfogadási tesztek: AC-01–AC-20 változatlanul (FINAL 2.0 §13). A célszámok (lexikai Recall@10 ≥95%, szemantikus ≥85%, vizuális ≥80%, magyar tiszta WER ≤15%, p95 ≤2 s) **induló célok**; F0.6 mérése után kell megerősíteni vagy módosítani, tulajdonosi jóváhagyással.
- Mérés a referenciagépen (`docs/development/reference-machine.md`), CPU-only futással is. Lejátszás és render képkockaideje nem romolhat az indexelés alatt (a nem Rust komponensekre vonatkozó szabály).
- Minden crash-javítás regressziós teszttel; az új parancsok ellenséges paraméterteszttel; az elemzők mutációs fuzz-teszttel (AGENTS.md §0.8).

### 6. Kockázatok

| Kockázat | Hatás | Kezelés |
|---|---|---|
| Magyar ASR/szemantikus minőség elmarad a célszámtól | AC-02/03 nem teljesül | F0.6 korai mérés; célszám módosítása csak jóváhagyással |
| A 12 GB VRAM / 16 GB RAM alsó határ miatt kevés felhasználó fut AI-t | szűk felhasználói kör | az L0–L1 (metaadat, beszéd, szöveg) CPU-n is működjön; „az AI alsó határ alatt a CFA4 többi része fut” |
| HNSW-index memóriaigénye a 16 GB-os gépen | OOM, lassulás | a keret a `cfa4-tasks` erőforrás-kezelőjén át, részleges (modellenkénti) index |
| Sémabővítés ütközik a DATA-PG projekttel | csúszás | F0.4 egyeztetés, döntés a coordination-logba |
| A MI elviszi az erőforrást a szerkesztéstől | rossz szerkesztési élmény | P2 osztály, szüneteltetés, a UI elsőbbsége |

### 7. Döntési pontok (D1–D8: István 2026-11-24-én az ajánlás szerint elfogadta; D7: a terv marad .md fájl, `docs/plans/`-ba nem kerül; D8: sajtófigyelés nincs a hatókörben)

| ID | Kérdés | Ajánlás |
|---|---|---|
| D1 | Jóváhagyod-e ezt a végrehajtási tervet, és azt, hogy **csak az F0** (dokumentáció és mérés, kód nélkül) induljon el? | Igen: az F0 kockázatmentes, a kód G0 után külön jóváhagyással. |
| D2 | ~~Az F0.1 azonnal induljon~~ **Visszavonva** (István, 2026-11-24): az F0.1 törölve. | – |
| D3 | Az első kiadható szint legyen az **F2** (magyar metaadat-, beszéd- és szövegkeresés + Qt6 panel), a vizuális/hang/OCR csak F3-tól? | Igen, ahogy a FINAL 2.0 §1 is mondja. |
| D4 | Egy új `cfa4-mi` crate belső modulokkal, a 15 külön crate helyett? | Igen; később bontható. |
| D5 | Az első kiadásban egy helyi klaszter és projektizoláció legyen, a tenant-szintű jogosultság a BacklotHub döntéséig maradjon [nyitott]? | Igen. |
| D6 | A modell-licenc szigora: a FINAL 2.0 szerint a súly- és tanítóadat-licenc a felhasználó felelőssége, rögzítve és megjelenítve; elegendő ez az F3 modelljeinél, vagy kérsz tételenkénti jóváhagyást? | Marad a FINAL 2.0 (rögzítés + egyszeri elfogadás); nem kereskedelmi *kód* tételes döntéssel. |
| D7 | Jóváhagyás után a terv kerüljön-e a `docs/plans/` mappába (a coordination §2.11 ezt írja elő, PR-rel), vagy maradjon .md-fájl? | Te döntesz; a §2.11 szerinti áthelyezéshez külön, a te jóváhagyásoddal készülő PR kell. |
| D8 | A „sajtófigyelés/média monitoring” (külső, hír- és sajtóforrások figyelése) hozzátartozik a hatókörhöz? | Nem: a FINAL 2.0 offline-first, a külső forrás ellentmond az „adat nem hagyja el a gépet” elvnek; külön projekt lehet. |

### 8. Következő lépések jóváhagyás után

1. István jóváhagyja (D1–D8): ezzel az F0 indulhat.
2. F0.2–F0.8 a jóváhagyott sorrendben, egy-egy dokumentum-PR-ral a coordination.md szerint („Ready for review”, nem én olvasztom be; a „Gazda:” issue az F0 PR-okkal).
3. **G0 teljesült** (István, 2026-11-25): az F1 indulhat, a hézagrendezési terv szerinti crate-térképpel (R3) és médiaazonosítóval (R1). A **Whisper kiadhatósága (G19) az elejére kerül** (R5). A FINAL 2.0 §14 munkacsomagjai közül először a P0-k (DEV-03, DEV-04, DEV-05, DEV-08) indulnak, egy PR = egy téma.

### 9. Összevetés az eredeti FINAL DRAFT 2.0 szöveggel (István beillesztése, 2026-11-24)

István beillesztette az eredeti, 2026-10-31-i „FINAL DRAFT 2.0 – jóváhagyásra” szöveget, és kérte a teljes anyag újraelemzését. Az összevetés a beillesztett szöveg és a repóbeli `CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md` **kézi, szakaszonkénti olvasásán** alapul (nem gépi diff).

**Eredmény:** a beillesztett szöveg **tartalmilag azonos** a repóbeli FINAL 2.0-val. A célok, az MI-01–18, a DM-01–18, a 15 logikai modul, a séma, a keresési terv, a graph, az F0–F5 fázisok, az AC-01–20 tesztek, a G0–G6 kapuk és a DEV-01–20 munkacsomagok megegyeznek. Az eltérések kizárólag a 2026-11-22-i igazításból (FINAL 2.0 §18) származnak. **Új követelmény vagy új képesség a beillesztett szövegben nincs**, ezért ez a terv nem módosul tartalmában.

| Téma | Beillesztett (2026-10-31) | Repóbeli FINAL 2.0 / ez a terv | Következmény |
|---|---|---|---|
| Médiamotor | „CFA4 FFmpeg 9.0.2” mint elsődleges | saját Rust motor elsődleges, FFmpeg ≥ 9.0.2 és GStreamer kiegészítő a `cfa4-route`-on át | a repóbeli (ADR 0005) az irányadó |
| GPU | „NVIDIA opcionális” | GPU/NPU opcionális és gyártófüggetlen | AGENTS.md vendor neutrality |
| VRAM | „8 GB VRAM-on nem szabad több nagy modellt” | alsó határ 12 GB VRAM / 16 GB RAM, a 8 GB-os profil megszűnt | VISION §5 |
| Objektumdetektor | YOLO-család elsődleges jelölt | Apache/MIT detektor az alap; YOLO (AGPL) csak külön folyamatú, választható worker | licensing.md §3, 2026-11-22 |
| Python-komponensek | PySceneDetect, faster-whisper, WhisperX elsődleges | meglévő `scene_detect` és `cfa4-speech` az alap; külső jelölt csak mért előnnyel | Rust-first |
| Desktop | „KDE Plasma / Wayland” | KDE Plasma, Wayland és X11 | CFA4-QT6-FINISH-001 D3 |
| Csomagok | DEB, Flatpak, AppImage | + tar.gz | releasing.md |
| Idő | „PTS-hez kötött FrameAnchor” | tárolás `cfa4_time::Tick`-ben, a PTS forrásadat | CLAUDE.md (Exact time) |
| Tár | „PostgreSQL + pgvector”, séma `media_intelligence` | PostgreSQL 18, `cfa4` klaszter, `mi` séma (`cfa4-store`) | ADR 0006; DATA-PG 4.5 |
| Qt6-készültség | „kb. 53%, történeti” | nem használjuk számként | `docs/qt-parity.md` az irányadó |

**Amit a beillesztett szövegből szándékosan NEM viszünk át a repóba (AGENTS.md):**
1. **Az upstream márkaneve** (az upstream módosításának tilalma): az upstream márkanév nem szerepelhet a CFA4-ben (AGENTS.md; `python/tests/test_independence.py`). A repóbeli szöveg ezért „az upstream”-et ír. Ez a terv sem használja a nevet.
2. **A Qt6-panel szemléltető képei** (külső stock- és cikk-képek forrásmegjelöléssel): képi elemet csak nyílt licenccel és `.attribution` sidecarral lehet repóba tenni (AGENTS.md §1); a panel vázlatához saját, CFA4-ben generált tartalom kell.
3. **A „CFA3 forrásfájlok” mint szerződésforrás** (a beillesztett 2. pont): István 2026-11-24-i döntése szerint a ChatGPT-eredetű források nem használhatók. A DM-01–18 csak a repóbeli, már jóváhagyott FINAL 2.0 szövegében él tovább.
4. **A „jóváhagyom, véglegesítsd” blokk** és az eredeti beszélgetés állapotsorai: ezek a korábbi beszélgetés részei, a repóbeli FINAL 2.0 jóváhagyása ettől függetlenül érvényes.

**Megerősített elvek a beillesztett szövegből (már benne vannak a tervben):** a `NOT` feltétel csak elemzési lefedettséggel igazolható („nem igazolt” állapot); az LLM nem opcionálisan sem készíthet kontrollálatlan SQL-t; a relevanciapont nem ténybizonyosság; a három külön magyar képesség (lexikai, szemantikus szöveg, keresztmodális) külön igazolandó, egyetlen embeddingmodell nem fedi le mindhármat; a szinkron indexgeneráció-csere és a törlés/visszavonás utáni cache-érvénytelenítés; a Media Intelligence nem helyettesíti a közös Qt6/kodek/telepítési regressziót.

**Következtetés:** a terv egésze három, egymásra épülő dokumentumból áll: (1) a jóváhagyott, repóbeli FINAL 2.0 (mit építünk), (2) ez a végrehajtási terv (mire építünk, milyen sorrendben, milyen döntésekkel), (3) az F0 kimenetei (mérések, leltár, sémajavaslat). Külön, negyedik „összevont” terv nem készül, mert csak a FINAL 2.0 másolata lenne.


---

## B. FINAL 2.0 (a tulajdonos eredeti terve, a CFA4-döntésekhez igazítva)

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — FINAL 2.0

**Cím:** Media Intelligence – egységes intelligens multimédiás kereső- és tartalomértelmező rendszer  
**Projekt:** CinemaFundArchitecture4 (CFA4)  
**Dátum:** 2026-10-31 (igazítva a CFA4 akkori állapotához: 2026-11-22)  
**Státusz:** **APPROVED / FINAL 2.0**  
**Jóváhagyás:** A felhasználó a `FINAL DRAFT 2.0` teljes tervét kifejezetten jóváhagyta.  
**Végrehajtási korlát:** **A fejlesztés és a telepítés NINCS engedélyezve, NEM indulhat el.** Ez kizárólag a terv dokumentációs véglegesítése.  
**Módosítási szabály:** az upstream nem módosítható; későbbi implementáció kizárólag CFA4-ben, külön végrehajtási jóváhagyással.  
**Igazítás (2026-11-22):** a tulajdonos kérésére a szöveg a 2026-10-31 óta hozott CFA4-döntésekhez igazodik. A név és a FINAL 2.0 jelölés nem változik, így a rá hivatkozó tervekhez nem kell nyúlni. Az eredeti szöveg a git-történetben van (`f70a4e4`, sha256 `2ce3a2db…fb06d`). A módosítások listája a 18. pontban.

### 1. Cél és hatókör

A CFA4 önálló, újrahasznosítható Media Intelligence szolgáltatást kap. Magyar nyelven és többnyelvű környezetben kereshet videókban, jelenetekben, beszédben, hangeffektekben, objektumokban, metaadatokban és kapcsolt produkciós dokumentumokban. A keresési infrastruktúra a Media Bin, Timeline, Source Monitor, feliratozó, Story/Shot és kapcsolódó modulok közös szolgáltatása lesz.

**Alapelvek:** offline-first; CPU-only kötelező; GPU/NPU opcionális és gyártófüggetlen (`cfa4-route`); nem destruktív; magyar nyelvi elsőbbség; különálló, cserélhető AI-modellek; igazolt források és eredetkövetés; jogosultságszűrés; nincs kötelező felhő vagy második autoritatív adatbázis.

**Kiadási elv:** a teljes Media Intelligence nem előfeltétele a CFA4 kezdeti terjesztésének. Magyar metaadat-, beszéd- és szövegkeresés + Qt6 integráció az első önállóan kiadható szint, megfelelő tesztek után.

### 2. CFA3-ból adaptált képességek

A CFA3 Document Manager / Document Fabric / Source Manager / Knowledge Fabric tervei *tervezési források*, nem bizonyítottan kész szoftverek. Az átvétel szerződés- és képességadaptáció, nem upstream kódmásolás. A CFA3 tároló hamarosan lekerül a GitHubról; a felhasznált szerződéseket az F0 a CFA4 `docs/` alá rögzíti, mielőtt a forrás elérhetetlenné válik.

| ID | Képesség | CFA4 szerep | Fázis |
|---|---|---|---|
| DM-01 | Universal Search | Közös multimédiás kereső API | F1 |
| DM-02 | Canonical Document/Source ID | Tartós média- és forrásazonosítók | F0 |
| DM-03 | Full-text Search | Átirat, felirat, OCR, dokumentumszöveg | F1 |
| DM-04 | Metadata & Index | Formátum, kamera, projekt, dátum, tagek | F1 |
| DM-05 | Semantic Search / RAG | Természetes nyelvű keresés | F2–F4 |
| DM-06 | Structural Anchors | Frame-, idő-, szó-, dokumentumhivatkozás | F0 |
| DM-07 | Provenance | Források és modellkimenetek eredete | F0 |
| DM-08 | Permission-aware Retrieval | Projektjogosultságok | F1 |
| DM-09 | Revision Management | Index- és dokumentumrevíziók | F2 |
| DM-10 | Auto Tagging | Jelenet-, objektum- és hangcímkék | F3 |
| DM-11 | Deduplication | Azonos/közel azonos médiák | F3 |
| DM-12 | Change Intelligence | Inkrementális újraindexelés | F1 |
| DM-13 | Knowledge Graph | Média/dokumentum/gyártás kapcsolatok | F4 |
| DM-14 | Structured Extraction | Script, shotlist és gyártási adatok | F4 |
| DM-15 | Compare / Diff | Átirat, felirat, metaadat változásai | F4 |
| DM-16 | Collections / Attachments | Médiagyűjtemények és kapcsolatok | F2 |
| DM-17 | Cross-application Handoff | Más CFA4-moduloknak találatátadás | F2 |
| DM-18 | Content Provenance Classification | Emberi/AI/gépi adat eredete | F1 |

### 3. Funkcionális követelmények

| ID | Funkció | Példalekérdezés |
|---|---|---|
| MI-01 | Metaadatkeresés | 2024-es 4K felvételek |
| MI-02 | Beszédkeresés | „holnap találkozunk” |
| MI-03 | Magyar szemantikus keresés | beszélgetés a költségvetésről |
| MI-04 | Objektumkeresés | piros autó az utcán |
| MI-05 | Jelenetkeresés | esős, éjszakai város |
| MI-06 | Mozgás/esemény | valaki kiszáll az autóból |
| MI-07 | Hangeffekt | eső és mennydörgés |
| MI-08 | OCR | Budapest felirat a képen |
| MI-09 | Beszélőszűrés | második beszélő mondatai |
| MI-10 | Hasonlósági keresés | referencia-képkockához hasonló |
| MI-11 | Multimodális keresés | autó + eső + beszéd |
| MI-12 | Dokumentum–média kapcsolat | forgatókönyv 12. jelenete |
| MI-13 | Projektközi keresés | összes drónfelvétel |
| MI-14 | Eseménysorrend | ajtócsapódás, utána lépések |
| MI-15 | Negatív feltételek | ember nélküli tájak |
| MI-16 | Referenciaalapú keresés | hasonló hangminta |
| MI-17 | Forrásalapú keresés | ember által ellenőrzött jelenetek |
| MI-18 | Revíziós keresés | utolsó index óta változott |

**Magyar nyelv:** beszédfelismerés, ragozás, ékezet nélküli alakok, szinonimák, filmes szakkifejezések, kevert nyelv, többnyelvű tartalmak magyar lekérdezése, időbeli/logikai kifejezések. A lexikai, szövegszemantikus és keresztmodális minőség külön benchmarkot kap. A hiányra vonatkozó `NOT` feltétel csak elemzési lefedettséggel igazolható.

### 4. Modularchitektúra

**Felső szint:** CFA4 Qt6 alkalmazások (`cfa4-cli serve`-en át) → Universal Search API → Rust Media Intelligence Core → AI-adapterek (a CFA4-AI_modules ADR 0008 AI-rétege) és Media Knowledge Layer → PostgreSQL/pgvector (`cfa4-store`) + a CFA4 médiamotorja (saját Rust motor elsődlegesen; FFmpeg ≥ 9.0.2 és GStreamer kiegészítőként a `cfa4-route` útválasztón át, ADR 0005).

**Logikai modulok:** az alábbi 15 modul felelősségi felosztás, nem kötelező crate-lista. A crate-határokat az F0 dönti el a rétegszabályok (`cargo xtask layers`) és a meglévő crate-ek (`cfa4-store`, `cfa4-tasks`, `cfa4-route`, `cfa4-speech`, `cfa4-objtrack`, `cfa4-sandbox`) alapján; ahol meglévő crate lefedi a felelősséget, nem készül új.

| Modul | Felelősség |
|---|---|
| `cfa4-mi-core` | Modul- és feldolgozási életciklus |
| `cfa4-mi-api` | Közös kereső API, jogosultság, bizonyíték |
| `cfa4-mi-indexer` | Indexelés, job scheduler, checkpoint |
| `cfa4-mi-query` | Magyar nyelvű lekérdezés strukturálása |
| `cfa4-mi-search` | Hibrid lexikai/szemantikus keresés |
| `cfa4-mi-vision` | Jelenet, objektum, OCR, vizuális embedding |
| `cfa4-mi-speech` | ASR, időzítés, beszélők |
| `cfa4-mi-audio` | Hangesemények és audioembedding |
| `cfa4-mi-storage` | SQL, migráció, indexgeneráció |
| `cfa4-mi-knowledge` | Tudásgráf, dokumentumkapcsolatok |
| `cfa4-mi-provenance` | Bizonyítékok és eredetkövetés |
| `cfa4-mi-revisions` | Revízió és változáskövetés |
| `cfa4-mi-docbridge` | Kapcsolt dokumentumok adapterei |
| `cfa4-mi-models` | Modellek és erőforrás-felügyelet |
| `cfa4-mi-qt` | Qt6 dokkolható felület |

**Határ:** az AI-workerek csak típusos feldolgozási kimenetet adhatnak vissza; közvetlen, autoritatív projektadatbázis-írásuk tilos. A keresés nem függhet kötelező LLM-től. Az indexelés és az elemzés a közös `cfa4-tasks` feladatsorban fut (CFA4-TASKSTORE-PG-001), a workerek külön folyamatban, homokozóban (CFA4-SECURITY-001).

### 5. Technológiai jelöltek és elfogadási feltételek

| Feladat | Jelölt | Kapu |
|---|---|---|
| Média-dekódolás | A CFA4 saját Rust motorja; FFmpeg ≥ 9.0.2 és GStreamer kiegészítőként a `cfa4-route`-on át (ADR 0005) | Host-validáció |
| Jelenethatárok | A meglévő `scene_detect` (`crates/engine`); PySceneDetect módszerek / FFmpeg összevetésre | Licenc + snittteszt |
| Magyar ASR | A meglévő `cfa4-speech` (Whisper candle-on, szóidőkkel); faster-whisper / whisper.cpp alternatívaként | Magyar WER + CPU |
| Szóidőzítés | `cfa4-speech` szóidők; WhisperX, ha a magyar igazítás jobb | Magyar igazítás teszt |
| Diarizáció | A `cfa4-speech` klasszikus diarizációja; pyannote.audio | Modelllicenc + minőség |
| Kép/text | OpenCLIP / SigLIP-típusok | Magyar cross-modal benchmark |
| Objektumok | RT-DETR és más Apache/MIT detektorok; YOLO-család (AGPL-3.0) külön folyamatban futó, választható workerként (18. pont, AGPL-feloldás 2026-11-22) | Modell- és súlylicenc |
| Audio/text | LAION CLAP | Magyar hangteszt |
| OCR | PaddleOCR / kisebb CPU adapter | Magyar OCR teszt |
| Szövegembedding | Többnyelvű embedding modell | Recall@K + licencek |
| Adatbázis | PostgreSQL 18 + pgvector a `cfa4` klaszterben (`cfa4-store`, ADR 0006) | Tranzakciók, méretezés |
| ANN opció | FAISS | Csak mért szükség esetén |

**Futtatók:** Rust-first. Nem Rust (pl. Python) komponens akkor maradhat, ha nem lassítja a CFA4-et; külön folyamatban fut, és később lépésenként Rustra portolható (docs/rules/platform.md). Ahol a CFA4-ben már van képesség (`cfa4-speech`, `scene_detect`, `cfa4-objtrack`), az az alap, és a külső jelölt csak mért előnnyel váltja le.

**Modellek és licenc (2026-11-08 óta nincs fizetős rész):** a modelleket az AI_modules ADR 0008 modellkezelője kezeli, a kapuk (AI-F3–F6) szerint. A CFA4 modellt nem szállít: a felhasználó tölti le, egyszeri licencelfogadással. A súly és a tanítóadat licence a felhasználó felelőssége, de rögzíteni és megjeleníteni kell (a jegyzék négy licencmezője: `code`, `dependencies`, `weights`, `dataset`). Nem kereskedelmi súly ezért nem kizáró ok. Nem kereskedelmi vagy AGPL-es *kód* csak külön letöltött, külön folyamatban futó, választható workerként jöhet, a felület jelzésével. Nem kereskedelmi kódnál ehhez tételenként tulajdonosi döntés is kell (AI_modules ADR 0008 §8). Automatikus licencfeltételezés tilos. A konkrét modellverziók F0 során választandók ki.

### 6. Adatséma és azonosítók

**Logikai ID-k:** `ProjectID`, `MediaID`, `ContentHash`, `StreamID`, `SegmentID`, `FrameAnchor`, `TimeRangeID`, `DocumentID`, `RevisionID`, `SpeakerID`, `ModelVersionID`, `EvidenceID`, `GraphEdgeID`.

**Sémacsoportok:** `assets`, `streams`, `sources`, `locations`; `segments`, `time_anchors`, `scene_boundaries`; `transcripts`, `words`, `speakers`; `objects`, `object_tracks`, `ocr_text`; `audio_events`, `audio_segments`; `embeddings`, `embedding_models`; `graph_nodes`, `graph_edges`; `documents`, `document_anchors`, `asset_links`; `evidence`, `provenance`, `review_status`; `jobs`, `job_checkpoints`, `index_generations`; `saved_queries`, `collections`, `feedback`; `revisions`, `change_events`, `tombstones`.

**Fizikai séma:** a fenti csoportok logikai felosztást adnak. A fizikai séma a PostgreSQL `mi` sémája (CFA4-TASKSTORE-PG-001 4. pont, CFA4-DATA-PG-001 4.5), a feladatok és ellenőrzőpontok a `tasks` sémában. Ami ezen túl kell (pl. `graph_*`, `documents`, `evidence`, `revisions`), azt az F0 sémabővítésként javasolja, a DATA-PG projekttel egyeztetve (`docs/coordination.md` §2.8). Új adatbázismotor nem jöhet. A `mi` tisztán származtatott adat: ha eltér a `.fcproj`-tól, a projektfájl nyer.

Eredeti médiák a CFA4 fájlkezelésében maradnak, nem kötelező BLOB-ként SQL-be menteni. Időalap: minden tárolt időpont és szakaszhatár `cfa4_time::Tick` (egész szám). Az eredeti PTS és a racionális timebase forrásadatként megmarad, a Tickre váltás pontos racionális átváltással történik, kerekítési hiba nélkül. VFR-helyesség és timeline-leképezés kötelező. Indexgenerációk tranzakcióbiztos cseréje, változáskor célzott újraindexelés; fájlátnevezés ne váltson ki felesleges médiaelemzést.

### 7. Keresési terv és bizonyíték

Összetett lekérdezés: lexikai + szemantikus + vizuális + audio + strukturált + időbeli részfeltételek. Támogatandó `AND`, `OR`, `NOT`, `BEFORE`, `AFTER`, `OVERLAPS`, `WITHIN`. A query planner strukturált, ellenőrizhető reprezentációt adjon; az LLM ne állíthasson elő közvetlen, kontrollálatlan SQL-t. Találat: forrás, szegmens/időpont, bizonyítéktípus, modellverzió, eredet, ellenőrzési állapot, indexlefedettség és relevancia. Relevancia ≠ bizonyosság.

### 8. Media Knowledge Graph és Document Bridge

**Csomópontok:** `Project`, `Document`, `ScriptScene`, `Shot`, `Take`, `MediaAsset`, `MediaSegment`, `Object`, `Speaker`, `Transcript`, `AudioEvent`, `Location`, `Collection`.

**Élek:** `BELONGS_TO`, `REPRESENTS_SCENE`, `RECORDED_BY`, `APPEARS_IN`, `SPOKEN_IN`, `HAS_TRANSCRIPT`, `DERIVED_FROM`, `SIMILAR_TO`, `REFERENCES`, `HAS_REVISION`, `CONTAINS`.

**Document Bridge források:** forgatókönyvek, shotlisták, storyboardok, SRT/VTT/ASS, EDL/XML/OTIO, PDF/DOCX/ODT, CSV/JSON, hangjegyzetek, képek/OCR. Dokumentumot nem módosít: kereshető nézeteket és hiteles anchorokat képez. Első körben PostgreSQL kapcsolattáblák; külön graph DB csak szükség esetén.

### 9. Qt6 UI és integráció

Dokkolható Media Intelligence panel, Media Bin/Timeline kontextuális keresés, közös API és parancssoros hozzáférés. Találati bélyegkép, időtartomány, relevancia, forrás, bizonyíték, modell és indexállapot megjelenítése. Műveletek: Source Monitor megnyitás, timeline-ugrás, gyűjteménybe helyezés, feliratozó/dokumentum megnyitás, mentett lekérdezések. Más CFA4 AI-funkciók (Object Mask, Enhance Speech, Generative Extend) csak külön interfészen kapjanak szegmenshivatkozást; ezen terv nem valósítja meg őket.

### 10. Célplatform, erőforrások és indexelés

**Platform:** Ubuntu 26.04 LTS (minimumkövetelmény) és variánsok, amd64, Qt6, elsőként KDE Plasma Wayland- és X11-munkamenetben (CFA4-QT6-FINISH-001 D3), Rust, Python pip+venv (conda/mamba nélkül), PostgreSQL/pgvector. Csomagformák: DEB, Flatpak, AppImage, tar.gz. FFmpeg ≥ 9.0.2 kiegészítő háttérként (ADR 0005); a rögzített FFmpeg 9.0.2 CLI tesztorákulum marad.

**Erőforrás:** kötelező CPU-only tartalék minden funkcióhoz; GPU/NPU opcionális és gyártófüggetlen (NVIDIA, AMD, Intel; Intel NPU elsőként), a `cfa4-route` útválasztón át. Csak CUDA-n futó választható worker megengedett, ha van gyártófüggetlen párja (AI_modules ADR 0008 §8). Az AI-funkciók alsó határa 12 GB VRAM / 16 GB RAM (AI_modules ADR 0008, AI-MODEL-TRAINING D1); a 8 GB-os profil megszűnt. Referenciagép: RTX A1000 (`docs/development/reference-machine.md`). Interaktív videószerkesztés prioritása háttérindex előtt (a közös feladatsor R és P1 osztálya a P2-es indexelés előtt); a VRAM- és RAM-kereteket az ACS-erőforráskezelő adja; szüneteltetés, checkpoint, folytatás, degradált üzemmód. Nagy modellek korlátlan párhuzamos futtatása tilos.

**Indexszintek:** L0 metaadat/importált felirat; L1 jelenet és beszéd; L2 vizuális, hang és tudásgráf. Részlegesen elkészült indexeken is kereshető, jól látható lefedettségjelzéssel.

### 11. Biztonság, provenance és adatvédelem

Alapértelmezett offline üzem; engedély nélküli cloud-adatküldés tilos. Az index és a médiából készült származékok nem hagyják el a gépet (VISION 2.3); a motor nem nyit kimenő kapcsolatot, modellt csak a jóváhagyásos letöltő tölthet le (CFA4-SECURITY-001 D5). Jogosultság vizsgálata lekérdezéskor és megnyitáskor; projektizoláció. Ma egy helyi klaszter van, modulonkénti szerepekkel (CFA4-DATA-PG-001 4.1). A többfelhasználós, tenant-szintű jogosultság a BacklotHub-bal együtt dől el, ez **[nyitott]** tulajdonosi döntés. A modellworkerek külön folyamatban, homokozóban (Landlock, seccomp) futnak, csak biztonságos modellformátummal (pickle nélkül; CFA4-SECURITY-001). Arcbeágyazás csak projektenkénti, kifejezett bekapcsolással, alapból ki, egy lépésben törölhető (`mi.face_consent`). Modellek hash-, forrás- és licencellenőrzése. Prompt injectionnek ellenálló dokumentumfeldolgozás. Törlések és jogosultság-visszavonások index- és cache-invalidationje.

Provenance osztályok: `HUMAN`, `AI_GENERATED`, `AI_TRANSFORMED`, `AI_DERIVED_HUMAN_EDITED`, `SOURCE_DERIVED`, `MACHINE_EXTRACTED`, `MIXED`, `UNKNOWN`.

### 12. Fázisok és kapuk

| Fázis | Tartalom | Kimenet |
|---|---|---|
| F0 | CFA4 audit; CFA3 szerződések; licencek; magyar benchmark | G0: megvalósítási szerződések jóváhagyhatók |
| F1 | Canonical ID, adatbázis, metadata-index, ACL, Universal Search | G1: stabil indexalap |
| F2 | Magyar ASR, jelenetek, Qt6 panel, Source Monitor/Timeline | G2/G3: első kiadható képesség |
| F3 | Vizuális és hangembeddingek, OCR, objektumok | G4: AI-minőség és licenc |
| F4 | Document Bridge, Knowledge Graph, összetett lekérdezés | G5: dokumentum/média integráció |
| F5 | CPU/GPU, VFR, regresszió, csomagok, biztonság | G6: kiadási engedély |

A fázisok részben párhuzamosíthatók, de a UI készültsége, kodekvalidáció és a CFA4 fokozatos piacra vitele elsőbbséget élvez; ez a terv nem blokkolhatja a korai kiadást.

### 13. Elfogadási tesztek

| AC | Ellenőrzés |
|---|---|
| AC-01 | Magyar pontos/ragozott/ékezet nélküli keresés |
| AC-02 | Magyar ASR WER az előre rögzített korpuszon |
| AC-03 | Magyar query → idegen nyelvű releváns találat |
| AC-04 | Vizuális Recall@K |
| AC-05 | Hangesemény-visszakeresés |
| AC-06 | Strukturált és időbeli logikai feltételek |
| AC-07 | Dokumentum–média hivatkozás helyes |
| AC-08 | Provenance minden gépi találathoz |
| AC-09 | Revízió és generációbiztos újraindexelés |
| AC-10 | CPU-only végponttól végpontig |
| AC-11 | GPU-fallback adatvesztés nélkül |
| AC-12 | Qt6 Source Monitor/Timeline időpozíció |
| AC-13 | VFR/PTS és időalap pontosság |
| AC-14 | Jogosultsági izoláció/negatív tesztek |
| AC-15 | Alapkeresés offline |
| AC-16 | Indexelés megszakítás, folytatás |
| AC-17 | Duplikáció kezelése |
| AC-18 | Komponens- és súlylicencek igazolása |
| AC-19 | Host software coexistence |
| AC-20 | Média- és dokumentumfájlok sértetlensége |

**Benchmark induló célok – nem mért tények:** lexikai Recall@10 ≥95%; szemantikus szöveg Recall@10 ≥85%; vizuális Recall@10 ≥80%; magyar tiszta ASR WER ≤15%; indexelt keresés p95 ≤2 s definiált adathalmazon; nulla engedély nélküli forrásmódosítás; jogosultsági tiltások 100%. A mérési módszer és hardver/adatkészlet F0-ban véglegesítendő.

### 14. Fejlesztői munkacsomagok (még NEM indíthatók)

| ID | Cím | Prioritás |
|---|---|---|
| DEV-01 | CFA4 architektúra/komponensleltár | P0 |
| DEV-02 | CFA3 Document Fabric illesztés | P0 |
| DEV-03 | Canonical ID / anchor / provenance | P0 |
| DEV-04 | PostgreSQL + pgvector migrációk | P0 |
| DEV-05 | Indexer/checkpoint | P0 |
| DEV-06 | FFmpeg adapter | P0 |
| DEV-07 | Magyar ASR/szövegindex | P0 |
| DEV-08 | Universal Search/query parser | P0 |
| DEV-09 | Qt6 panel | P0 |
| DEV-10 | Monitor/Timeline integráció | P0 |
| DEV-11 | Vizuális index | P1 |
| DEV-12 | Audio/OCR index | P1 |
| DEV-13 | Document Bridge | P1 |
| DEV-14 | Knowledge Graph | P1 |
| DEV-15 | Revízió/change management | P1 |
| DEV-16 | Model/CPU/GPU erőforrás-kezelés | P0 |
| DEV-17 | Magyar benchmark | P0 |
| DEV-18 | Biztonság/licenc/release | P0 |
| DEV-19 | Gyűjtemények/hasonlóság | P1 |
| DEV-20 | Opcionális LLM Q&A | P2 |

### 15. Kizárások és tilalmak

Nem része: teljes CFA3 Document Manager / Office/DTP; kötelező felhő; új autoritatív DB vagy új adatbázismotor; Object Mask, Enhance Speech vagy Generative Extend funkció implementálása; Windows/macOS/Android célplatform; az upstream módosítása; modell szállítása a CFA4 csomagjaiban, vagy licenc rögzítése és felhasználói elfogadás nélküli modell; zárt (nem GPL) kód vagy plugin; fizetős rész, licenckulcs, használati korlát vagy vízjel; jogosulatlan fejlesztés, deploy vagy telepítés.

### 16. Döntés és dokumentumlezárás

**Véglegesített döntés:** CFA4 natív, Rust vezérlésű, Qt6-ból elérhető, PostgreSQL + pgvector alapú, offline-first multimédiás keresőrendszer; a CFA3 Document Fabric 18 releváns képessége adaptálva, elsődleges magyar támogatással és fokozatos kiadással.

**Dokumentációs állapot:** FINAL 2.0, jóváhagyott.  
**Fejlesztési állapot:** NOT STARTED BY THIS APPROVAL.  
**Telepítési állapot:** NOT STARTED BY THIS APPROVAL.  
**Következő végrehajtáshoz:** külön, explicit felhasználói engedély szükséges.

### 17. Hivatkozott tervforrások

- `CFA3_UJ_MEGVALOSITASI_TERV_v0_10_2026-10-09.docx`
- `CFA3_TELJES_EGYEZTETETT_MUSZAKI_TERV_MUNKAVALTOZAT_2026-10-09.md`
- `FA_FA2_FA3_CFA3_TELJES_ELERHETO_TARTALMI_GYUJTEMENY_2026-10-08.odt`
- `FA_FA2_FA3_CFA3_IDORENDI_TARTALOMJEGYZEKKEL_2026-10-08.odt`
- E beszélgetés jóváhagyott `CFA4-MEDIA-INTELLIGENCE-001 FINAL DRAFT 2.0` tervének részei.

**Megjegyzés:** E forrásokra való hivatkozás nem állítja, hogy a CFA3 moduljai elkészültek vagy a CFA4 adott komponensei jelenleg igazoltan működnek.

### 18. Igazítás a CFA4 állapotához (2026-11-22)

A tulajdonos 2026-11-22-én adta át az eredeti szöveget, és azt kérte, hogy a FINAL 2.0 ugyanazon a néven igazodjon a CFA4 azóta hozott döntéseihez, a rá hivatkozó tervek változatlanul hagyásával. A célok, a képességek (DM-01–DM-18, MI-01–MI-18), a fázisok, az elfogadási tesztek és a végrehajtási korlát nem változtak.

| Pont | Eredeti | Igazítva | Forrás |
|---|---|---|---|
| 1, 10 | GPU opcionális, opcionális NVIDIA | GPU/NPU opcionális és gyártófüggetlen, `cfa4-route` | AGENTS.md (vendor neutrality); ADR 0004 |
| 2 | CFA3 tervek mint források | A felhasznált CFA3-szerződéseket az F0 a CFA4-be rögzíti, mert a CFA3 tároló lekerül | tulajdonos, 2026-11-09 |
| 4, 5, 10 | „CFA4 FFmpeg Engine”, FFmpeg 9.0.2 célbaseline | Saját Rust motor elsődleges; FFmpeg ≥ 9.0.2 és GStreamer kiegészítő a routeren át; a 9.0.2 CLI tesztorákulum | ADR 0005; tulajdonos, 2026-10-24/25 |
| 4 | 15 `cfa4-mi-*` modul | Logikai felosztás; a crate-határokat az F0 dönti el, meglévő crate-ekre építve | `cargo xtask layers`; meglévő crate-ek |
| 4 | — | Indexelés a `cfa4-tasks` sorban, workerek homokozóban | CFA4-TASKSTORE-PG-001; CFA4-SECURITY-001 |
| 5 | Python-jelöltek elsődlegesen | Meglévő Rust képességek az alap; nem Rust komponens csak akkor maradhat, ha nem lassít | docs/rules/platform.md (2026-11-03, 2026-11-07) |
| 5 | YOLO-család jelölt | Apache/MIT detektor az alap; AGPL-es YOLO külön folyamatban futó, választható workerként | AGPL-feloldás: tulajdonos, 2026-11-22 (külön szabály-PR) |
| 5 | Kerülendő a nem kereskedelmi súlyok alapcsomagba foglalása | Modellt a CFA4 nem szállít; súly- és adatlicenc a felhasználó felelőssége, rögzítve és megjelenítve; nem kereskedelmi kód tételenkénti döntéssel | „Nincs fizetős rész”: tulajdonos, 2026-11-08; AI_modules ADR 0008 §8 |
| 5 | PostgreSQL + pgvector | PostgreSQL 18, `cfa4` klaszter, `cfa4-store` | ADR 0006; CFA4-DATA-PG-001 |
| 6 | Sémacsoportok | Logikai csoportok; fizikai séma a `mi` és a `tasks` séma, bővítés a DATA-PG projekttel egyeztetve | CFA4-TASKSTORE-PG-001 §4; CFA4-DATA-PG-001 §4.5 |
| 6 | Időalap: eredeti PTS / racionális timebase | Tárolás `cfa4_time::Tick`-ben, pontos átváltással; a PTS forrásadat marad | AGENTS.md / CLAUDE.md (Exact time) |
| 10 | KDE Plasma/Wayland elsődleges | Elsőként KDE Plasma, Wayland és X11 | CFA4-QT6-FINISH-001 D3 |
| 10 | DEB, Flatpak, AppImage | + tar.gz | docs/releasing.md |
| 10 | 8 GB VRAM-os kártya | Alsó határ 12 GB VRAM / 16 GB RAM; ACS-keretek | AI_modules ADR 0008; CFA4-AI-MODEL-TRAINING-001 D1 |
| 11 | Tenant-/projektizoláció | Projektizoláció; a többfelhasználós jogosultság **[nyitott]** (BacklotHub); homokozó, pickle nélküli modellek, arcadat hozzájárulással | CFA4-SECURITY-001; CFA4-DATA-PG-001 4.1 |
| 15 | Szerződés nélküli licencelt modell beépítése tilos | Modell szállítása tilos; licenc rögzítése és elfogadás nélküli modell tilos; zárt kód és fizetős rész tilos | docs/licensing.md 4. pont |


---

## C. F0.2 komponensleltár

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-F0-2-KOMPONENSLELTAR-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — F0.2 komponensleltár 0.1 (JÓVÁHAGYVA 2026-11-25)

**Státusz:** felmérés, István jóváhagyta 2026-11-25-én. **Nem PR, nem a repóba kerül** (István szabálya: tervek és felmérések jóváhagyásra .md-ben).
**Készült:** 2026-11-24, a `main` fe96750a állapotán, csak olvasással; kódot nem futtattam és nem módosítottam.
**Kapcsolódás:** [`CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md`](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md) F0.2 (DEV-01), a FINAL 2.0 (`docs/plans/`) alapján.
**Módszer:** crate-README-k, `lib.rs` nyilvános elemei, a `migrate.rs`, a `docs/transcripts.md` és a `docs/qt-parity.md` olvasása. Ami így nem látszik, „nem igazolt”-ként van jelölve. A „kész” szó itt azt jelenti: **a forrás alapján megvan**, nem azt, hogy mérés igazolja (VISION 2.5).

### 1. Összefoglaló

A Media Intelligence (MI) építőkockái közül **négy megvan, három részben, kettő nincs**:

| Építőkocka | Állapot | Hézag az MI szempontjából |
|---|---|---|
| Beszédfelismerés, szóidők | **megvan** (`cfa4-speech`, `transcript.*`) | magyar WER nincs mérve; átirat csak `.fcproj`-ban, nem indexben |
| Jelenethatár | **megvan** (`clip.sceneEditDetection`) | csak szerkesztési műveletként (vágás, marker), nincs index-kimenete |
| Feladatsor, ütemezés | **megvan** (`cfa4-tasks`, `tasks` séma) | `kind = index` feladatfajta nincs definiálva |
| Modellnyilvántartás, licenc | **megvan** (`ai.model`, `ai.license_acceptance`) | beágyazó modell még nincs bejegyezve |
| PostgreSQL-tároló | **részben** (`tasks`, `ai`, `cache` séma kész) | **`mi` séma és pgvector-kezelés nincs** |
| Objektumkövetés | **részben** (`cfa4-objtrack`: SORT) | csak követő; detektor nincs |
| Homokozó | **részben** (`cfa4-sandbox`) | a README szerint **még egyetlen folyamat sem alkalmazza** (motor: B3, médiahost: B4) |
| Média-azonosság | **részben** (`MediaIdentity`) | 64 bites gyors ujjlenyomat, nem kriptográfiai tartalomhash |
| Qt6 MI-panel, keresés | **nincs** | csak a Text ▸ Transcript tab és a Project lista keresése |
| Vizuális/hang beágyazás, OCR, objektumdetektor | **nincs** | modellek F3-ban, felhasználói letöltéssel |

### 2. Komponensek részletesen

#### 2.1 Beszéd (`crates/speech`, `cfa4-speech`)
- **Van:** `Transcriber` trait (mono 16 kHz bemenet, szóidős `Transcript` kimenet), `FixedTranscriber` teszthez, Whisper candle-on CPU-n (feature `whisper`, alapból ki), Silero VAD (feature `silero`, tract, a modell nem csomagolt, SHA-256-tal ellenőrzött), `prefilter` (csak beszédszakaszokat ad a Whispernek), MFCC-klaszteres beszélőcímkék (`diarize`), `word_error_rate` függvény, `models` (modellkatalógus rögzített revízióval).
- **Hézag:** a magyar WER nincs mérve a repóban (nem találtam magyar korpuszt vagy mérést); a Whisper a kiadásokban ki van kapcsolva (G19, `docs/gaps.md`); a diarizáció klasszikus MFCC-klaszterezés, pyannote-szintű minőséget nem feltételezhetünk.
- **MI-hasznosítás:** az MI-ASR adapter a `Transcriber`-re épül; a `word_error_rate` újrahasználható az F0.6 benchmarkban.

#### 2.2 Átirat és keresés a projektben (`docs/transcripts.md`, `crates/engine/src/transcript.rs`)
- **Van:** az átirat média-elemhez kötött (`Project::transcripts`, `.fcproj` v9 óta), szavanként `Tick` időkkel, beszélővel, megbízhatósággal; `transcript.generate/set/inspect/search/…` parancsok.
- **Hézag:** a `transcript.search` **kifejezés-egyezés** egy szekvencia szóindexén (kis/nagybetű és írásjel nélkül, az utolsó szó előtag lehet); nincs ragozás-, ékezet- vagy szinonimakezelés, nincs projektközi keresés, nincs rangsor.
- **MI-hasznosítás:** a `.fcproj` átirat a **hiteles forrás** (FINAL 2.0 §6: a `mi` származtatott, eltérésnél a projektfájl nyer); az indexelő ebből és az ASR-kimenetből épít.

#### 2.3 Jelenethatár (`crates/engine/src/scene_detect.rs`, `cfa4_render::scene`)
- **Van:** `clip.sceneEditDetection` háttérjobként, csökkentett méretű kockák összevetésével; az eredmény egy visszavonási lépésben vágás, alklip vagy marker.
- **Hézag:** a kimenet szerkesztési művelet, nem index-szegmens; az algoritmus a kiadott timeline-klipekre fut (szekvencia-képkockák), nem a nyers médiára.
- **MI-hasznosítás:** a `cfa4_render::scene::SceneDetector` újrahasználható az indexelőben; a jelenet-szegmenseket `mi.segment` sorokként kell kiadnia.

#### 2.4 Objektumkövetés (`crates/objtrack`)
- **Van:** SORT (IoU, magyar módszer, Kalman), determinisztikus, ellenséges bemenetre védett, csak `cfa4-geom`-függőség.
- **Hézag:** detektor nincs; az Object Mask projekt (OBJECT-MASK-PLAN-001) tulajdona, a MI csak olvasóként hivatkozhat rá (coordination §2.8).

#### 2.5 Feladatsor (`crates/tasks`)
- **Van:** osztályok (P0 interaktív, R render, P1 háttér, P2 spekulatív), erőforrás- és GPU-memória-keretek, napló, ütemező, `AiFloor`/`RamProfile` (az AI alsó határa).
- **Hézag:** az `index` feladatfajta és a hozzá tartozó ellenőrzőpont-szerkezet nincs definiálva; az indexelés „P2, kérésre P1” szabálya csak terv (TASKSTORE §4).

#### 2.6 Tároló (`crates/store`)
- **Van:** `tokio-postgres` + `deadpool`, `cfa4-db-setup` (PostgreSQL 18, `cfa4` klaszter, Unix-socket), migrációk fel- és lefelé, tranzakcióban, advisory lockkal. Sémák: **`tasks`, `ai`, `cache`**. `ai.model` (egy modellnyilvántartás: sha256, család, revízió, négy licencmező, állapot), `ai.model_use`, `ai.license_acceptance`, `ai.job`.
- **Hézag:** **nincs `mi` séma**, nincs pgvector-ellenőrzés, `halfvec`, modellenkénti részleges HNSW-index, nincs `cfa4_owner_mi` szerep (DATA-PG D-6). A szerkezet viszont adott: egy migráció tulajdonos komponensenként (PG-001 §6).

#### 2.7 Útválasztó és homokozó (`crates/route`, `crates/sandbox`)
- **Van:** `cfa4-route`: család-alapú táblázat (`display`, `codec_*`, `ai`, `compute`), eszközleltár (GPU/NPU/CPU), előnyök, döntés indoklással. `cfa4-sandbox`: Landlock + seccomp profilok folyamatfajtánként.
- **Hézag:** a homokozó README-je szerint **még egyetlen folyamat sem alkalmazza** (a motor B3, a médiahost B4 fázisban). Ezért az MI AI-workerei **nem támaszkodhatnak** a homokozóra, amíg az B3-ig el nem készül: ez **függőség** az F3-hoz (modellworkerek), nem F1/F2-höz.

#### 2.8 Média-azonosság (`crates/project`, `MediaIdentity`)
- **Van:** a hivatkozott fájl méretét és egy gyors, 64 bites ujjlenyomatot (méret + az első és az utolsó MiB hash-e) őrzi az importáláskor; relinkeléshez szolgál.
- **Hézag:** a FINAL 2.0 `ContentHash`-e és a DATA-PG `mi.asset(hash_alg, content_hash)` kulcsa **erősebb azonosítót** feltételez. A 64 bites részleges ujjlenyomat ütközhet (különböző fájlok, azonos eleje és vége), ezért önmagában nem elég `UNIQUE` kulcsnak. Stabil **projektazonosítót** (`project_id`) a `crates/project/src/lib.rs`-ben nem találtam (DATA-PG 4.5 is nyitottnak jelöli).

#### 2.9 Qt6 felület (`python/cfa4_qt/`)
- **Van:** Text ▸ Transcript és Captions tab (`panels/text.py`), Project lista (`panels/project.py`, `media_browser.py`), `tasks.py` panel, Source Monitor/Timeline (`monitor.py`, `timeline.py`), `control.py` (automatizálás), parancs-alapú vezérlés a `cfa4-cli serve`-en át.
- **Hézag:** **MI-panel nincs**; a keresés a Project listában szűrő, nem index.

### 3. Hézaglista az F0 további lépéseihez

| # | Hézag | Súly | Hova kerül |
|---|---|---|---|
| L1 | `mi` séma, pgvector, `cfa4_owner_mi`, `kind = index` | F1 előfeltétel | F0.4 sémajavaslat |
| L2 | Erős tartalomhash és stabil `project_id` hiánya | **F1-et érintő döntés** | F0.4; kérdés a DATA-PG projektnek (coordination §2.8) |
| L3 | Magyar WER és Recall@K mérés nincs | F2 kapu (G2) | F0.6 |
| L4 | `transcript.search` csak kifejezés-egyezés | F2 | F0.7 magyar lekérdezési réteg |
| L5 | Homokozó nem alkalmazott | F3 függőség | F0.5 licenc-/biztonsági ütemezés, SECURITY-001 B3 követése |
| L6 | Beágyazó, OCR, hangmodell nincs bejegyezve az `ai.model`-ben | F3 | F0.5 |
| L7 | Scene detect csak szerkesztési művelet | F2 | F0.3 crate-térkép |
| L8 | Whisper a kiadásokban ki van kapcsolva (G19) | F2 kiadhatóság | F0.6; kérdés a kiadási tervnek |

### 4. Amit nem vizsgáltam (nyitott)

- A `cfa4-fetch` modellletöltő és a modellkezelő (CFA4-MODEL-MANAGER-001) tényleges állapota: csak a README-hivatkozásból ismert.
- A CFA4-AI_modules tároló ADR 0008 AI-rétege és a worker-protokoll: ez a munkamenet csak a CFA4 tárolót olvasta.
- A tényleges teljesítmény (Whisper CPU-sebesség, index-építési idő, memória) a referenciagépen: **mérés nem történt** (F0.6).
- Az ACS-erőforráskezelő specifikációja (a repóban nincs).

### 5. Javaslat

1. Hagyd jóvá ezt a leltárt (vagy jelezd a kifogást).
2. Folytassam az F0.3-mal (crate-térkép, `cargo xtask layers` szerint) és az F0.4-gyel (`mi` sémabővítés). **Az L2 (tartalomhash és `project_id`) döntést igényel tőled, mert a DATA-PG projektet érinti.** Az F0.4-ben három változatot írok le, ajánlással.
3. Ezek is .md fájlok maradnak jóváhagyásra; a repóba semmi nem kerül, amíg nem engeded.


---

## D. F0 hézagrendezés

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — Hézagrendezési terv 1.0 (F0.3 + F0.4, VÉGLEGES, JÓVÁHAGYVA 2026-11-25)

**Státusz:** **VÉGLEGES.** István 2026-11-25-én jóváhagyta a módosítások rögzítése után, és a fejlesztés kezdését engedélyezte. **Nem PR, nem kerül a repóba** (István szabálya: tervek .md-ben, jóváhagyásra). Fejlesztés nem indul.
**Készült:** 2026-11-25, a `main` fe96750a állapotán, csak olvasással.
**Alap:** [F0.2 leltár](CFA4-MEDIA-INTELLIGENCE-001-F0-2-KOMPONENSLELTAR-0.1.md) L1–L8 hézagai; [végrehajtási terv](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md); FINAL 2.0 és DATA-PG 4.5 (`docs/plans/`).
**Cél:** mind a nyolc hézagra egyértelmű **döntési javaslat** (ajánlott változat + indok + ki dönt), a crate-térkép (F0.3) és a `mi` sémabővítés (F0.4). Ami másik projektet érint, azt a coordination §2.8 szerint a tulajdonossal és a gazdával kell eldönteni; ezt külön jelzem.

### 1. A hézagok rendezése egy oldalon

| # | Hézag | Javasolt rendezés | Ki dönt | Érint másik projektet? |
|---|---|---|---|---|
| L1 | `mi` séma, pgvector, `cfa4_owner_mi`, `kind = index` hiányzik | F1: egy `mi` migráció a `cfa4-store`-ban + `index` feladatfajta a `cfa4-tasks`-ban (3. pont) | István (jóváhagyás) | DATA-PG, TASKSTORE (egyeztetés) |
| L2 | Gyenge média-azonosító, nincs `project_id` | **B változat (elfogadva 2026-11-25):** mintavételes SHA-256 (`sha256s1`), teljes hash opcionálisan később; projekt: út + opcionális `project_id` (2. pont) | **István** | **Igen:** `.fcproj` séma, DATA-PG |
| L3 | Magyar WER és Recall@K nincs mérve | F0.6: korpusz- és mérési terv, nyílt licencű korpuszok ellenőrzése (4. pont) | István (korpuszválasztás) | Nem |
| L4 | Keresés csak kifejezés-egyezés | **(elfogadva 2026-11-25)** PostgreSQL `simple` + `unaccent` + `pg_trgm`; ragozás F0.7-ben mérve (5. pont) | István | Nem |
| L5 | Homokozó nem alkalmazott | F1/F2 nem függ tőle; **G4 (F3) előfeltétele a SECURITY-001 B3** (6. pont) | István | SECURITY-001 (ütemezés) |
| L6 | Beágyazó/OCR/hangmodell nincs az `ai.model`-ben | F0.5 modelljelölt-táblázat; bejegyzés csak a felhasználói elfogadáskor (7. pont) | István | AI_modules ADR 0008 |
| L7 | Jelenetdetektor csak szerkesztési művelet | `cfa4-mi` adapter a `cfa4_render::scene`-re, a render crate módosítása nélkül (3. pont) | – | Nem |
| L8 | Whisper kiadásokban ki van kapcsolva (G19) | **Elfogadva 2026-11-25: a Whisper az ütemterv elején kapcsolhatóvá válik** (a G19 előre hozva, 8. pont) | István | Kiadási terv |

### 2. L2 — médiaazonosság és projektazonosító (a fő döntés)

**Mi a probléma.** A `.fcproj` ma `MediaIdentity { size, fingerprint: u64 }`-t őriz (méret + az első és az utolsó MiB 64 bites hash-e; `crates/project/src/lib.rs`). Ez relinkeléshez elég, de a `mi.asset` (DATA-PG 4.5) `UNIQUE(hash_alg, content_hash)` kulcsot kér, és az 64 bitnél ütközhet: azonos méretű, azonos elejű és végű, de más közepű fájlok (például részlegesen módosított felvételek) azonosnak látszanának. Az index így rossz médiához rendelhetné az átiratot és a vektorokat. `project_id`-t a `project` crate-ben nem találtam.

**Változatok:**

| | A: teljes fájl SHA-256 | **B: mintavételes SHA-256 (ajánlott)** | C: a meglévő 64 bit |
|---|---|---|---|
| Azonosság | gyakorlatilag ütközésmentes | gyakorlatilag ütközésmentes valódi médiára (méret + több szétszórt 1 MiB-os blokk), de nem bizonyítja a teljes egyezést | ütközhet |
| Költség | a teljes fájl olvasása (nagy forrásanyagnál órák) | néhány MiB olvasás fájlonként, másodperc alatt | már megvan |
| Kulcs a `mi.asset`-ben | `hash_alg = 'sha256'` | `hash_alg = 'sha256s1'` (a séma `hash_alg` oszlopa ezt már megengedi) | nem elég egyedi kulcsnak |
| Később bővíthető | – | igen: teljes hash opcionális, új `hash_alg`-gal, egyező sor frissítve | – |

**Javaslat (B):**
1. A **mintavételes SHA-256** a méretből és meghatározott blokkokból képzett kivonat (például az első, az utolsó és legfeljebb 14 egyenletesen elosztott 1 MiB; a pontos mintavételi szabályt az F0.4 rögzíti és verziózza `s1` néven). Az `sha2` a workspace-ben már függőség, GPL-kompatibilis (MIT OR Apache-2.0).
2. A kivonatot a **háttérindexelő** számolja (P2, szüneteltethető, nem blokkolja a szerkesztést), nem import közben; addig az asset `index_state = 'pending_hash'`, és a `MediaIdentity` marad a relinkelés kulcsa.
3. A **teljes fájlos hash opcionális** későbbi bővítés (`hash_alg = 'sha256'`), felhasználói kérésre vagy duplikáció-ellenőrzésnél (AC-17); a `mi` mindkettőt egyazon `asset` alá fűzi.
4. **A `MediaIdentity` nem változik**, ezért a `.fcproj` formátuma sem; ez elkerüli a projektfájl-séma módosítását.

**Projektazonosító (`project_id`):**
- **Változatok:** (a) új `project_id` mező a `.fcproj`-ban (sémaemelés, a `project` crate és a projektformátum tulajdonosával egyeztetve), (b) csak a projektfájl elérési útja (`mi.project_link.project_path`), (c) kettő együtt: út most, `project_id` később.
- **Javaslat (c):** az F1 az **elérési útra és a médiaelem-hivatkozásra** (`media_item_ref`) épül, ahogy a DATA-PG 4.5 `mi.project_link` táblája már előírja, a `project_id` oszlop **nullable**. A stabil azonosító bevezetése külön, a projektformátumot érintő döntés (a `docs/project-files.md` és a `project` crate gazdája), amelyet a tulajdonos és a gazda együtt hoz meg (coordination §2.8); az MI-nek nem kell rá várnia.
- **Következmény:** a projekt áthelyezésekor (átnevezés, másolás) a `project_link` elavulhat, az újraépítés a `.fcproj` olvasásából helyreállítja (a `mi` származtatott adat).

### 3. F0.3 — crate-térkép (rétegek szerint)

**Tény:** az L5 `cfa4-store`-t a motor (L4) nem érheti el; a repóban egyedül az `apps/cfa4-cli` (L6) függ tőle, a feladatsor pedig a `cfa4-tasks` (L2) `TaskBackend` trait-jén át használja (`crates/store/src/backend.rs`). Ugyanezt a **függőség-megfordítást** követjük az MI-nél, így a `cargo xtask layers` szabályai sértetlenek.

| Elem | Hely / réteg | Tartalom |
|---|---|---|
| `cfa4-mi` (új, **L2**) | `crates/mi` | tiszta logika, DB nélkül: azonosítók (`MediaId`, `SegmentId`, `EvidenceId`…), időhorgony `Tick`-ben, provenance-osztályok, strukturált lekérdezéstervező (`AND/OR/NOT/BEFORE/AFTER/OVERLAPS/WITHIN`), keresési trait-ek (`SearchBackend`, `IndexSink`), `NOT` = „nem igazolt” szabály, `SceneDetector`/`Transcriber` adapterek. Csak alacsonyabb rétegtől függ (`time`, `project`, `speech`, `render::scene`). |
| `cfa4-store` `mi` modul (**L5**) | `crates/store/src/mi/` | SQL: migráció, `mi` séma, pgvector-kezelés, `cfa4-mi` trait-ek implementálása, modellenkénti HNSW-index `SET ROLE cfa4_owner_mi`-vel (DATA-PG D-6) |
| Motorparancsok (**L4**) | `crates/engine` | `mi.search`, `mi.index`, `mi.status`, … a trait-eken át, DB nélkül tesztelhető `MemoryIndex`-szel (mint a `MemoryTaskStore`) |
| Összekötés (**L6**) | `apps/cfa4-cli` (`serve`) | a store-implementáció beinjektálása a motorba |
| Qt6 panel | `python/cfa4_qt/panels/` | `mi_search.py` dokkolható panel, csak motorparancsokat hív, minden widgetnek automatizálási azonosító |
| `index` feladatfajta | `crates/tasks` | P2 osztály, kérésre P1, ellenőrzőpont a `tasks` sémában |

**Miért egy crate a 15 helyett:** a FINAL 2.0 §4 szerint a 15 modul felelősségi felosztás, nem crate-lista; a meglévő crate-ek (`speech`, `objtrack`, `tasks`, `store`, `route`, `sandbox`) a felelősségek nagy részét lefedik. A `cfa4-mi` belső moduljai (`ids`, `anchor`, `query`, `provenance`, `evidence`, `revision`, `graph`) később külön crate-be bonthatók, ha a rétegszabály vagy a fordítási idő kéri.

**L7 (jelenet):** a `cfa4_render::scene::SceneDetector` (L3) a nyers médiára is hívható, mert a jelet kockánként számolja (`Signature`, `detect_cuts`). A `cfa4-mi` adapter ebből `mi.segment (kind='shot')` sorokat ad; a render crate nem módosul, a szerkesztési parancs (`clip.sceneEditDetection`) változatlan.

### 4. L3 — magyar benchmark (F0.6 terv)

**Cél:** a FINAL 2.0 §13 induló célszámainak (WER ≤ 15%, lexikai Recall@10 ≥ 95%, szemantikus ≥ 85%, vizuális ≥ 80%, p95 ≤ 2 s) első mérése a referenciagépen, CPU-only módban is.

| Adathalmaz | Cél | Forrás (ellenőrizendő) |
|---|---|---|
| H1: magyar tiszta beszéd + dialógus | ASR WER | nyílt licencű magyar beszédkorpuszok (jelöltek: Common Voice magyar, FLEURS magyar); **a licencet és a letöltési feltételeket az F0.5-ben kell ellenőrizni, mielőtt bármi a repóba vagy a mérésbe kerül** |
| H2: magyar lekérdezés → idegen nyelvű szöveg | szemantikus Recall@10 | saját összeállítású lekérdezés–szöveg párok, emberileg ellenőrizve |
| H3: kép/jelenet/mozgás | vizuális Recall@10 | saját, CFA4-ben generált vagy nyílt licencű felvételek (AGENTS.md §1: asset-szabály) |
| H4: hangesemény + időbeli feltétel | hangkeresés, AC-06 | saját generált/nyílt licencű hang |

**Szabályok:** a tanító-, modellválasztó és végső tesztadat külön; a korpuszt a repóba nem commitoljuk (AGENTS.md: nagy bináris fixture nem kerül a repóba, pinelt commit + sha256 a letöltéshez); a méréseket a referenciagépen végezzük (`docs/development/reference-machine.md`); ami fizikai tesztet kihagyunk, felvesszük a `docs/development/deferred-physical-tests.md`-be (coordination §2.14). Az első mérési eredmény nélkül a célszámok nem „kapuk”, csak célok.

### 5. L4 — magyar lexikai réteg

**Javaslat:** első körben PostgreSQL-beépített eszközökkel, külső NLP nélkül:
1. `tsvector` `simple` konfiggal (TASKSTORE §4: nyelvfüggetlen, mert egy film több nyelvet is kever);
2. `unaccent` a kisbetűs, ékezet nélküli egyezéshez (AC-01 ékezet nélküli alak);
3. `pg_trgm` háromjegyű (trigram) hasonlóság a ragozott és elütéses alakokhoz;
4. **ragozás (szótövezés):** az F0.7-ben három változat mérendő a H1/H2 korpuszon: (i) csak trigram, (ii) magyar szótár alapú tövezés (a Hunspell magyar szótár licencét előbb ellenőrizni kell, GPL-kompatibilitás: AGENTS.md), (iii) szinonimaszótár a filmes szakszavakra (felhasználói és beépített).
**Ellenőrizendő:** hogy az Ubuntu PostgreSQL 18 csomagjaiban az `unaccent` és `pg_trgm` bővítmény elérhető-e a `cfa4` klaszterben (ugyanaz a rendszercsomag-elv, mint a pgvectornál; hiány esetén kezelhető hibát adjon, a többi funkció működjön).
**Nem cél:** LLM-alapú lekérdezésfordítás (FINAL 2.0 §7: nincs kontrollálatlan SQL).

### 6. L5 — homokozó-függőség ütemezése

| Fázis | Függ a homokozótól? | Indok |
|---|---|---|
| F1 (azonosító, metaadat, API) | nem | nincs modellfuttatás |
| F2 (magyar ASR, jelenet, panel) | nem | az ASR és a jelenetdetektor ma a motor folyamatában fut, már létező, ellenőrzött Rust-kódként (`cfa4-speech`, `render::scene`); új, nem megbízható kód nem kerül be |
| **F3 (külső modellworkerek: beágyazás, OCR, detektor)** | **igen** | külön folyamatú, letöltött modellformátumot futtató workerek csak akkor, ha a `cfa4-sandbox` alkalmazása (SECURITY-001 B3 motor, B4 médiahost) és a pickle nélküli formátumszabály él |

**Javaslat:** a G4 (F3 kapu) kiegészül egy előfeltétellel: „a SECURITY-001 B3 kész, a worker profilja (`cfa4-sandbox`) alkalmazva”. Ha addig az F3 elé ér az ütemterv, a vizuális/hang-index a worker nélküli, saját Rust-úton marad (pl. csak a már meglévő képességek), vagy vár. Az ütemezés a SECURITY-001 projekt dolga, az MI csak függőségként jelzi (coordination §2.8).

### 7. L6 — modellnyilvántartás

- Az `ai.model` az **egyetlen** modellnyilvántartás (D-7); az MI nem készít sajátot.
- F0.5 egy **jelölttáblát** állít össze minden F3-modellre: család, revízió, `sha256`, forrás, és a **négy licencmező** (`code`, `dependencies`, `weights`, `dataset`), a felhasználó letöltési és egyszeri elfogadási lépésével. Bejegyzés a nyilvántartásba **csak** letöltéskor és elfogadáskor történik (a CFA4 modellt nem szállít, automatikus licencfeltételezés tilos).
- Nem kereskedelmi *kód* csak külön worker lehet, tételes tulajdonosi döntéssel; AGPL-es kód (pl. YOLO) csak opcionális, külön folyamatú worker (licensing.md §3).

### 8. L8 — Whisper a kiadásokban

A G19 szerint a `whisper` feature a kiadásokban ki van kapcsolva (becslés: 5–10 óra a modelletöltési UX és a licencellenőrzés). Mivel az **F2 első kiadható szintje az átirat-index**, a G19 az F2 kiadhatóságának **kapcsolt feltétele**: nélküle csak a metaadat- és importált feliratkeresés (L0) adható ki. Javaslat: az F2 kapu (G2/G3) része, hogy a beszédfelismerés a kiadásban kapcsolható, a modell a felhasználói letöltéssel és elfogadással kerül a gépre. A G19 megoldása a Transcript-projekt dolga; az MI csak hivatkozik rá. **István 2026-11-25-i döntése: a Whisper az elején mehet**, azaz a G19 az ütemterv elejére kerül (nem az F2 kapujára vár).

### 9. F0.4 — a `mi` séma bővítése (javaslat a DATA-PG-vel egyeztetve)

A DATA-PG 4.5 táblái (`mi.asset`, `mi.project_link`, `mi.segment`, `mi.transcript`, `mi.tag`, `mi.embedding_model`, `mi.embedding`, `mi.face_consent`) **változatlanok**. Az alábbiak a FINAL 2.0 §6 csoportjaiból hiányzó, **újabb fázisokban** szükséges bővítések; mind nullable-barát és migrációnként külön:

| Tábla | Fázis | Mire | Megjegyzés |
|---|---|---|---|
| `mi.asset` (módosítás) | F1 | `hash_alg` értékei: `sha256s1`, később `sha256`; `index_state` kiegészül `pending_hash`-sel | a 2. pont szerint; nincs sémaváltás, csak értékkészlet |
| `mi.evidence` | F1 | minden gépi találat bizonyítéka: `segment_id`, `kind`, `model_id`, `confidence`, `provenance_class`, `review_state` | AC-08; a provenance-osztályok a FINAL 2.0 §11 szerint |
| `mi.index_generation` | F1 | tranzakcióbiztos generációcsere | AC-09; a régi generáció addig él, amíg az új teljes |
| `mi.revision` + `mi.change_event` + `mi.tombstone` | F1–F2 | változáskövetés, törlés és hozzáférés-visszavonás utáni érvénytelenítés | DM-09, DM-12 |
| `mi.job_checkpoint` | F1 | az `index` feladat ellenőrzőpontja | a `tasks` sémát nem érinti (egy séma, egy migrációs tulajdonos) |
| `mi.collection` + `mi.collection_item`, `mi.saved_query`, `mi.feedback` | F2 | gyűjtemények, mentett lekérdezések | DM-16, DM-17 |
| `mi.audio_event`, `mi.ocr_text`, `mi.object_track` | F3 | hang, OCR, objektum | modellfüggő |
| `mi.document`, `mi.document_anchor`, `mi.asset_link` | F4 | Document Bridge | első körben csak kapcsolattáblák |
| `mi.graph_node`, `mi.graph_edge` | F4 | tudásgráf PostgreSQL-ben | külön gráfmotor nem |

**Szabályok (változatlanok):** a `mi` tisztán származtatott adat, eltérésnél a `.fcproj` nyer (P9); minden időpont `cfa4_time::Tick` egész szám; a sémát és a migrációt a `cfa4-store` birtokolja; indexépítés csak `tasks` feladatként a `cfa4_owner_mi` szereppel; arcbeágyazás csak a `mi.face_consent` bekapcsolása után. A tényleges oszlopokat, kulcsokat és ellenőrző feltételeket az F1 migrációs terve írja le; ez a tábla csak a hatókört rögzíti.

### 10. Mit kell Istvánnak eldöntenie

| ID | Kérdés | Ajánlás |
|---|---|---|
| R1 | A médiaazonosság legyen a **B változat** (mintavételes SHA-256, `sha256s1`, a `MediaIdentity` és a `.fcproj` változatlan)? | Igen. **ELFOGADVA (István, 2026-11-25).** |
| R2 | A `project_id` nélkül induljunk (út + `media_item_ref`, `project_id` nullable), a stabil azonosító külön, a projektformátumot érintő döntés legyen? | Igen. **ELFOGADVA** (a terv jóváhagyásával, 2026-11-25). |
| R3 | A crate-szerkezet: egy új tiszta `cfa4-mi` (L2), `mi` modul a `cfa4-store`-ban, parancsok a motorban, összekötés a `cfa4-cli`-ben? | Igen. **ELFOGADVA** (a terv jóváhagyásával, 2026-11-25). |
| R4 | Az F3 előfeltétele a SECURITY-001 B3 (G4 kapu kiegészítése)? | Igen. **ELFOGADVA** (a terv jóváhagyásával, 2026-11-25). |
| R5 | Az F2 kiadhatósága kapcsolt feltétele a G19-nek (Whisper kapcsolható a kiadásban)? | Igen. **ELFOGADVA, szigorítva (István, 2026-11-25): „Whisper mehet az elején”.** A Whisper kiadásban való kapcsolhatósága (G19) az ütemterv **elejére** kerül, nem az F2 kapujára vár: az F0/F1 mellett, párhuzamosan indul. A G19 a Transcript-projekt feladata; az indítás előtt a gazdának és a tulajdonosnak jelezni kell (coordination §2.8), az MI nem veszi át. |
| R6 | A magyar lexikai réteg első köre `simple` + `unaccent` + `pg_trgm`, a ragozás F0.7-ben mérve? | Igen.**ELFOGADVA (István, 2026-11-25, L4).** |
| R7 | A benchmark-korpuszok csak az F0.5-ben ellenőrzött nyílt licenccel kerülhetnek mérésbe, a repóba nem? | Igen. **ELFOGADVA** (a terv jóváhagyásával, 2026-11-25). |

### 10a. Rögzített döntések (végleges)

| ID | Döntés | Forrás |
|---|---|---|
| R1 | Médiaazonosság: mintavételes SHA-256 (`sha256s1`); a `MediaIdentity` és a `.fcproj` változatlan | István, 2026-11-25 (üzenet) |
| R2 | `project_id` nélkül indulunk; `project_link` út + `media_item_ref`; a stabil azonosító külön, projektformátumot érintő döntés | a terv jóváhagyása, 2026-11-25 |
| R3 | `cfa4-mi` (L2, tiszta) + `mi` modul a `cfa4-store`-ban + motorparancsok + összekötés a `cfa4-cli`-ben | a terv jóváhagyása |
| R4 | Az F3 (G4) előfeltétele a SECURITY-001 B3 | a terv jóváhagyása |
| R5 | A **Whisper az ütemterv elején megy**: a G19 előre kerül, nem vár az F2 kapujára | István, 2026-11-25 („Whisper mehet az elején”) |
| R6 | Magyar lexikai réteg: `simple` + `unaccent` + `pg_trgm`, a ragozás F0.7-ben mérve | István, 2026-11-25 (L4 elfogadva) |
| R7 | Benchmark-korpusz csak ellenőrzött nyílt licenccel, a repóba nem | a terv jóváhagyása |
| – | **A fejlesztés kezdhető** (F1); a másik projektet érintő pontok (`project_id`, SECURITY-001 B3, G19) jelzése a gazdának a koordinátoron át | István, 2026-11-25 |

### 11. Következő lépések jóváhagyás után

1. Átvezetem a döntéseket a végrehajtási tervbe (F0.3/F0.4 kész, R1–R7 rögzítve).
2. F0.5 (modell- és korpuszlicenc-táblázat), F0.6 (benchmark-terv részletei), F0.7 (magyar lexikai réteg mérési terve), F0.8 (fizikai tesztek tervezése): mind .md-ben, jóváhagyásra.
3. A másik projektet érintő pontokat (`project_id`, SECURITY-001 B3, G19) a coordination §2.8 szerint a gazdának és a tulajdonosnak jelzem; ezt **csak a te jóváhagyásod után**, és csak a megfelelő csatornán.
4. Az F1 csak az F0 záró (G0) jóváhagyása után indulhat.


---

## E. F0.5–F0.8 licenc- és méréstervek (jóváhagyva 2026-12-18)

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-F0-5-8-LICENC-MERES-TERV-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — F0.5–F0.8: licenc-, mérés- és tesztterv 0.1 (JÓVÁHAGYÁSRA)

**Státusz:** javaslat, jóváhagyásra vár. **.md fájl, nem PR, a repóba nem kerül.** Fejlesztés és mérés nem indult.
**Készült:** 2026-11-25. **Alap:** [hézagrendezési terv](CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md), [végrehajtási terv](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md), FINAL 2.0 §5, §13.
**Ellenőrzési szint (fontos):** a licenceket webes keresés **másodlagos forrásaiból** (Hugging Face modellkártya-metaadat, katalógusoldalak, csomagleírások) vettem. Az eredeti licencfájl olvasása **nem történt meg**, ezért a táblázat „ellenőrzött” oszlopa azt jelenti: *a keresés alapján konzisztens*, nem azt, hogy jogilag lezárt. Minden tételnél a letöltés előtt az eredeti licencfájlt kell elolvasni és a SHA-256-ot rögzíteni (AGENTS.md: automatikus licencfeltételezés tilos).

---

### 1. F0.5 — modell- és korpuszlicenc-táblázat

#### 1.1 Modelljelöltek (F2–F3)

A jegyzék négy licencmezője (`code`, `dependencies`, `weights`, `dataset`) az `ai.model`-hez (`license_code`, `license_weights`, `license_training_data`, `license_output`) igazodik. A CFA4 modellt nem szállít; a felhasználó tölti le, egyszeri elfogadással.

| Feladat | Jelölt | Licenc (másodlagos forrásból) | Megjegyzés / kockázat | Fázis |
|---|---|---|---|---|
| Magyar ASR | Whisper (a `cfa4-speech` modellkatalógusában) | MIT (a crate README szerint) | Már a repóban; magyar WER mérendő (F0.6). | F2 |
| Szövegbeágyazás | **BGE-M3** ([BAAI](https://huggingface.co/BAAI/bge-m3/blob/main/README.md?code=true)) | MIT (modellkártya-metaadat); 1024 dimenzió, 8192 token | Többnyelvű; a 1024 dimenzió a `vector` HNSW-korlát (2000) alatt van. Nem igazolt: magyar minőség. | F2–F3 |
| Szövegbeágyazás | **multilingual-e5** ([large](https://huggingface.co/intfloat/multilingual-e5-large/tree/main), base, small) | MIT (modellkártya-metaadat) | A kisebb változat CPU-n is járható; magyar minőség mérendő. | F2–F3 |
| Kép–szöveg | **SigLIP 2** ([google](https://huggingface.co/google/siglip2-base-patch16-224-jax/raw/main/README.md)) | Apache-2.0 (modellkártya); 109 nyelven tanítva | Többnyelvű tokenizer; magyar keresztmodális minőség mérendő (AC-04). Az `open_clip` saját licencét a repóból kell megnézni (a keresés nem hozta). | F3 |
| Hang–szöveg | **LAION CLAP** ([htsat-unfused](https://huggingface.co/laion/clap-htsat-unfused/tree/main)) | Apache-2.0 (repó-metaadat) | **A súlyfájl `pytorch_model.bin` (pickle).** A CFA4-SECURITY-001 szerint modellworker csak pickle nélküli formátumot futtathat, ezért átalakítás (safetensors/ONNX) és a SHA-256 rögzítése kell, vagy másik modell. | F3 |
| OCR | **PaddleOCR** ([projekt](https://pypi.org/project/PaddleOCR/)) | Apache-2.0 | A magyar a *latin* felismerőmodell-családban szerepel (harmadik fél ONNX-csomagja szerint); hivatalos modellkártyán ellenőrizendő. | F3 |
| Objektumdetektor | RT-DETR-család és más Apache/MIT detektor | nem ellenőriztem | Az alap; az AGPL-es YOLO csak opcionális, külön folyamatú worker (licensing.md §3). | F3 |
| Beszélőszétválasztás | a `cfa4-speech` klasszikus diarizációja; pyannote.audio jelölt | nem ellenőriztem | A pyannote súlyai gyakran hozzáférés-korlátozottak; F3-ban külön ellenőrzés kell. | F3 |

#### 1.2 Magyar lexikai eszközök (L4)

| Eszköz | Licenc | Következmény |
|---|---|---|
| **Hunspell magyar szótár** (`hu_HU`, magyarispell) | GPL / LGPL / MPL **háromszoros** licenc; az újabb csomagok LGPL-3.0-or-later vagy MPL-2.0 ([README](https://chromium.googlesource.com/chromium/deps/hunspell_dictionaries/+/refs/heads/main/README_hu_HU.txt), [Arch csomag](https://www.archlinux.org/packages/extra/any/hunspell-hu)) | A GPL-3.0-or-later CFA4-vel kompatibilis. Az **adott verzió** `COPYING` fájlját kell elolvasni, mert a csomagolók eltérően jelölik, és a cspell-változat GPL-3.0-nek írja magát. Rendszercsomagból telepítve, nem a repóba másolva. |
| `unaccent`, `pg_trgm` | PostgreSQL-bővítmény (a PostgreSQL License) | ellenőrizendő, hogy a `cfa4` klaszter csomagjaiban elérhető-e |

#### 1.3 Magyar tesztkorpuszok (F0.6 bemenet)

| Korpusz | Licenc (másodlagos forrásból) | Korlát | Döntés |
|---|---|---|---|
| **Common Voice magyar** (Mozilla Data Collective, jelenleg a 24.0 kiadás: 117 467 klip, 180,78 óra) ([24.0](https://datacollective.mozillafoundation.org/datasets/cmj8u3p8900bhnxxb50f37mkm)) | CC0-1.0 | **A Mozilla feltételei tiltják az újraközlést (re-hosting) és a beszélők azonosításának kísérletét** | Csak helyi mérési másolat, a CFA4 repójába és csomagjaiba **nem kerül**; mindenki maga tölti le a hivatalos helyről, pinelt kiadással és sha256-tal. A hosszú távú szabálytartáshoz a Mozilla aktuális feltételeit az F0.6 indulása előtt újra el kell olvasni. |
| **FLEURS magyar** (`google/fleurs`, `hu_hu`) ([HF](https://huggingface.co/datasets/google/fleurs/commits/main/data/hu_hu)) | CC-BY-4.0 (a Google szervezet tagja megerősítette a vitaszálban) | Névjelölés kötelező | Mérési célra használható; forrásmegjelölés a mérési jelentésben; nem a repóba. |
| Saját korpusz H2–H4-hez | saját/nyílt | AGENTS.md §1 (asset-szabály) | A CFA4-ben generált vagy nyílt licencű anyag; minden fájlhoz sidecar, ha a repóba kerül (nem javasolt). |

**Hiány:** olyan magyar korpuszról, amely *filmes dialógust, zajos és többbeszélős* anyagot ad (FINAL 2.0 §13.2 H1), a keresés nem hozott megerősített nyílt forrást. Ez az F0.6 nyitott kérdése: valószínűleg saját felvétel kell, ehhez a tulajdonos hozzájárulása.

#### 1.4 Teendők az F0.5 lezárásához
1. Minden jelöltnél az **eredeti licencfájl** elolvasása és SHA-256-rögzítése (nincs még meg).
2. A pickle nélküli formátum ellenőrzése jelöltenként (CLAP: átalakítás vagy csere).
3. A táblázat átemelése az `ai.model` jegyzékformátumába, **de bejegyzés csak a felhasználói elfogadáskor történik**.

---

### 2. F0.6 — benchmark-terv (magyar keresés)

**Cél:** a FINAL 2.0 §13 induló célszámainak első mérése; a célszám addig nem kapu, amíg a mérés nincs meg.

| Mérés | Módszer | Adat | Cél (induló) |
|---|---|---|---|
| Magyar ASR WER | `cfa4_speech::word_error_rate` a Whisper-kimenet és az emberi referencia között; kis- és nagybetű, írásjel normalizálva (a normalizálást rögzíteni és a jelentésben közölni) | H1 (Common Voice hu, FLEURS hu; filmes dialógus saját) | tiszta beszéden ≤ 15% |
| Lexikai Recall@10 | előre rögzített lekérdezés–várt-szegmens párok; az elvárt szegmens a legjobb 10 között | H1/H2 szövege | ≥ 95% |
| Szemantikus szöveg Recall@10 | magyar lekérdezés → idegen nyelvű szöveg (AC-03) | H2 | ≥ 85% |
| Vizuális Recall@10 | szöveg → jelenet, kép → hasonló (AC-04) | H3 | ≥ 80% |
| Keresési késleltetés | p95, indexelt adaton, definiált méretű adathalmazon | H1–H4 index | ≤ 2 s |
| Whisper CPU-sebesség | valós idő szorzó (RTF) CPU-only futásnál | H1 | **nincs célszám**: csak alapmérés |

**Szabályok:**
- Három adatrész **külön**: tanító (ha lesz), modellválasztó, végső teszt; a végső teszthez a modellválasztás közben nem nyúlunk.
- Referenciaannotáció **emberileg ellenőrzött**, az ellenőrzés módja és az eltérések kezelése a jelentésben.
- **Hardver:** referenciagép ([reference-machine.md](../../docs/development/reference-machine.md)), CPU-only futással és GPU-val külön; a mérési parancs, a modellverzió (SHA-256) és a commit a jelentés része.
- Eredmény csak akkor „igazolt”, ha reprodukálható parancs és adatverzió áll mögötte (VISION 2.5).
- **Mintaméret** (javaslat, nem döntés): amíg a korpusz nincs kiválasztva, számot nem rögzítek; az F0.6 első feladata a mérhető mintaméret és a megbízhatósági intervallum meghatározása.

**Nyitott:** filmes, zajos, többbeszélős magyar referenciaanyag forrása (lásd 1.3).

---

### 3. F0.7 — magyar lexikai réteg mérési terve (L4)

**Kérdés:** mennyit ad a ragozott és ékezet nélküli alakok megtalálásához a (i) csak trigram, (ii) szótár alapú tövezés, (iii) szinonimaszótár?

| Változat | Eszköz | Mérés |
|---|---|---|
| V0 (alap) | `simple` + `unaccent` | lexikai Recall@10 a H1/H2 lekérdezésein |
| V1 | V0 + `pg_trgm` hasonlóság | ugyanaz; a hamis pozitívok aránya |
| V2 | V0 + Hunspell-tövezés (a licenc 1.2 szerint ellenőrizve) | ugyanaz; indexméret és indexelési idő |
| V3 | V1/V2 + szinonima- és szakkifejezés-szótár (felhasználói + beépített) | ugyanaz; a találatok „zajossága” |

**Elfogadás:** az AC-01 (pontos, ragozott, ékezet nélküli keresés) teljesüljön a legegyszerűbb változattal, amely eléri a ≥ 95% Recall@10-et. Összetettebb változat csak mért többlettel kerül be.
**Tilos:** LLM-alapú lekérdezés-átírás SQL-be (FINAL 2.0 §7).
**Kockázat:** a Hunspell tövezés egy szótári program, amely a PostgreSQL oldalán nem natív; integrációja (külső folyamat vagy szerveroldali szótár) architekturális döntést igényel, ezért csak akkor megyünk rá, ha a V1 nem elég.

---

### 4. F0.8 — fizikai tesztek tervezése

**Szabály:** coordination §2.14 — a tulajdonos döntése alapján kihagyott fizikai teszt felkerül a `docs/development/deferred-physical-tests.md` listára, ugyanabban a munkamenetben. Mivel **F0-ban nem készül kód**, most **nem kell** sort felvenni a listára; az alábbiak a későbbi (F1+) fizikai tesztek előzetes tervei, amelyeket kihagyás esetén kell felvenni.

| ID | Teszt | Mikor | Parancs/módszer (vázlat) | Helyettesítő, ha kimarad |
|---|---|---|---|---|
| FT-1 | Whisper CPU-sebesség és memória a referenciagépen (WER és RTF) | F0.6 | F0.6 benchmark-parancs | felhős CI-s mérés (más hardver, nem mérvadó) |
| FT-2 | pgvector HNSW-indexépítés és keresés 16 GB-os minimumgépen | F1–F2 | modellenkénti index építése `kind = index` feladatként | szintetikus adathalmaz kisebb gépen |
| FT-3 | Indexelés közbeni lejátszás/render képkockaidő | F2 | a lejátszás képkockaideje indexelés alatt és nélküle | – |
| FT-4 | Qt6 MI-panel Wayland és X11 alatt (KDE Plasma, majd más variánsok) | F2 | `cfa4-qt --smoke --screenshot` + kézi próba | csak X11 vagy csak Wayland felhős futás |
| FT-5 | GPU-fallback: GPU-hiba nem okoz adatvesztést (AC-11) | F3 | szándékos GPU-megszakítás a referenciagépen | CPU-only teszt |

A **„Nem romlik a szerkesztés”** szabály (FINAL 2.0 §10; AGENTS.md nem Rust komponensekre) a FT-3 mérésen alapul.

---

### 5. Mit kell Istvánnak eldöntenie

| ID | Kérdés | Ajánlás |
|---|---|---|
| S1 | A korpuszok (Common Voice, FLEURS) csak helyi mérési másolatként, a repón kívül? | Igen. |
| S2 | Az F0.5 lezárásához kell az **eredeti licencfájlok** olvasása és SHA-256-rögzítése; elvégezhetem ezt az F0.5 második lépéseként? | Igen, a letöltés előtt kötelező. |
| S3 | A CLAP-súly pickle formátuma miatt: átalakítás (safetensors/ONNX) vagy másik hangmodell az F3-ban? | F3-ban döntsünk; előbb nézzük meg, van-e eleve pickle nélküli súlya. |
| S4 | Filmes, zajos, többbeszélős magyar referenciaanyag: saját felvétel készüljön (a te hozzájárulásoddal)? | Igen, kis, ellenőrzött készlettel; a forrás a tulajdonosé. |
| S5 | A magyar lexikai réteg a V0→V3 sorrendben, mért többletig? | Igen. |
| S6 | A fizikai tesztek előzetes terve (FT-1–FT-5) elfogadva; kihagyáskor a deferred-listába kerül? | Igen. |


---

## F. Állapot- és hiányjelentés (2026-12, jelentés)

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-ALLAPOT-ES-HIANYJELENTES-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — Állapot- és hiányjelentés 0.1 (JÓVÁHAGYÁSRA)

**Státusz:** jelentés, jóváhagyásra vár. **.md fájl, nem PR, a repóba nem kerül** (István szabálya; AGENTS.md R1.14a).
**Készült:** 2026-12-06, a `ubuntuokos/CFA4-editor` `main` (f57c0347) állapotán, csak olvasással. Kódot nem futtattam (nem volt Postgres és fordítás), ezért a „megvan” a forrás olvasásán alapul, nem mérésen.
**Alap:** [végrehajtási terv](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md), [hézagrendezés](CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md), [komponensleltár](CFA4-MEDIA-INTELLIGENCE-001-F0-2-KOMPONENSLELTAR-0.1.md), [licenc-/méréstervek](CFA4-MEDIA-INTELLIGENCE-001-F0-5-8-LICENC-MERES-TERV-0.1.md), FINAL 2.0.

### 1. Rövid válasz

1. **Igen, a Media Intelligence munka a CFA4-editor tárolóban folyt**, a `main`-ben van (nincs külön MI-ág, a többi tároló – AI_modules, sdk, ffmpeg, private – nem tartalmaz MI-munkát; az AI_modules-ban csak az ACS feladatsor-munka van, amire az `index` feladatfajta épül).
2. **A FINAL 2.0 terv megvan a `docs/plans/` alatt** (`CFA4-MEDIA-INTELLIGENCE-001-FINAL-2.0.md`, 24 384 bájt). Ez a 2026-11-22-i *igazított* változat; egyetlen szöveges eltérés a projektmappa `…igazitott-ba65a2fd9.md` fájljától, hogy a tiltott upstream márkanév helyén „az upstream” áll (commit b8d68cf1) — ez szándékos és szabályos (R3.5).
3. **A végrehajtási terv és az F0 dokumentumok NINCSENEK a `docs/plans/` alatt** — csak a projektmappában. Ez a végrehajtási terv D7 döntése szerint szándékos volt („a terv marad .md fájl, `docs/plans/`-ba nem kerül”), de az AGENTS.md R1.14a szerint jóváhagyás után a `docs/plans/`-ba és a `main`-re kell kerülniük. **Ezt az ellentmondást István dönti el** (lásd 5. pont).
4. **Az F1 megvalósítása a terv szerint indult, két szelet kész**, a többi hiányzik (2. pont).

### 2. Megvalósítás és a terv összevetése (F1)

| Terv (hézagrendezés / végrehajtási terv) | Állapot a `main`-ben | Megjegyzés |
|---|---|---|
| R3: egy új tiszta `cfa4-mi` crate (L2), DB nélkül | **Megvan** (`crates/mi`, MI-F1.1, b3f130a8) | `hash`, `anchor`, `provenance`, `state`, `error`; 19 egységteszt; a `cfa4-store` függ tőle |
| R1: mintavételes SHA-256 `sha256s1`, a `MediaIdentity` és a `.fcproj` változatlan | **Megvan** (`hash.rs`, 305 sor) | szabály `s1` néven befagyasztva; a teljes `sha256` külön algoritmus |
| Időhorgony `Tick`-ben, félig nyitott tartomány | **Megvan** (`anchor.rs`) | |
| Provenance: 8 osztály, gépi adat nem „igazolt” | **Megvan** (`provenance.rs`; SQL CHECK-ben is) | |
| `mi` séma a `cfa4-store`-ban (L5), egy migráció | **Részben** (MI-F1.2, bb6e823c): `asset`, `project_link`, `index_generation`, `segment`, `transcript`, `tag`, `evidence`, `embedding_model`, `face_consent`, `job_checkpoint` | `project_id` nullable (R2) ✔; `index_state` `pending_hash` ✔; generációcsere tranzakcióban (AC-09) ✔ |
| `crates/store/src/mi.rs`: eszkapcsolat (asset, hash, generáció, ellenőrzőpont) | **Megvan** (300 sor) | szerkezet: egy fájl, nem `mi/` modul — a terv „modul”-t mond, funkcionálisan egyenértékű |
| `index` feladatfajta a `cfa4-tasks`-ban (P2, kérésre P1, ellenőrzőpont) | **Megvan** (`crates/tasks/src/index.rs`, 231 sor) | négy szakasz: Hash, Metadata, Shots, Transcript |
| `mi.embedding` + pgvector, modellenkénti HNSW | **Hiányzik** | a migráció megjegyzése szerint „későbbi lépés”, pgvector nélküli klaszterre is kell tűrnie |
| `mi.revision`, `mi.change_event`, `mi.tombstone` (DM-09, DM-12) | **Hiányzik** | a F0.4 tábla szerint F1–F2 |
| Motorparancsok `mi.index` / `mi.search` / `mi.status` (L4, `MemoryIndex` tesztdublőr) | **Hiányzik** | nincs `mi.*` parancs a `crates/engine`-ben |
| Összekötés `cfa4-cli serve`-ben (L6) | **Hiányzik** | a `cfa4-store` MI-implementációja nincs beinjektálva |
| Index-szakaszok tényleges végrehajtása (hash, metaadat, shot, átirat) | **Hiányzik** | `IndexStage` csak a szakaszok sorrendjét és az újrakezdést írja le; `cfa4-mi` adapterek (`SceneDetector`, `Transcriber`) nincsenek |
| Importált feliratok indexelése, metaadat-index (MI-01) | **Hiányzik** | |
| Egységes keresési API/CLI, lekérdezéstervező (`AND/OR/NOT/BEFORE/AFTER/OVERLAPS/WITHIN`) | **Hiányzik** (az `anchor` csak a kapcsolatokat adja) | F1 kimenet: metaadat- és szövegkeresés CLI-ből |
| Magyar lexikai réteg (`unaccent`, `pg_trgm`; `simple` tsvector) | **Részben**: a `transcript.tsv` `simple`-lel megvan; `unaccent`/`pg_trgm` bővítmény és index nincs | R6; F0.7 mérés előbb |
| Qt6 panel (`python/cfa4_qt/panels/mi_search.py`) | **Hiányzik** | F2 |
| G19: Whisper kapcsolható a kiadásokban (R5, „az elején”) | **Nem ellenőriztem / más projekt** | Transcript-projekt feladata; a gazdának jelezni kell (coordination §2.8) |

**Eltérés a tervtől:** nem találtam olyat, ami ellentmondana a jóváhagyott döntéseknek (R1–R7). Két megjegyzés: (a) a store kód egy `mi.rs` fájl, nem `mi/` könyvtár; (b) a migráció a F0.4 szerinti `mi.evidence`-et és `mi.index_generation`-t megvalósítja, de a `mi.revision`/`change_event`/`tombstone` hiányzik.
**Nem ellenőrizhető most:** hogy a store integrációs tesztek (Postgres-igény) zöldek-e; a `cargo xtask layers` eredménye. Javaslat: a `cfa4-ci-runner` futtassa, mielőtt az F1 folytatódik.

### 3. F0 dokumentumok állapota

| Dokumentum | Hely | Jóváhagyás |
|---|---|---|
| FINAL 2.0 (igazított) | `docs/plans/` ✔ és `forras/` | jóváhagyott |
| Végrehajtási terv 0.1 | csak projektmappa | jóváhagyva 2026-11-24 |
| F0.2 komponensleltár 0.1 | csak projektmappa | jóváhagyva 2026-11-25 |
| F0.3+F0.4 hézagrendezés 1.0 | csak projektmappa | jóváhagyva 2026-11-25 |
| F0.5–F0.8 licenc-/méréstervek 0.1 | csak projektmappa | **jóváhagyásra vár** (a végrehajtási terv szerint párhuzamosan nyitott) |

Az F0.6 (magyar benchmark) és F0.7 (lexikai kutatás) **terve** megvan az F0.5–F0.8 dokumentumban, de a **mérések nem történtek meg** (se alapmérés, se Recall@K/WER). Emiatt az F2 kapui (G2/G3) még nem teljesíthetők.

### 4. Mi hiányzik, és mit írtam újra

- **Elveszett terv nincs:** a tervfájlok mind megvannak a projektmappában, a FINAL 2.0 a `docs/plans/`-ban is. A forrás-jegyzőkönyv szerint a négy CFA3-forrásfájl és a DM-01–18 részletes szerződései soha nem voltak git-ben (a korábbi 2026-11-24-i keresés: nincsenek sehol); ezeket nem lehet újraírni a tényleges tartalom ismerete nélkül, és István döntése szerint a ChatGPT-eredetű források amúgy sem használhatók. A DM-01–18 a FINAL 2.0 táblázatában él.
- **Újraírva:** semmit nem kellett újraírni a tartalomból. Ez a jelentés az egyetlen új dokumentum (a repó tényleges állapotának és a terv összevetése, amely addig nem volt leírva).

### 5. Döntések Istvánnak

| ID | Kérdés | Ajánlás |
|---|---|---|
| S1 | A végrehajtási terv, F0.2, hézagrendezés (és jóváhagyás után F0.5–8) kerüljön-e változatlan tartalommal a `docs/plans/`-ba a gazda útján (AGENTS.md R1.14a, VISION 6. alapelv), a végrehajtási terv D7 döntése helyett? | Igen: a tároló megszűnése bizonyítja, hogy a projektmappa nem elég tartós hely. Egy dokumentum-PR „Ready for review”, plusz „Gazda: …” issue; én nem olvasztok be. |
| S2 | Az F0.5–F0.8 jóváhagyása? | Jóváhagyás után indulhat a mérés (F0.6) a referenciagépen. |
| S3 | Az F1 folytatása a hiányzó sorrendben: (1) `mi.embedding`/pgvector, (2) motorparancsok + `MemoryIndex`, (3) cli-összekötés, (4) index-szakaszok (hash, metaadat), (5) keresési API, (6) `mi.revision`/`change_event`/`tombstone`? | Igen, egy PR = egy téma; előbb a `cargo xtask ci` zöld ellenőrzése. |
| S4 | A G19 (Whisper kapcsolhatóság) indítása: a gazdának és a tulajdonosnak jelezni kell (R5, coordination §2.8). | Jelzés a gazdának. |


---

## G. Repóelhelyezés-ellenőrzés (jóváhagyva: E1–E4)

*Forrás: `CFA4-MEDIA-INTELLIGENCE-001-REPO-ELHELYEZES-ELLENORZES-0.1.md`*

## CFA4-MEDIA-INTELLIGENCE-001 — Tároló-elhelyezés ellenőrzése 0.1 (JÓVÁHAGYÁSRA)

**Státusz:** jelentés, jóváhagyásra vár. .md fájl, nem PR, a repóba nem kerül (István szabálya; AGENTS.md R1.14a).
**Készült:** 2026-12-06, csak olvasással (`CFA4-editor` main 1344e5ac, `CFA4-AI_modules` main bae2198). Kódot nem futtattam.
**Szabály (István):** az AI alkalmazások helye a `CFA4-AI_modules`. Ha AI-kód a `CFA4-editor`-ban van, jelezni kell; nem mozgatom.

### 1. Rövid válasz

1. **Mindkét tárolóban folyik munka**, de az MI-**kód** csak a `CFA4-editor`-ban van. A `CFA4-AI_modules`-ban Media Intelligence kód nincs (nincs `crates/mi`, `mi` séma, `index` feladatfajta).
2. **Jelzés (nem mozgattam):** a `CFA4-editor` main-ben van AI/MI-kód:
   - `crates/mi` (MI-F1.1, b3f130a8, 2026-11-25): mintavételes SHA-256, időhorgony, provenance;
   - `crates/store/src/mi.rs` + `mi/tests.rs` + `migrate.rs` `mi` séma (MI-F1.2, bb6e823c, 2026-11-28);
   - `crates/tasks/src/index.rs` (`index` feladatfajta);
   - közeli rokon AI-kód is: `crates/store/src/ai.rs` (AI-jobtár, modellnyilvántartó, licenc-elfogadás, PG-3), `crates/speech` (Silero VAD, V1-B), `crates/tts`.
   Az AI_modules-ban a `speech`, `tts`, `tts-text`, `conlang`, `tasks`, `store` régebbi másolata van (az `index.rs`, `ai.rs`, `gpumem.rs`, `journal.rs`, `cache`, `listen` nincs meg). A két tároló szétcsúszott.
3. **A tervek:** a MI-terv nem teljes egészében van meg a `docs/plans/` alatt (3. pont).
4. **Beolvasztás:** az AI_modules-hoz kapcsolódó PR-ok beolvasztását az AI_modules gazdájától kell kérni. Ott már vannak „Gazda: …” issue-k (#67, #69, #71, #73, #75), egyik sem érinti még az MI végrehajtási tervét.

### 2. Hol van az MI-munka (összevetés a tervvel)

A FINAL 2.0 az MI-t a `cfa4-store`-ra és a `cfa4-tasks`-ra építi, az AI-adaptereket „a CFA4-AI_modules ADR 0008 AI-rétegére” hivatkozza (FINAL 2.0, felső szint). Az állapot- és hiányjelentés 0.1 táblázata (F1: két szelet kész, a többi hiányzik) továbbra is érvényes; ez a jelentés csak az **elhelyezést** ellenőrzi.

| Elem | Terv szerinti hely | Tényleges hely | Állapot |
|---|---|---|---|
| `cfa4-mi` core, `mi` séma, `index` feladat (F1.1–F1.2) | a terv `cfa4-store`/`cfa4-tasks` mellé teszi (nem nevez tárolót) | CFA4-editor main | kész, **AI_modules-ban nincs** |
| `mi.embedding`/pgvector, `mi.revision`/`change_event`/`tombstone`, `mi.*` parancsok, cli-összekötés, keresés, Qt6 panel | F1–F2 | sehol | hiányzik |
| AI-adapterek (átirat, jelenet, embedding) | AI_modules ADR 0008 AI-réteg (`cfa4-ai-registry`, `cfa4-ai-jobs`: „KÓD MÉG NINCS”) | sehol | hiányzik |

### 3. A tervek léte a `docs/plans/` alatt

| Dokumentum | Projektmappa | CFA4-editor `docs/plans/` | CFA4-AI_modules `docs/plans/` |
|---|---|---|---|
| FINAL 2.0 (igazított) | ✔ | ✔ main (24 384 B) | **csak PR #72 (nyitott, draft, blokkolt)**; tartalma bájtra azonos az editor-éval |
| Végrehajtási terv 0.1 | ✔ | csak PR #141 (nyitott, draft) | **hiányzik** |
| F0.2 komponensleltár 0.1 | ✔ | csak PR #141 | **hiányzik** |
| F0.3+F0.4 hézagrendezés | ✔ | csak PR #141 | **hiányzik** |
| F0.5–F0.8 licenc-/méréstervek 0.1 | ✔ | nincs (nem jóváhagyott) | nincs (nem jóváhagyott) |
| Állapot- és hiányjelentés 0.1 | ✔ | nincs | nincs |

Az AI_modules-ban `docs/plans/` mappa a main-ben még nincs; a PR #70, #72, #74 hozza létre.

### 4. Mit írtam újra

**Semmit.** A hiányzó dokumentumok nem vesztek el: mindegyik megvan a projektmappában, jóváhagyott tartalommal. R1.14a szerint a jóváhagyott terv változatlan tartalommal kerül a `docs/plans/`-ba, ezért újraírás helyett átvitel kell. Új dokumentum csak ez a jelentés.

### 5. Javaslat (jóváhagyásra)

| ID | Javaslat |
|---|---|
| E1 | A három jóváhagyott MI-dokumentum (végrehajtási terv, F0.2, hézagrendezés) a `CFA4-AI_modules` `docs/plans/` alá kerüljön **egy új, külön PR-ban**, változatlan tartalommal (csak az upstream márkanév a R3.5 szerint), a PR #72 mögé sorolva (az hozza a FINAL 2.0-t és a mappát). „Ready for review” + `Gazda: …` issue az AI_modules-ban. |
| E2 | Az editor PR #141 (más munkamenet PR-ja, R1.8: nem nyúlok hozzá) maradjon meg vagy záródjon le a tulajdonos döntése szerint; egy tervfájl két tárolóban ne éljen kétféle állapotban. Ajánlás: az editor-ban a FINAL 2.0 maradjon (már main-en), a három további dokumentum csak az AI_modules-ba menjen. |
| E3 | A meglévő MI-kód (`crates/mi`, `store/mi.rs`, `tasks/index.rs`) az editor-ban marad addig, amíg a tulajdonos és a gazdák másként nem döntenek. Az áthelyezés a két tároló szétcsúszása (3. pont, `store`/`tasks`/`speech` eltérések) miatt külön szinkron-terv nélkül nem biztonságos. Ez tervmódosítás (R1.2): jóváhagyás nélkül nem kezdem. |
| E4 | Az F1 további szeletei (pgvector, parancsok, cli, keresés) csak az E3 eldöntése után induljanak, hogy ne a rossz tárolóba épüljenek. |

A PR-t addig **nem** nyitom meg, amíg István az E1–E4-et nem hagyja jóvá.


---

## H. Végrehajtási állapot (2026-12-18)

Az F1 (stabil indexalap) a `CFA4-editor` `main`-jében van, a gazda beolvasztotta:

| Szelet | PR | Tartalom |
| --- | --- | --- |
| MI-F1.3 | #234 | pgvector kezelése (`mi.embedding`, modellenkénti index) |
| MI-F1.4 | #241 | `mi.status`, `mi.index`, `mi.search` motorparancsok, `MediaIndex` trait |
| MI-F1.5 | #243 | hash- és metaadat-szakasz, `Indexer` |
| MI-F1.6 | #253 | átirat és szókeresés (`mi.transcript`) |
| MI-F1.7 | #315 | importált feliratok → `SOURCE_DERIVED` átirati sorok |
| MI-F1.8 | #387 | adatbázis-alapú `MediaIndex` a `cfa4-cli serve`-ben |
| MI-F1.9 | #719 | indexer-szál (hash + metaadat a `mi.index` után), UUIDv7 |
| MI-F1.10 | #759 | újraellenőrzési döntések és `mi.change_event` (DM-12) |

**Nyitott F1-tétel:** az `index` feladat bekötése a közös feladatsorba (TaskHost/ütemező): más projekt területét érinti, egyeztetés kell a gazdával.
**Vár:** az F2 (jelenetek, magyar ASR, lexikai réteg, Qt6 panel) az E fejezet (F0.5–F0.8) jóváhagyására épül; amíg az nincs meg, az F2 nem indul. A Whisper kiadhatóságát (G19) az F2 elején kell tisztázni.

## I. Változásnapló

| Dátum | Változás |
| --- | --- |
| 2026-12-18 | Az egyetlen tervfájl összeállítása (R1.14b): A–G fejezetek változatlan szöveggel, H a végrehajtási állapot. |
| 2026-12-18 | István jóváhagyta az összevont tervfájlt és az F0.5–F0.8 terveket (döntési kártya); az F2 indulhat. |
