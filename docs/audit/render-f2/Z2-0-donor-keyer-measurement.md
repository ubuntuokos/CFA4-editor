# Z2-0: a donor kulcsolói a Z0 szintetikus anyagon – mért eredmény

**Állapot: VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-27).** · **Dátum:** 2026-11-27 · **Jelleg:** mérés (futtatva), nem átvétel, nem döntés · **Anyag:** a CFA4 Z0 `key_synth` jelenetei (disc, uneven, noisy, hair, smoke), ismert igazságú matte; **minden szám SZINTETIKUS.**
**Módszer:** izolált harness a CFA4 tárolón kívül (`/mnt/project-files/poc/f2-ec-mq1/src/z2_0.rs`), a donor effektjeinek saját `render` függvényét hívja; a jelenetgenerátor a CFA4 `key_synth.rs`-e (ugyanaz a forrásfájl), a pontozás a `key_measure_tests.rs` definícióit követi (MAE, edgeMAE, leak, hole, spill). A CFA4 tárolóba semmi nem került. A donor-állításokat **futtatással** ellenőriztem, nem kódolvasással.

## Eredmény (lineáris kép, a kulcsszín lineáris értékben – a CFA4 Z0 mérésével azonos bemenet)

| Jelenet | Kulcsoló | MAE | edgeMAE | leak | hole | spill |
|---|---|---|---|---|---|---|
| disc | donor Screen Color Key | 0,0696 | 0,3296 | 0 | 0,2383 | 0 |
| disc | donor Color Difference Key | 0,0595 | 0,3142 | 0 | 0,1937 | 0,0912 |
| disc | donor Color Key (tol. 40, feather 10) | 0,0701 | 0,4130 | 0,0004 | 0,2143 | 0,0622 |
| disc | *CFA4 Ultra Default / Color Key (Z0)* | *0,0785 / 0,0141* | *0,4179 / 0,2250* | *0 / 0* | *0,2548 / 0* | *0,0309 / 0,0916* |
| uneven | donor Screen Color Key | 0,1814 | 0,3251 | 0,1532 | 0,2383 | 0 |
| uneven | *CFA4 Ultra Default / Color Key* | *0,0932 / 0,0190* | *0,4168 / 0,2241* | *0,0203 / 0,0068* | *0,2548 / 0* | *0,0309 / 0,0916* |
| noisy | donor Screen Color Key | 0,0812 | 0,3282 | 0,0159 | 0,2389 | 0 |
| noisy | *CFA4 Ultra Default / Color Key* | *0,0781 / 0,0141* | *0,4144 / 0,2255* | *0 / 0* | *0,2542 / 0* | *0,0277 / 0,0919* |
| hair | donor Screen Color Key | 0,0896 | 0,4115 | 0 | 0,7444 | 0 |
| hair | donor Color Difference Key | 0,0850 | 0,3935 | 0 | 0,6815 | 0 |
| hair | *CFA4 Ultra Default / Color Key* | *0,0927 / 0,0430* | *0,4550 / 0,2461* | *0 / 0* | *0,5549 / 0* | *0 / 0,3224* |
| smoke | donor Screen Color Key | 0,0098 | 0,0148 | 0,0071 | 0 | 0 |
| smoke | donor Color Difference Key | 0,0127 | 0,0190 | 0,0074 | 0 | 0 |
| smoke | *CFA4 Ultra Default / Color Key* | *0,1080 / 0,1139* | *0,1634 / 0,1725* | *0 / 0* | *0 / 0* | *0 / 0* |

A donor Linear Color Key (tol. 20) a lineáris bemeneten használhatatlan (disc MAE 0,224, hole 0,94): a tűrés a kódolt értékekhez van hangolva, ez a bemeneti színtér-érzékenység jele, nem a kulcsoló minősége. A teljes táblázat (display-kódolt bemenettel is) a harness kimenetében van (`cargo run --release --bin z2-0`).

## Mit mutat (szintetikus alapon)
1. **Az áttetsző foltnál (smoke) a donor Screen Color Key nagyságrenddel jobb** (MAE 0,010 a CFA4 0,108–0,114 ellenében): a donor-kulcsoló az áttetszést becsüli, a CFA4 két kulcsolója nem. Ez a legerősebb, egyértelmű különbség.
2. **Spill-elnyomás:** a donor Screen Color Key spill-je 0 a korongon és a hajon (a CFA4 Ultra 0,03, a Color Key 0,09–0,32), a matte-hibája a koronggal az Ultra Defaultnál kicsit kisebb (0,070 / 0,079), az élen is jobb (0,33 / 0,42).
3. **Egyenetlen háttér és zaj:** a donor Screen Color Key rosszabb (uneven leak 0,153 a CFA4 Ultra 0,020 ellenében; noisy leak 0,016 a 0 ellenében) az alapbeállítással; ezt hangolás nélkül nem lehet a kulcsoló vagy a beállítás számlájára írni.
4. **Haj:** a donor nem old meg semmit (hole 0,68–0,74, az Ultra Default 0,55): ez az AI-matte (Z3) indoka marad.
5. **CFA4 Color Key a koronggal és a hajjal jobb matte-t ad** (0,014 / 0,043), mint bármelyik donor-kulcsoló az alapbeállításon, de a spill-t nem szűri.

## Következtetés a VFX-5 sorrendjére (nem döntés)
A mért tényalap szerint a **donor Screen Color Key** (áttetszés, beépített despill) és a **donor Spill Suppressor / Difference Matte** a legérdemesebb első átvételi sor; a CFA4 Color Key megtartandó. A donor Color/Linear Color Key átvételére a mérés nem ad okot.

## Mit nem állít, és mit nem mértem
- **Rögzített, hangolatlan beállítások** (alapértékek, egy-egy tűrés); a donor-kulcsolók optimuma nincs megkeresve, a CFA4-é sem újra; a különbségek kis része beállítás-különbség lehet.
- **Színtér-érzékenység:** a donor kulcsolói lineáris és kódolt bemeneten eltérően viselkednek (mindkét táblázat a harness kimenetében van); a CFA4 saját útvonala a lineárisat használja, ezért ez a vonatkozó. Az, hogy a donor Color Key tűrése melyik térre van hangolva, itt nem eldöntött.
- Nem mértem: mozgás/villogás (`motion`), sebesség, GPU, gépközi zaj (referenciagép PENDING), kamerás anyag (nincs licenc, saját kód a szabály), a donor `Image` ↔ CFA4 `Buf`/`Frame` leképezést.
- A pontozás a CFA4 mérőjének **újraimplementálása** a harnessben (ugyanazok a definíciók, nem ugyanaz a függvény): a CFA4-sorokat a Z0 dokumentumból vettem át, nem újrafuttattam.
