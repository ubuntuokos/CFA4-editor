# CFA4-VIDEO-EXTERNAL-SOURCES-001 – előzmények jegyzéke

> **Állapot:** JÓVÁHAGYVA – végleges (1.1; 2026-12-06-án István jóváhagyta az átköltözésre vonatkozó pontosítást). István 2026-12-06-án (Europe/Budapest, 00:24) jóváhagyta. Az R1.14a szerint jóváhagyás után került változatlan tartalommal a `docs/plans/` mappába. Csak tényeket rögzít, döntést nem hoz.
> **Cél:** a projekt minden előzménye a repóban legyen, amiből a munka készül (István kérése, 2026-12-06).
> **Idő:** Europe/Budapest, ha nincs más jelölés. **Forrás** oszlop: honnan tudom; ami nem ellenőrizhető a repóból, azt jelöltem.

## 1. Időrend

| Mikor | Esemény | Forrás |
|---|---|---|
| 2026-11-15 | A CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001 v2.0 és annak teljes elemzése alapján elkészül a CFA4-VIDEO-EXTERNAL-SOURCES-001 v1.0; a V-1–V-14 döntéseket István meghozza. | `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md`, 11. fejezet |
| 2026-11-15, 23:40 | István jóváhagyja a tervet (FINAL-1.0). A jóváhagyás a tervre szól, nem megvalósítási engedély; F0–F6 külön engedélyt igényel. | a terv fejléce |
| 2026-11-20, 21:54 | A terv a `main`-re kerül (a korábbi tárolóban #1387, merge commit `e305aeec`). **Nem ellenőrizhető ebből a tárolóból**, a #2088 leírásából ismert. | korábbi #2088 leírás (a tároló már nem érhető el) |
| 2026-11-29, 10:17 | István feloldja a korlátozást az F0-ra. Az F0 a korábbi tárolóban a #2088 PR (Ready for review), Gazda-issue: #2089. | korábbi #2088 leírás |
| 2026-11-29, 18:17 körül | István kéri az F1–F6 fejlesztésének átvételét, ha senki nem fejleszti. Ellenőrzés a korábbi tárolóban: csak az #2088 nyitott, más PR, ág, claim nincs. Zár-issue: #2143 (korábbi tároló). | ez a szál |
| 2026-11-29, 18:36 | István elfogadja az E-1–E-3, N-1, N-2 döntéseket (az F1 terv 0. és 6. fejezete). | F1 terv |
| 2026-11-29, 18:39 | István jóváhagyja az F1 megvalósítási tervet (FINAL 1.0), csak az F1-re. | F1 terv |
| 2026-11-30 és 12-05 | Az F1 kód nem indult el a jóváhagyás után: az E-3 szerint az F1 az F0 beolvasztása után indul, a kérdést István kártyán döntötte el (2026-12-05). Helyi, nem commitolt kódvázlat nem került be sehova. | ez a szál |
| 2026-12-05, 23:10 | István döntése: az F0 előbb, külön PR-ban kerül a `cfa4-editor` tárolóba. | ez a szál |
| 2026-12-05 | A projekt átköltözött az új tárolóba (a REPO-SLUG-001 PR, #4, az „új tárolóra” hivatkozik, a PR-ok a régi tárolóból átvitt ágak). A munkatároló az `ubuntuokos/cfa4-editor`. A korábbi tárolóban tévedésből nyílt #2183 (F1 terv) és #2184 (Gazda) lezárva; a tároló Istvánnak már nem érhető el. | ez a szál |
| 2026-12-05 | `cfa4-editor`: zár #34, F1 terv #35 (Gazda #36), F0 #37 (Gazda #38). | ez a szál |

## 2. Döntések összefoglalva

- **Terv:** V-1–V-14 (a terv 11. fejezete). Harmadik fél scraperei kizárva, nincs titok, nincs fizetős API, hét tiltott kategória, a letöltés csak ÁSZF-engedéllyel.
- **F1 terv (E-1–E-3, N-1, N-2):** az `external` mező séma v18 (a v17 foglalt); az F3 tervét az F3 előtt újra kell írni (a `cfa4-fetch` már létezik); a trait- és `FetchPlan` típusok az F3-ban készülnek; az F1 az F0 után indul, István 2026-12-05-i döntése szerint az F0 külön PR.
- **Szabály (R1.14a, 2026-12-05):** a terv jóváhagyásig csak md-fájl, PR nélkül.

## 3. Ami hiányzik a repóból

| Hiányzó anyag | Állapot |
|---|---|
| A CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001 v2.0 és teljes elemzése (2026-11-15) | Nincs a `docs/` mappában, és nincs meg ennek a munkamenetnek. A terv 0. fejezete és 6. fejezete hivatkozik rá. Az eredeti elveszett (István, 2026-12-06). Helyette a jóváhagyott, „nem az eredeti” jelölésű [rekonstrukció](CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001-2.0-REKONSTRUKCIO.md) van a `docs/plans/` alatt; az eredeti szöveg csak a donor- és AI_modules-tár elérésével írható újra. |
| A korábbi #2088 (F0) diffje | A korábbi, átköltözés előtti tároló nem érhető el. Az F0 a terv 8. fejezetéből készült újra (#37). |
| A terv donor-tárára és az AI_modules tárra (`fc8b7335`, `25f6cb31`) mutató hivatkozások | Más tárak, a tervben rögzített állapotra; a repóba másolásuk nem része ennek a jegyzéknek. |

## 4. Előzményjegyzet a régi tároló számairól (D-12, 2026-12-10)

A #1387, a #2088, a #2089 és a #2143 a projekt átköltözése előtti tároló számai. Ebben a tárolóban (`ubuntuokos/CFA4-editor`) nem ezek az azonosítók érvényesek. Az 1. fejezet időrendje szándékosan megőrzi őket, mint az akkori események számait.

| Régi tároló | Mi volt | Ebben a tárolóban (ellenőrizve 2026-12-10, `main` `a2385623`) |
|---|---|---|
| #1387 (merge `e305aeec`) | a terv beolvasztása, 2026-11-20 | nincs külön szám; a terv a `main`-en van. A régi merge ebből a tárolóból nem ellenőrizhető |
| #2088 | F0 PR | #37, beolvasztva 2026-12-06 |
| #2089 | F0 Gazda-issue | #38, lezárva |
| #2143 | átvételi zár | #34, nyitott átvételi issue |

A 2026-12-06-i sorszámjegyzet (VISION 187, SECURITY D5 128) a mai `main`-en már nem az aktuális hely. Ellenőrizve 2026-12-10-én: a külső videóforrás bejegyzése a `VISION.md` 188. sora, a felhős kérdés a 187., a publikálás kérdése a 185., a modell-letöltés mondata a 155. A `CFA4-SECURITY-001.md`-ben a letöltő sor a 83., a D4 a 130., a D5 a 131., a D8 a 134. A `ce8057bb`-hez kötött régi sorszámok a terv forráslistájában maradnak.
