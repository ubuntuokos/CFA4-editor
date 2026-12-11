# Csak PR-ban élő tervek – állapot (2026-12-06, 19:3x UTC)

> **JÓVÁHAGYVA – István, 2026-12-06 21:30Z (főszál: „jóváhagyom véglegesítsd”).** Érvényes: #112, #110, #108, #116, #117, #131 és a #58 md-je (a #58-hoz új tiszta PR kell, azt nem a gazda nyitja). A PR-ok időrendben mehetnek (CFA4-editor gazda olvaszt; piszkozat és tartott kivétel). Állapot: #108 #110 #112 #116 #117 a #188 kötegben validál; #131 a következő kötegben.


Csak olvasás: semmi nem lett módosítva, címkézve vagy beolvasztva. Tárolót mindenhol: ubuntuokos/CFA4-editor. Beolvasztás gazdája minden tételnél: **CFA4-editor gazda szál (cmsg_01Ak1oBrwhYbUNiWiRFJPMDpFLzTDVUU4PMt4RScW5oLQU)**.

## Táblázat

| Tétel | Állapot | Jóváhagyva? | Gazda-issue | Teendő (István) | Teljes szöveg (md) |
|---|---|---|---|---|---|
| OpenUSD/PIXAR tervek, 7 fájl (#112) | NYITOTT, nem piszkozat | A PR és a #113 szerint igen (2026-12-06); a tartalom fejléce: OPENUSD-3D 1.0 jóváhagyva 2026-11-22 | #113 nyitott | A md elolvasása után jóváhagyás, hogy mehet a gazdához | [PR-112](/mnt/project-files/gazda/pr-tervek/PR-112-openusd-pixar.md) |
| DEV-CONTEXT-MODE-001, 2 fájl (#110) | NYITOTT | A PR szerint igen (md-ben, 2026-12-06; a terv maga 2026-11-28) | #111 nyitott | Jóváhagyás a md alapján | [PR-110](/mnt/project-files/gazda/pr-tervek/PR-110-dev-context-mode.md) |
| UNDO-STRUCTURE-SHARING-001 FINAL 1.0 + profil (#108) | NYITOTT | A PR szerint igen (2026-11-29, repóba kerülés 2026-12-06). A terv fejléce még azt írja „nem kerül a repóba, nem megy PR-be” (felülírta a 12-06-i jóváhagyás) | #109 nyitott | Jóváhagyás a md alapján; döntés, hogy a fejléc-ellentmondás maradhat-e | [PR-108](/mnt/project-files/gazda/pr-tervek/PR-108-undo-structure-sharing.md) |
| Kodek-backlog, terv, állapotfelmérés (#116) | NYITOTT (váltja a lezárt #115-öt; ahhoz nincs gazda-issue) | A PR szerint igen (2026-12-06) | NINCS gazda-issue (a #115 issue-ja nincs; a #115 PR lezárt) | Jóváhagyás a md alapján; gazda-issue kérése | [PR-116](/mnt/project-files/gazda/pr-tervek/PR-116-codec-backlog.md) |
| PROCODEC-002 javítások + hiánylista (#117) | NYITOTT | A PR szerint igen (2026-12-06) | #118 nyitott | Jóváhagyás a md alapján (módosít 9 fájlt, köztük docs/gaps.md, patent-review.md) | [PR-117](/mnt/project-files/gazda/pr-tervek/PR-117-procodec-002-javitasok.md) |
| LOSSLESS-MEDIA-TOOLS állapotfelmérés (#114) | NYITOTT, **PISZKOZAT**, 31 fájl (K1–K3 kód + UI + az állapotfelmérés md) | Az állapotfelmérés a PR szerint igen (2026-12-06); a kód nem terv | nincs | Döntés: az md-t külön, tiszta PR-ba bontsuk-e; a piszkozat kód tartva (piszkozatot nem olvasztunk) | [PR-114](/mnt/project-files/gazda/pr-tervek/PR-114-lossless-media-tools-allapotfelmeres.md) (csak a terv-md) |
| **SMPTE-GAP-001 (#58)** | **LEZÁRVA, NEM olvadt be** – a terv a mainen NINCS | A PR szerint igen (2026-11-29) | nincs | **Fontos:** István döntése (12-06 15:25) „külön tiszta PR”. A #131 NEM tartalmazza a tervet, csak a hiánylistákat. Új PR kell, vagy a md jóváhagyása | [PR-58](/mnt/project-files/gazda/pr-tervek/PR-58-smpte-gap-001.md) |
| Hiánylisták: CineCert, SMPTE, AI (#131; nem volt a kérdésben, de a #58 miatt idetartozik) | NYITOTT | A PR szerint igen (FINAL 1.0, 2026-12-06) | nincs | Jóváhagyás a md alapján | [PR-131](/mnt/project-files/gazda/pr-tervek/PR-131-hianylistak-cinecert-smpte-ai.md) |
| SCRAPING-APIS v2.0 rekonstrukció (#88) | **BEOLVADT** 18:04Z; fájl a mainen | igen (a fájl fejléce: 2026-12-06) | #89 még NYITOTT | Nincs; a #89 lezárható | a mainen: docs/plans/CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001-2.0-REKONSTRUKCIO.md |
| SKILLS-PLAN FINAL 1.0/1.1 (#73) | **BEOLVADT** 17:15Z (a #74 munkaskillek is, 18:04Z) | igen (2026-12-06 02:50–02:51) | #75 még NYITOTT | Nincs; a #75 lezárható | a mainen: CFA4-SKILLS-PLAN-001-FINAL-1.0/1.1.md |
| REPO-GAPS-2026-12-06 (#66) | **BEOLVADT** 17:15Z | igen (2026-12-06) | #67 még NYITOTT | Nincs; a #67 lezárható | a mainen: docs/plans/REPO-GAPS-2026-12-06.md |
| Mozi/DCP tervek (#60) | **BEOLVADT** 17:15Z (ISDCF-DOCS, DCI-FIPS, ST430, PLAYOUT-VERIFY a mainen) | igen (2026-11-29) | #61 még NYITOTT | Nincs; a #61 lezárható | a mainen: docs/plans/CFA4-ISDCF-DOCS-001-… stb. |
| VIDEO-EXTERNAL-SOURCES: előzmény (#41), pontosítás (#55), F1 (#35), F0 (#37) | **BEOLVADT** mind 17:15Z | igen | – | Nincs | a mainen: …-ELOZMENY.md, …-F1-1.0.md, …-ELTERESEK-2026-12-06.md |
| CFA4-FINAL-PLAN (#39) | **BEOLVADT** 17:15Z | igen (2026-12-05) | – | Nincs | a mainen: docs/plans/CFA4-FINAL-PLAN.md |
| (#59 SD-04 sztereó 3D DCP export, 22 fájl; kérdezted az ellenőrzést) | **BEOLVADT** 17:15Z | – | – | Nincs | kód |

## Összefoglaló, mi kell Istvántól

1. **Hat nyitott terv-PR vár (#112, #110, #108, #116, #117, #131) + a lezárt #58 tartalma:** a teljes szövegük md-ben a `/mnt/project-files/gazda/pr-tervek/` mappában, szó szerint a PR-okból. A jóváhagyás nyoma mindegyiknél a PR/issue szövegében van („István jóváhagyta”), de formális review vagy chat-idézet nincs; ezért a te md-alapú jóváhagyásod kell, mielőtt a gazda tovább viszi őket.
2. **SMPTE-GAP-001 terv (#58) jelenleg sehol sincs a mainen vagy nyitott PR-ban**; csak a lezárt PR ágán (claude/smpte-gap-plan-docs). Teendő: döntés, hogy új tiszta PR készüljön-e belőle.
3. **#114 piszkozat:** a gazda nem olvasztja. A benne lévő állapotfelmérés-md külön PR-ba vihető.
4. **Rendezetlen issue-k:** a beolvadt PR-ok gazda-issue-i (#89, #75, #67, #61) még nyitottak, lezárhatók (te kéred, én nem zártam le semmit).
5. **#116:** a #115 lezárt, de a #116-hoz nincs gazda-issue; kell egy, ha a gazda olvasztja.
6. A #112 és #117 nyitott PR-ok „ECC Tools / CodeRabbit” megjegyzései csak automatikusak; hibát ezekből nem néztem.

## Rövid tartalom (2–3 mondat tételenként)

- **#112 OpenUSD/PIXAR:** 3D-jelenetek (hierarchia, kamera, háló, animáció, anyag-hivatkozás) bekötése a videó-projektbe; az USD csereformátum, nem projektformátum. Két út: külső EXR-csere (alapértelmezett) vagy natív import; nincs DNEG-fork, import és export egyaránt cél (export külön fázisengedéllyel). Mellette a forrásbuild-terv (0.1), a D-SB-4 jelölt, az S6 zárójelentés és az egyesített PIXAR-donor terv 1.1.
- **#110 DEV-CONTEXT-MODE-001:** a context-mode eszköz (npm `context-mode@2.2.4`, Elastic-2.0) értékelése és javított fejlesztési terve (CM0–CM7, döntések D-CM1–D-CM6); CM1 jegyzőkönyv a kompatibilitási/biztonsági ellenőrzésekről (pin, Node-követelmény FAIL a konténerben, megoldható). CM5–CM7 kódja már a mainen van.
- **#108 UNDO-STRUCTURE-SHARING-001:** az undo-előzmények szerkezet-megosztása. A 0. lépés mérés szerint a 2000 klipes tömeges place release-ben 2,4 s, a szekvencia mély klónja ≈1,8 µs/klip a fő költség; a terv ezért megosztott sáv/klip szerkezetet javasol.
- **#116 kodek-backlog:** a backlog már a repóban van (2026-10-27), ezért nem új backlog, hanem a tényleges állapothoz igazítás és a hátralévő tételek sorrendje (pl. WavPack/APE, AVS2/3 MKV). Új fájl: CFA4-editor-kodek-allapot-es-terv.md, módosítva a két CODEC-BACKLOG fájl.
- **#117 PROCODEC-002 javítások:** Cinepedia-szakasz, „Állapot 2026-12-06” sorrend (ProRes RAW natív dekóder kimarad), camera-raw sorrend, DTS-UHD sorok (SMART-CUT R2 kockázat, codec-parity, gaps G10, patent-review), plusz három új md: hiánylista, tételes összesítő, szövegjavítások.
- **#114 LOSSLESS-MEDIA-TOOLS:** állapotfelmérés: a három terv a mainen van, a régi tároló kódja (K13 stb.) részben átjött; a PR többi része a K1–K3 és F1 UI újraírása (kód, piszkozat).
- **#58 SMPTE-GAP-001:** D-Cinema hiánypótlási terv (116 sor) és tároló-összevetés (mi van meg: CineCert-alap, validátor, 3D olvasás; mi nincs: SD-04 munka akkor).
- **#131:** CineCert + SMPTE hiánylista, AI-modulok hiánylista és pótlási terv.

## Módszer

PR-állapot, fájllista és szöveg: GitHub API (gh), jóváhagyás nyoma: PR-leírások, issue-szövegek, a tervek fejlécei. Beolvadás: merged_at és a mainen lévő fájlnevek (docs/plans). Gazda-issue állapot: issues API. A md-másolatok fejlécében a PR és a head commit szerepel.
