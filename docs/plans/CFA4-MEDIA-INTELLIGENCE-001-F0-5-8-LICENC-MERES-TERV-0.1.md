# CFA4-MEDIA-INTELLIGENCE-001 — F0.5–F0.8: licenc-, mérés- és tesztterv 0.1 (VÉGLEGES, JÓVÁHAGYVA 2026-12-18)

**Státusz:** **VÉGLEGES.** István 2026-12-18-án jóváhagyta („jóváhagyom, véglegesítsd, és utána indulhat a fejlesztés”). A dokumentum a gazdán át a `docs/plans/` alá kerül (AGENTS.md R1.14a). Az F2/F3 fejlesztés ezzel indulhat; a licencfájlokat letöltés előtt tételesen kell olvasni.
**Készült:** 2026-11-25. **Alap:** [hézagrendezési terv](CFA4-MEDIA-INTELLIGENCE-001-F0-HEZAGRENDEZES-0.1.md), [végrehajtási terv](CFA4-MEDIA-INTELLIGENCE-001-VEGREHAJTASI-TERV-0.1.md), FINAL 2.0 §5, §13.
**Ellenőrzési szint (fontos):** a licenceket webes keresés **másodlagos forrásaiból** (Hugging Face modellkártya-metaadat, katalógusoldalak, csomagleírások) vettem. Az eredeti licencfájl olvasása **nem történt meg**, ezért a táblázat „ellenőrzött” oszlopa azt jelenti: *a keresés alapján konzisztens*, nem azt, hogy jogilag lezárt. Minden tételnél a letöltés előtt az eredeti licencfájlt kell elolvasni és a SHA-256-ot rögzíteni (AGENTS.md: automatikus licencfeltételezés tilos).

---

## 1. F0.5 — modell- és korpuszlicenc-táblázat

### 1.1 Modelljelöltek (F2–F3)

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

### 1.2 Magyar lexikai eszközök (L4)

| Eszköz | Licenc | Következmény |
|---|---|---|
| **Hunspell magyar szótár** (`hu_HU`, magyarispell) | GPL / LGPL / MPL **háromszoros** licenc; az újabb csomagok LGPL-3.0-or-later vagy MPL-2.0 ([README](https://chromium.googlesource.com/chromium/deps/hunspell_dictionaries/+/refs/heads/main/README_hu_HU.txt), [Arch csomag](https://www.archlinux.org/packages/extra/any/hunspell-hu)) | A GPL-3.0-or-later CFA4-vel kompatibilis. Az **adott verzió** `COPYING` fájlját kell elolvasni, mert a csomagolók eltérően jelölik, és a cspell-változat GPL-3.0-nek írja magát. Rendszercsomagból telepítve, nem a repóba másolva. |
| `unaccent`, `pg_trgm` | PostgreSQL-bővítmény (a PostgreSQL License) | ellenőrizendő, hogy a `cfa4` klaszter csomagjaiban elérhető-e |

### 1.3 Magyar tesztkorpuszok (F0.6 bemenet)

| Korpusz | Licenc (másodlagos forrásból) | Korlát | Döntés |
|---|---|---|---|
| **Common Voice magyar** (Mozilla Data Collective, jelenleg a 24.0 kiadás: 117 467 klip, 180,78 óra) ([24.0](https://datacollective.mozillafoundation.org/datasets/cmj8u3p8900bhnxxb50f37mkm)) | CC0-1.0 | **A Mozilla feltételei tiltják az újraközlést (re-hosting) és a beszélők azonosításának kísérletét** | Csak helyi mérési másolat, a CFA4 repójába és csomagjaiba **nem kerül**; mindenki maga tölti le a hivatalos helyről, pinelt kiadással és sha256-tal. A hosszú távú szabálytartáshoz a Mozilla aktuális feltételeit az F0.6 indulása előtt újra el kell olvasni. |
| **FLEURS magyar** (`google/fleurs`, `hu_hu`) ([HF](https://huggingface.co/datasets/google/fleurs/commits/main/data/hu_hu)) | CC-BY-4.0 (a Google szervezet tagja megerősítette a vitaszálban) | Névjelölés kötelező | Mérési célra használható; forrásmegjelölés a mérési jelentésben; nem a repóba. |
| Saját korpusz H2–H4-hez | saját/nyílt | AGENTS.md §1 (asset-szabály) | A CFA4-ben generált vagy nyílt licencű anyag; minden fájlhoz sidecar, ha a repóba kerül (nem javasolt). |

**Hiány:** olyan magyar korpuszról, amely *filmes dialógust, zajos és többbeszélős* anyagot ad (FINAL 2.0 §13.2 H1), a keresés nem hozott megerősített nyílt forrást. Ez az F0.6 nyitott kérdése: valószínűleg saját felvétel kell, ehhez a tulajdonos hozzájárulása.

### 1.4 Teendők az F0.5 lezárásához
1. Minden jelöltnél az **eredeti licencfájl** elolvasása és SHA-256-rögzítése (nincs még meg).
2. A pickle nélküli formátum ellenőrzése jelöltenként (CLAP: átalakítás vagy csere).
3. A táblázat átemelése az `ai.model` jegyzékformátumába, **de bejegyzés csak a felhasználói elfogadáskor történik**.

---

## 2. F0.6 — benchmark-terv (magyar keresés)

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

## 3. F0.7 — magyar lexikai réteg mérési terve (L4)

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

## 4. F0.8 — fizikai tesztek tervezése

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

## 5. Mit kell Istvánnak eldöntenie

| ID | Kérdés | Ajánlás |
|---|---|---|
| S1 | A korpuszok (Common Voice, FLEURS) csak helyi mérési másolatként, a repón kívül? | Igen. |
| S2 | Az F0.5 lezárásához kell az **eredeti licencfájlok** olvasása és SHA-256-rögzítése; elvégezhetem ezt az F0.5 második lépéseként? | Igen, a letöltés előtt kötelező. |
| S3 | A CLAP-súly pickle formátuma miatt: átalakítás (safetensors/ONNX) vagy másik hangmodell az F3-ban? | F3-ban döntsünk; előbb nézzük meg, van-e eleve pickle nélküli súlya. |
| S4 | Filmes, zajos, többbeszélős magyar referenciaanyag: saját felvétel készüljön (a te hozzájárulásoddal)? | Igen, kis, ellenőrzött készlettel; a forrás a tulajdonosé. |
| S5 | A magyar lexikai réteg a V0→V3 sorrendben, mért többletig? | Igen. |
| S6 | A fizikai tesztek előzetes terve (FT-1–FT-5) elfogadva; kihagyáskor a deferred-listába kerül? | Igen. |
