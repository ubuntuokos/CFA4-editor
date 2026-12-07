# CFA4-editor repó – audit jelentés (docs/plans és tervek teljessége)

> Helyesbítve 2026-12-07 (István jóváhagyta): a Model Manager és az ADR 0008 megvan a CFA4-AI_modules tárolóban; az ADR-nél csak hivatkozás marad (nincs másolás, a `0008` sorszám a két tárolóban más tárgyú). Eredeti állapot: jóváhagyva (István, 2026-12-06); a tartalom változatlan, a jóváhagyás után került a `docs/plans/` alá (R1.14a). A repót nem módosítottam.
> Vizsgált állapot: `main` @ `f57c0347` (2026-12-06), nyitott PR-ok és issue-k a GitHub API szerint.
> Elolvasva: `AGENTS.md`, `CLAUDE.md` (teljes), a HTE illeszkedési vizsgálat (projektfájl). A `VISION.md`-t és a `docs/coordination.md`-t csak a hivatkozott pontokon, a HTE-vizsgálat idézetein át ellenőriztem; teljes átolvasásuk nem történt meg ebben a körben.

## 1. Dolgoztak-e korábbi szálak a repóban?

**Igen, nagyon sokat.** A `main` történetében kb. 2 870 commit „Claude” szerzőtől és kb. 870 István Horváthtól; 70 PR volt nyitva az ellenőrzéskor. Az utóbbi napok commitjai (CONTROL-SURFACE-GESTURE MG4–MG6, FFMPEG-DOCS-001, OTIO-2.6/3.1, G7.12, REPO-SLUG-001) Claude-munkák, és vannak `claude/project-thread-*` ágak. A PR-leírások tartalmazzák a munkamenet-hivatkozást (R1.9).

## 2. `docs/plans` – megvan-e a terv?

A `docs/plans/` a `main`-en **127 bejegyzést** tartalmaz (+ `backlothub/` alkönyvtár 32 fájllal). Köztük a legtöbb jóváhagyott terv megvan (Subtitle Studio 1.1/1.2, Media Intelligence 2.0, DATA-PG-001, TASKSTORE-PG-001, AI-MODEL-TRAINING-001, CONTROL-SURFACE-GESTURE-001, FFMPEG-9.1-001, KDENLIVE, LOSSLESS-MEDIA-TOOLS stb.).

### 2.1 Terv, ami nincs a `main`-en, de nyitott PR hordozza (be kell olvasztani – gazda dolga)
| PR | Terv |
|---|---|
| #66 | `REPO-GAPS-2026-12-06.md` (tároló- és hiányjelentés) |
| #39 | `CFA4-FINAL-PLAN.md` (egységes videó-AI terv) |
| #35, #41, #55, #88 | VIDEO-EXTERNAL-SOURCES-001 (F1 terv, előzmény, eltérések, 1.0, SCRAPING-APIS v2.0 rekonstrukció) |
| #37 | `CFA4-SECURITY-001.md` módosítás (és F0 bejegyzés) |
| #58 | SMPTE-GAP-001 terv és repó-összevetés |
| #60 | 7 mozi/DCP terv (ISDCF, DCSS151, FIPS, ST430, PLAYOUT, IAB, DTS-UHD) |
| #73, #74 | SKILLS-PLAN-001 1.0/1.1, SUPERPOWERS-COST-001 |
| #84 | „Kodek-tervek pótlása: nyolc családonkénti utólagos terv” (issue/PR, tárgya: utólag pótolt tervek) |

Megjegyzés: a #66 és #88 PR-ek leírása maga is kimondja, hogy István jóváhagyta őket, és a tartalom a jóváhagyott md változatlan másolata – ez a R1.14a szerinti helyes út.

### 2.2 Terv, amelyre a repó hivatkozik, de **sehol nincs meg** (sem `main`, sem nyitott PR) – újraírandó
Ezek a repó fájljaiban szerepelnek azonosítóval vagy `docs/plans/…` úttal; a fájl hiányzik:

1. `docs/plans/CFA4-CFA3-CREATIVE-001.md` (útvonal-hivatkozás, hibás link; **helyesbítve:** nem elveszett jóváhagyott terv, jóváhagyásra váró ági tervezet volt, újraírása nem kell)
2. `docs/plans/CFA4-OPENUSD-SOURCEBUILD-001-0.1.md` (9 hivatkozás)
3. `docs/plans/CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md`
4. ~~`CFA4-MODEL-MANAGER-001`~~ **helyesbítve (2026-12-07):** megvan a `ubuntuokos/CFA4-AI_modules` tárolóban (`docs/ai/CFA4-MODEL-MANAGER-001.md`, véglegesítve 1.0), ahogy az ADR 0008 AI-feldolgozó réteg is (`docs/adr/ADR-0008-ai-processing-layer.md`, ELFOGADVA). Újraírás nem kell, hivatkozás elég.
5. `CFA4-DEV-SPEC-KIT-001` (30 hivatkozás!)
6. `CFA4-AIQT-PROFILE-001` (12 hivatkozás)
7. `CFA4-C2PA-001`
8. `CFA4-DEV-AI-ORCHESTRATION-001` (36 hivatkozás; csak az F2 tervdoksi van meg: `CFA4-AI-ORCHESTRATION-F2-001.md`)
9. `CFA4-DEV-NVIDIA-SKILLEVALUATOR-001` (csak a D1 intake van meg)
10. `CFA4-FX-AUTHORING-001`, `CFA4-FF-CLI-001`, `CFA4-FIX-003` (egy-egy hivatkozás; részben lehet, hogy csak feladatazonosító, nem terv – ellenőrizendő)
11. `CFA4-CONTROL-SURFACE-001` (49 hivatkozás): részdokumentumok megvannak (F0 spec, protokoll, GESTURE 1.1), de az **alap-terv** azonos nevű fájlja nincs.
12. `CFA4-BACKLOTHUB-001` (41 hivatkozás): a G2-xx részterv-könyvtár megvan, az alapterv/főfájl ellenőrzendő.

Nem hiányzó, csak más névvel meglévő (ne írd újra): AV2-PLAN (`AV2-CODEC-PLAN-…`), DCP-VALIDATION (`DCP-VALIDATION-2026-10-27.md`), CINECERT (`…-v2.3`), NVENC-131 (`NVENC-131-002`), KDENLIVE, VVC, CONTEXT-MODE, WORKTRUNK (`docs/development/worktrunk/`).

### 2.3 A HTE (Hungarian Translation Engine) terv
- `CFA4-HUNGARIAN-TRANSLATION-ENGINE-001` terv **nincs a repóban** és nincs PR-ban sem; a repóban sehol nem szerepel az azonosító.
- Megvan viszont az illeszkedési vizsgálat (`hte-review/CFA4-HTE-ILLESZKEDESI-VIZSGALAT.md`, projektfájl), 14 javított módosítással és 5 nyitott tulajdonosi döntéssel. A terv eredeti szövege a megszűnt tárolóval vagy a korábbi szállal együtt elveszett; **a vizsgálatból csak a vázat és a kifogásokat lehet visszaállítani, a modellszintű részleteket nem.**

## 3. Szabálykövetés (AGENTS.md) – ami a bejárás alapján feltűnt
- R1.14a: a terveket PR nélkül kellene jóváhagyni; a repó gyakorlata: jóváhagyás után tisztán docs PR. Ez megvan (#66, #88). ✔
- R1.11: nyitott PR 70 db > 30. Új téma csak István kifejezett kérésére indulhat. ⚠
- R1.12 / gazda: nyitott „Gazda: …” issue-k vannak (#97, #99, #89). Új beolvasztandó PR-okhoz új vagy meglévő gazda-issue kell. ✔ (folyamatban)
- Hibás belső hivatkozások: 3 db `docs/plans/…` útvonal nem létezik (2.2/1–3).

## 4. Javasolt pótlás (jóváhagyásra – semmit nem indítottam el)
Sorrend javaslat (kicsitől a nagyig; mindegyik md fájl, nem PR, jóváhagyás után kerül `docs/plans/`-ba):

| # | Teendő | Forrás |
|---|---|---|
| A | Hibás útvonal-hivatkozások javítása vagy a terv újraírása (3 db) | repó-hivatkozások, README-k |
| B | ~~`CFA4-MODEL-MANAGER-001` újraírás~~ elesik (helyesbítés, 2026-12-07) | a terv az AI_modules tárolóban megvan |
| C | `CFA4-DEV-AI-ORCHESTRATION-001` + `CFA4-DEV-SPEC-KIT-001` + `CFA4-AIQT-PROFILE-001` újraírás | az 36/30/12 hivatkozás kontextusa, F2 terv |
| D | `CFA4-CONTROL-SURFACE-001` és `CFA4-BACKLOTHUB-001` alapterv (csak ha a részdokumentumok nem pótolják) | meglévő részdokumentumok |
| E | HTE terv újraírása a vizsgálat 14 módosításával, **jóváhagyásra váró vázlatként**, a 5 nyitott döntéssel | HTE-vizsgálat |
| F | C2PA, FX-AUTHORING, FF-CLI, FIX-003, PIXAR-DONOR, CFA3-CREATIVE, OPENUSD-SOURCEBUILD: először annak ellenőrzése, hogy valódi terv-e, utána pótlás | hivatkozások |
| G | A 2.1 táblázat nyitott PR-jainak beolvasztása (gazda); „Gazda: …” issue a már nem lefedett PR-okról | #66, #39, #35/#41/#55/#88, #37, #58, #60, #73/#74 |

## 5. Amit kérek jóváhagyásra / döntésre
1. ~~Megszűnt-e a `CFA4-AI_modules`?~~ Nem: nyilvános és elérhető (helyesbítés, 2026-12-07).
2. Jóváhagyod-e az A→G sorrendet, vagy melyiket indítsam először?
3. A hiányzó terveknél csak azt írhatom újra, amit a repó tényei igazolnak; ahol az eredeti elveszett, „nem az eredeti, rekonstrukció” jelöléssel (ahogy a #88-nál történt). Rendben?

## 6. Korlátok
- A hivatkozás-ellenőrzés fájlnév-részletre keres (azonosító ↔ `docs/plans` fájlnevek); egy terv más néven lehet meg – a „nem hiányzó” lista ilyeneket mutat, de nem kizárt további eltérés.
- Nyitott PR-ok fájllistáját csak a terv-PR-eknél néztem; a „nincs sehol” állítás a nyitott PR-ok fájllistáira támaszkodik, nem minden PR-ra (pl. #84 nem volt lekérdezhető).
- Kódot nem fordítottam, teszteket nem futtattam.
