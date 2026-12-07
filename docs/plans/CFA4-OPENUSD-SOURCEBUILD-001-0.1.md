# CFA4-OPENUSD-SOURCEBUILD-001 0.1 – REKONSTRUKCIÓ (nem az eredeti)

> **Állapot:** jóváhagyva és véglegesítve (István, 2026-12-06), md fájl. Rekonstrukció, nem az eredeti: az eredeti elveszett a megszűnt tárolóval; kitalált rész nincs, ami nem igazolható, a §7-ben NYITOTT. **Ez a jóváhagyás csak a tervre szól, fejlesztésre nem ad engedélyt.**
> **Pótolja ezeket a hiányzó útvonalakat:** `docs/plans/CFA4-OPENUSD-SOURCEBUILD-001-0.1.md`, `docs/plans/CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md` (G-USD-1 (b) út), `docs/plans/CFA4-OPENUSD-SOURCEBUILD-001-D-SB-4-JELOLT.md` (rövid melléklet, §6).
> **Források:** `packaging/usd-version.env`, `packaging/usd-allowed-signers`, `workers/usd-probe/README.md`, `docs/audit/CFA4-OPENUSD-SOURCEBUILD-001-S2-AUDIT-2026-11-27.md`, `docs/development/usd-s1-build-trial.md`, `docs/development/deferred-physical-tests.md`, `docs/architecture.md`, `CFA4-OPENUSD-3D-001-0.1.md` (megvan), git-napló (S1–S6, 2026-11-27).

## 1. Cél és helye
Az Ubuntu 26.04-ben nincs `openusd`/`usd-core` forráscsomag (az OPENUSD-3D-001 ténytáblája, 2026-11-22), ezért a **G-USD-1 kapu (b) útja**: a CFA4 egy minimális OpenUSD-magot épít a rögzített forrásból, és az USD-importot (U2) **külön folyamatú workerben** futtatja. Az (a) út (külső EXR-csere) az alap; ez a (b) út feltételes, az OPENUSD-3D-001 szerint.

## 2. Alapelvek (a repó bizonyítékai szerint)
- Semmi nem töltődik le automatikusan: `scripts/dev/fetch-usd-source.sh` kézzel, `--yes` kapcsolóval, vagy `--from-tarball`.
- A forrás nem kerül a repóba; csak a rögzítés (`packaging/usd-version.env`).
- A minimális mag egyetlen külső könyvtára a oneTBB; nincs boost, python, zlib, GL (SB-G4).
- A worker külön folyamat, Landlock + seccomp alatt, idő- és memóriakorláttal; hibája `Err`, soha nem szerkesztő-összeomlás (never-crash).
- Nem-Rust komponens (C++): a „port vs keep” indoklás: az USD-olvasó nem portolható arányos költséggel, szerkesztőfolyamaton kívül, Rust-interfész mögött fut (AGENTS R5.4).

## 3. Rögzített források (`usd-version.env`)
| Forrás | Verzió | Licenc | Megjegyzés |
|---|---|---|---|
| OpenUSD | 26.11.1 (commit `96c19891…`) | TOST-1.0 (Apache-2.0, kivéve a 6. szakasz) | aláírás: `tofu` |
| oneTBB | 2021.12.0 (`9afd759b…`) | Apache-2.0 | az Ubuntu 26.04 2022.3.0-2-t szállít; a Pixar tesztelte verzió él |
| OpenSubdiv | 3.6.1 (`f26d0ded…`) | Modified Apache 2.0 | csak az F3 fázisban |
A SHA-256 a `git archive --format=tar` kimenetre vonatkozik (nem a GitHub tarballra). Az értékeket a `.env` az egyetlen forrása.

## 4. Szakaszok (S1–S6) és kapuk (SB-G*)
| Lépés | Tartalom | Kapu / állapot a repó szerint |
|---|---|---|
| S1 | rögzített donor-források, kézi letöltő, minimális build-mérés | SB-G4 (csak libtbb stb. linkelve): teljesült |
| S2 | licenc- és eredetaudit, kézzel írt SBOM | **SB-G2 jóváhagyásra vár**, SB-G7 nyitva |
| S3 | reprodukálható build (`build-usd.sh`, BUILDINFO), kézi workflow | SB-G3 |
| S4 | csomagolási próba (tar.gz, deb), licencfájlok | SB-G5; AppImage/Flatpak nincs (D-SB-3: forrástükör kell) |
| S5 | `workers/usd-probe` + `crates/usd-probe`, sandbox- és fuzz-tesztek | SB-G6 kész (7 500 + 2 500 mutáció, no finding) |
| S6 | képidő a USD-worker mellett | **SB-G9 elhalasztva** (`deferred-physical-tests.md`, 2026-11-28) |
| SB-G7 | TOST-1.0 §6 és GPL-3.0-or-later összeférhetősége | **tulajdonosi döntés, nyitott** |

## 5. Ismert korlátok (a worker README szerint)
Egy gép, egy toolchain (gcc 13.3); nem lefedés-vezérelt fuzz; a `plugInfo.json` támadása nem tesztelt; a worker kimenete nem írható sandboxban; az USD stderr-je eldobódik; mély referencialáncot csak memória/idő korlát fog.

## 6. Melléklet: D-SB-4 jelölt (tag-aláírás)
A v26.08, v26.11.0 és v26.11.1 tag SSH-aláírású (`pixar-oss`); ujjlenyomat: `SHA256:qwkmpTioL2use1ERFDXTRPH1ucQs7E2tRG+RjzQh+k8`. A Pixar nem közöl hivatalos ujjlenyomatot, ezért a bizalmi szint **tofu** (első használat + GitHub „Verified”), nem hivatalos hitelesítés. Elfogadta a tulajdonos 2026-11-27-én (a `usd-allowed-signers` fejléce szerint). A commit SHA és a SHA-256 marad az elsődleges horgony.

## 7. NYITOTT (nem igazolható a repóból – tulajdonos válaszol)
1. Az eredeti 0.1 terv pontos szakaszszámozása és az (a)/(b)/(c) út leírása (§8 „S4” hivatkozás a kódban megvan, a többi nem).
2. D-SB-1, D-SB-2, D-SB-3 szövege (csak a D-SB-3 tartalma ismert: forrástükör).
3. Az SB-G1, SB-G8 kapuk szövege.
4. SB-G7 és SB-G2 jóváhagyása.

## 8. Javaslat
Három fájl helyett **egy** rekonstrukció kerüljön `docs/plans/`-ba (a három régi útvonal ráhivatkozásának átírásával, külön, jóváhagyott PR-ban), vagy mindhárom névvel jöjjön létre egy-egy rövid „elveszett, lásd…” hivatkozó fájl. Döntés: tulajdonos.

## 9. Az audit jelentés kiigazítása
A `CFA4-CFA3-CREATIVE-001` **nem hiányzó jóváhagyott terv**: a SHOTCUT-CAPABILITY-ADAPTATION-001 szerint 1.2-es, 2026-11-11, „tulajdonosi jóváhagyásra vár” tervezet volt egy ágon (`claude/cfa3-creative-studio-sources`), és maga a repó sem számított rá. Újraírása nem szükséges, csak a törött hivatkozás javítandó.
