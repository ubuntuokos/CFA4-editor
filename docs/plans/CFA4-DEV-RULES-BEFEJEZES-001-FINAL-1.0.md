# CFA4-DEV-RULES-BEFEJEZES-001 (FINAL 1.0) – a DEV-RULES projekt teljes hátralévő munkája egy tervben

Állapot: **FINAL 1.0, jóváhagyta István, 2026-12-11 18:49 (Budapest).** A D0–D5 döntéseket 18:48-kor fogadta el, a javaslatok szerint. A fejlesztés ezzel indulhat (R1.1).
Készült: 2026-12-11, István kérésére („ne minden lépéshez külön terv, hanem a teljes hátralévő megvalósításhoz egyben”).
Előzmény: CFA4-DEV-RULES-SYNC-001 FINAL 1.0–1.3 (editor #422), felülvizsgálat `reviews/DEV-RULES-001-review.md`, Gazda-issue CFA4-editor #423 és #447.

## 0. Hatókör: mit jelent a „teljes hátralévő”

A **DEV-RULES projekt** (a szabályok egységesítése és betartatása a hat repóban) minden nyitott tétele, egy tervben, szakaszokra bontva. Ebből három maradt:

| # | Tétel | Honnan |
|---|---|---|
| T1 | A szinkron elfogadási feltételeinek ellenőrzése a beolvasztás után (a `main`-eken) | SYNC-001 „Elfogadási feltételek” |
| T2 | Az FFmpeg letöltési forrása eltér az R5.11-től (AI_modules, CFA--ffmpeg, és az editor dokumentációja) | P6, Gazda-issue #447 |
| T3 | A gépesíthető `[kézi]` szabályokból `[CI]`-ellenőrzés | felülvizsgálat §5/7 (eddig csak javaslat) |

**Nem része** (R1.3): a többi projekt saját FINAL-terve és Gazda-issue-ja (KDN, DCP, Media QC, MAGNITUDE stb.), mert azoknak saját munkamenetük és tervük van. A D0 döntés (6. pont) szerint a terv csak a DEV-RULES projektet fedi.

A felülvizsgálat §5 javaslatai közül az 1–6. már elkészült a SYNC-001-ben; a §6 kérdéseit a 2026-12-08-i döntések lezárták.

## 1. Kiinduló állapot (2026-12-11, ellenőrizve)

- A 7 szabály-PR (editor #422, AI_modules #119, sdk #23/#24, CFA--ffmpeg #5, Codecs #1, private #2) nyitott, „Ready for review”, nyitott CodeRabbit-szál nélkül; a beolvasztás a gazdáé (#423). Az editor #422 „behind” a `main`-hez képest, az sdk #23 az #24 beolvasztására vár.
- **FFmpeg-forrás:**
  - CFA4-editor: már rendben. `packaging/ffmpeg-version.env` → `CFA4_FFMPEG_PREBUILT_REPO=ubuntuokos/CFA--ffmpeg`, a `fetch-ffmpeg.sh` ezt használja, a `cfa4-ffmpeg-prebuilt.yml` közvetlenül a CFA--ffmpeg-be tölt fel (commit `dd330bf2`).
  - CFA4-AI_modules: a `fetch-ffmpeg.sh` 22. sora fixen `ubuntuokos/CFA4-editor/releases/download`, a `.env`-ből hiányzik a `CFA4_FFMPEG_PREBUILT_REPO`, a prebuilt workflow régi (a saját repójába töltene). A `docs/ffmpeg.md` hiányzik.
  - CFA--ffmpeg: a `release.yml` a CFA4-editor `ffmpeg-9.1-cfa4-1` előkiadásából másol. Ezen a fájlon egy **másik munkamenet** nyitott PR-ja dolgozik (CFA--ffmpeg #4, „létező kiadás esetén kihagyja”), ezért R1.4/R1.8 érintett.
  - CFA4-editor `docs/ffmpeg.md` „Új verzió” 4. pontja még ajánlja a `release.yml` másolását az editor kiadásából.
  - A két kiadás archívumai **bájtra azonosak** (GitHub-digest: 24.04 `9279d6ab…`, 26.04 `4206f931…`), tehát a hash-ek nem változnak, csak az URL.
- **Gépesíthető szabályok, mai találatok:** betűtípus-fájl 7 db az editorban és az AI_modules-ban (`assets/fonts/`, örökölt, attribúcióval; az R4.5 csak az újat tiltja); conda-említés csak dokumentációban és az AI_modules `skillqa` tiltó-ellenőrzésében; nem Ubuntu `runs-on` nincs (a `matrix.os` mindenütt ubuntu-26.04/24.04); 5 MB feletti fájl egy van: CFA4-private `standards/smpte/st429-2-20230912-pub.zip` (referencia, nem teszt-fixture).

## 2. 1. szakasz – a beolvasztás bevárása és az elfogadás ellenőrzése (T1)

Előfeltétel: a gazda beolvasztotta a #423 PR-jait. Addig fejlesztés nem indul (R1.5: új ág csak friss `main`-ből, nyitott PR ágára nem építek).

1. Ha a beolvasztásig CodeRabbit- vagy ütközés-jelzés jön a saját PR-jaimon, javítom (a saját ágamon, amíg nincs `Gazda átvette:`).
2. A beolvasztás után mind a hat `main`-en lefut: `agents_core.py check` (hash), a relatív linkek ellenőrzése, a `CLAUDE.md` első sora `@AGENTS.md`, nincs `AGENTS.md §…` hivatkozás a megengedett helyeken kívül.
3. Próba új munkamenetben repónként: „Mit mond az R1.7?” → szó szerinti idézet.
4. Eredmény: `CFA4-DEV-RULES-SYNC-001-ELFOGADAS.md` jelentés, jóváhagyásra (R1.14a), utána a `docs/plans/`-ba.

Elfogadás: mind a hat repóban zöld, vagy minden eltérés javítási sorral a jelentésben.

## 3. 2. szakasz – az FFmpeg egyetlen forrása (T2, #447)

Cél: semmi nem tölt és nem másol FFmpeget a CFA4-editor kiadásaiból; minden letöltés és kiadás a `ubuntuokos/CFA--ffmpeg` Releases-en át megy (R5.11). Az archívumok és hash-ek nem változnak.

### 2a. CFA4-AI_modules (1 PR)
- `packaging/ffmpeg-version.env`: a `CFA4_FFMPEG_PREBUILT_REPO=ubuntuokos/CFA--ffmpeg` sor és a hozzá tartozó megjegyzés, az editorral azonos szöveggel (csak a saját sorok, R1.10).
- `scripts/dev/fetch-ffmpeg.sh`: az alap URL `${CFA4_FFMPEG_PREBUILT_REPO}`-ból (az editor `dd330bf2` változásának átvétele).
- `.github/workflows/cfa4-ffmpeg-prebuilt.yml`: az editor változata (a CFA--ffmpeg-be tölt fel, kihagyja a már kiadott archívumot). A workflow csak a CFA4-editorban fut (`if: github.repository == …`), itt csak az eltérés szűnik meg.
- `docs/ffmpeg.md` az editorból, a 2c szerinti javítással; a `crates/ffmpeg/README.md` hivatkozása ide.
- Ellenőrzés: `scripts/ci/check_ffmpeg_version.py` és tesztje zöld; `fetch-ffmpeg.sh` egy tiszta Ubuntu 24.04 konténerben letölt, a hash egyezik (szűretlen napló a PR-ban, R6.3). Rust-kód nem változik, a `cargo xtask ci` a CLAUDE.md szerint fut.

### 2b. CFA--ffmpeg (1 PR) – a `release.yml` sorsa (D2)
| Lehetőség (D2: **A** elfogadva) | Mi történik | Előny | Hátrány |
|---|---|---|---|
| **A (javaslat)** | A `release.yml` törlődik; új kiadást csak az editor `cfa4-ffmpeg-prebuilt.yml`-je tölt fel ide. A README „Kiadás létrehozása” erre mutat. | Egy kiadási út, nincs editorból másolás, kis változás | Új kiadáshoz kell a `CFA4_FFMPEG_RELEASE_TOKEN` titok az editorban (tulajdonosi lépés, csak új verziónál) |
| B | A `release.yml` maga fordít forrásból (a `build-ffmpeg.sh` másolatával). | A repó önálló | A build-szkript két helyen él és elcsúszhat; nagyobb munka |
| C | A `release.yml` marad, csak a dokumentáció mondja „egyszeri átköltöztető eszköz”. | Legkisebb munka | A szűkebb olvasat szerint (R0.1) továbbra is az editorból másol: nem oldja meg |

Ütközés a CFA--ffmpeg #4-gyel (másik munkamenet, ugyanez a fájl): R1.4 szerint a 2b PR leírásában és a Gazda-issue-ban jelzem, a #4-hez nem nyúlok (R1.8). „A” esetén a #4 okafogyottá válik; lezárásáról a tulajdonos és a gazda dönt.

### 2c. CFA4-editor (1 PR, csak dokumentáció)
- `docs/ffmpeg.md` „Új verzió” 4. pont törlése (nincs editorból másolás); új mondat: „A CFA4-editor `ffmpeg-9.1-cfa4-1` előkiadása történeti másolat, nem forrás; ne hivatkozz rá.”
- Az editor előkiadását **nem törlöm és nem módosítom** (visszafordíthatatlan; R5.11: kiadott archívumot nem cserélünk). Ha a tulajdonos törölni akarja, azt maga teszi (D3).

### 2d. Lezárás
Gazda-issue a három PR-ral (sorrend: AI_modules és CFA--ffmpeg párhuzamosan, majd editor), a #447 hivatkozásával; a #447-be megjegyzés, hogy a terv jóváhagyva és a PR-ok elkészültek.

## 4. 3. szakasz – `[kézi]` szabályokból `[CI]` (T3)

Egyetlen, gyors, nem fordító Python-ellenőrző (`scripts/ci/rules_guard.py`, tesztekkel), amely az R6.2 szerint automatikusan futhat PR-on. Csak olyan szabály kerül bele, amely egyértelműen gépesíthető és ma zöld:

| Szabály | Ellenőrzés | Kivétel (rögzített lista a repóban) |
|---|---|---|
| R5.11 | `releases/download` vagy `gh release download` FFmpeg-archívumra csak `CFA4_FFMPEG_PREBUILT_REPO`-n vagy `ubuntuokos/CFA--ffmpeg`-en át; nincs `latest` | `docs/plans/` (történeti szöveg) |
| R4.5 | nincs **új** `.ttf/.otf/.ttc/.woff*` fájl | a 7 meglévő `assets/fonts/` fájl |
| R5.6 | nincs conda/mamba telepítés vagy környezetfájl (`environment.yml`, `conda install`, `mamba` parancs) | dokumentáció, a `skillqa` tiltó-ellenőrzése |
| R5.1 | workflow `runs-on` csak `ubuntu-*`; nincs nem x86_64 célhármas a workflow-kban | nincs |
| R6.4 | nincs 5 MB-nál nagyobb új fájl | CFA4-private `standards/` (referencia-szabványok) |

Lépések (a 2. szakasz után, mert az R5.11-ellenőrzés csak akkor zöld):
1. **Editor PR:** a szkript, a tesztek (minden szabályra egy elbukó és egy átmenő eset), CI-job a meglévő gyors workflow-ban; az `AGENTS.md`-ben az öt sor jelölése `[kézi]` → `[CI: rules_guard]` (R0.6: tulajdonosi döntés, ezzel a tervvel); új maghash.
2. **AI_modules PR:** a szkript és a CI-job átvétele + `agents_core.py sync`.
3. **sdk, CFA--ffmpeg, Codecs, private (repónként 1 PR):** a mag szinkronja; a repó-specifikus szakasz megmondja, hogy ott a `rules_guard` fut-e (D4).
4. Gazda-issue a köteggel; „CodeRabbit: kell” (szabályfájl és CI, coordination §2.9).

Elfogadás: mind a hat repóban zöld a `rules_guard` (vagy a repó-szakasz kifejezetten `[kézi]`-nek írja), a maghash-ellenőrzés zöld, a tesztek az elbukó eseteket elkapják.

## 5. 4. szakasz – lezárás
- Záró jelentés (`CFA4-DEV-RULES-BEFEJEZES-001-JELENTES.md`, jóváhagyásra), ez a terv FINAL-ként a `docs/plans/`-ba (az editorba, a gazda olvasztja be).
- Nem marad PR nélküli vagy ideiglenes ág (R1.12); a projektmemória frissül.

## 6. Döntések (elfogadta István, 2026-12-11 18:48, a javaslatok szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D0 | A terv csak a DEV-RULES projekt hátralévő munkáját fedi (T1–T3), a többi projekt saját tervét nem | **Igen** (R1.3, R0.1) – elfogadva |
| D1 | R1.11: az editorban több mint 30 nyitott PR van; a tulajdonos ezzel a tervvel kifejezetten kéri az új témát | **Igen**, indulhat – elfogadva |
| D2 | CFA--ffmpeg `release.yml`: A (törlés), B (saját build) vagy C (marad) | **A** (törlés) – elfogadva |
| D3 | Az editor `ffmpeg-9.1-cfa4-1` előkiadása | **Marad**, csak a dokumentáció jelöli történetinek – elfogadva |
| D4 | A `rules_guard` a 4 kis repóban (sdk, ffmpeg, Codecs, private) is fusson | **Igen**, mert gyors, nem fordít, és a R5.11/R6.4 ott is értelmes; a FINAL 1.3 repó-szakaszai ennek megfelelően frissülnek – elfogadva |
| D5 | A 3. szakasz öt szabálya (R5.11, R4.5, R5.6, R5.1, R6.4) jelölése `[CI]`-re vált (R0.6) | **Igen** – elfogadva |

## 7. Sorrend és függőségek

1. szakasz (gazda-beolvasztás után) → 2. szakasz (3 PR) → 3. szakasz (6 PR) → 4. szakasz.
A 2. szakasz AI_modules- és CFA--ffmpeg-PR-ja a SYNC-001 beolvasztása előtt is indulhat, mert nem érinti a szabályfájlokat; javaslom, hogy induljon azonnal a jóváhagyás után.
Ha bármely lépés eltérne ettől a tervtől, megállok és módosítást kérek (R1.2).

## Változásnapló

- 2026-12-11 17:45 – tervezet.
- 2026-12-11 18:48 – István elfogadta a D0–D5 javaslatokat; a 6. pont döntésként rögzíti őket.
- 2026-12-11 18:49 – István jóváhagyta és véglegesíttette a tervet: FINAL 1.0.
