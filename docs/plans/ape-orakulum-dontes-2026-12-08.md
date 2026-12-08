# APE-orákulum: ELDÖNTVE ÉS VÉGLEGESÍTVE (WavPack + Monkey's Audio dekóder PR)

**Véglegesítve: István jóváhagyta, 2026-12-08 05:04Z. A fejlesztés csak ettől kezdve indulhat.**

Készítette: editor gazda, 2026-12-08. **ELDÖNTVE: István, 2026-12-08 04:55Z: az A) lehetőség (a javaslat), a rögzítést (mintafájlok neve + sha256, CI-lépés) a fejlesztő végzi.** Tárgy: a WavPack + APE dekóder PR (CB-5.1, CB-5.2; a PR száma #90, a régi tárolóban #858).

## A kérdés

A PR két új dekódert hoz: `cfa4-wavpack` és `cfa4-ape`. A teljes validáció kapuja azért piros, mert az APE-teszt (`crates/ape/tests/oracle.rs`) a CI-ban `CFA4_REQUIRE_ORACLES=1` mellett fut, vagyis a kihagyott mérés hibának számít. A teszt öt valódi `.ape` fájlt vár az FFmpeg minta-archívumából (`target/fixtures/fate/ape/`). Ezek nincsenek a CI-gépen, és nem is lehetnek a tárolóban (R6.4: nagy bináris fájl nem kerül be, csak rögzített commit és sha256 alapján letölthető). Az FFmpegnek nincs APE-enkódere, ezért a fájlokat nem lehet a CI-ban legenerálni. Az FFmpeg a dekódolás referenciája (orákulum), de a bemenet hiányzik.

Röviden: nem a dekóder hibás, hanem az nincs bizonyítva a CI-ban, hogy bitpontos. A fejlesztő helyben bitpontosra mérte (5 fájl, minden keret-CRC egyezik).

## Új tény, ami egyszerűsíti

A WavPack-rész már a mainben van (a külön, „APE nélkül” PR beolvadt). A #90 így duplikálja a WavPacket, és ütközhet vele. Bármelyik út előtt a #90-et APE-only PR-rá kell szűkíteni (új ágon, a WavPack nélkül).

## Lehetőségek

**A) APE-only PR, a minták rögzített letöltésével a CI-ban (ajánlott).**
A validációs job letölti az öt mintát az FFmpeg minta-archívumából, rögzített fájlnévvel és sha256-tal, gyorsítótárazza őket, és a kapu szigorú marad (`CFA4_REQUIRE_ORACLES=1`).
- Következmény: a bizonyíték valódi, a kapu nem gyengül. Kell hozzá egy kis CI-módosítás és István engedélye a külső letöltéshez.
- Kockázat: ha az archívum nem érhető el, a validáció piros lesz (a gyorsítótár ezt ritkítja).

**B) APE-only PR, de az APE-orákulum kihagyható a CI-ban.**
A teszt a CI-ban kihagyja magát, a bitpontosságot csak helyben mérik.
- Következmény: gyors, de a kapu gyengül, és az APE-dekóder CI-bizonyíték nélkül kerül a mainbe. Ez ellentmond a „nem mért nem lehet zöld” elvnek.

**C) Az APE-rész elhagyása, csak a WavPack (az már bent van).**
A #90 lezárul APE nélkül, az APE külön tervbe kerül.
- Következmény: nincs kockázat, de a CB-5.2 (APE) tétel nyitva marad.

**D) Saját APE-enkóder vagy hivatalos SDK a CI-ban.**
A Monkey's Audio SDK-val a CI generálja a mintákat.
- Következmény: nincs külső letöltés, de új eszköz, licenc- és karbantartási teher. Aránytalanul nagy ehhez a feladathoz.

## Döntés (István, 2026-12-08 04:55Z): A) lehetőség

Az A) lehetőség van érvényben: APE-only PR, a minták rögzített letöltésével a CI-ban, a kapu szigorú marad (`CFA4_REQUIRE_ORACLES=1`). A rögzítést (mintafájlok neve, sha256, CI-lépés) a fejlesztő végzi.

Végrehajtás:
1. A fejlesztő szál új ágon APE-only PR-t készít (WavPack nélkül), és hozzáadja a rögzített letöltést (fájlnevek + sha256) a validációs jobhoz.
2. A kész PR-t a gazda címkézi és olvasztja, időrendben.
3. A régi #90 lezárul, hogy ne duplikálja a WavPacket.

Állapot: a terv jóváhagyva és véglegesítve (05:04Z); a fejlesztő szál indítását ezután kérem a koordinátortól.
