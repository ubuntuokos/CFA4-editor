# BacklotHub 24. lépcső – Budget Tracking: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.21 · **Előfeltétel:** 15. és 23. lépcső ·
**Döntések:** #15 (pénznem), #29 (árfolyam) · **Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.21)

- költségkategóriák;
- tervezett költségek;
- tényleges költségek;
- költséghelyek;
- produkciós költségkövetés;
- eltérésvizsgálat;
- költségriportok.

„Ez a modul első körben követési és tervezési képességeket biztosít, nem teljes könyvelési rendszert.”
Ezért nincs főkönyv, áfabevallás, számlázás vagy banki egyeztetés. A tényleges költség rögzítés vagy import, a
könyvelés a produkció könyvelőprogramjában marad.

## 2. CFA4 és korábbi lépcsők

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Költségkövetési terv vagy kód | **Nincs** |
| #15 (eldöntve): alapértelmezett pénznem a regisztrációs országé, minden ISO 4217 pénznem támogatott, referencia EUR vagy USD; minden összeg pénznemmel és árfolyamdátummal | **Kötelező alapelv** |
| #29 (eldöntve): napi automatikus EKB-árfolyam, offline a legutóbbi dátummal, kézi felülírás | Az átváltás forrása. Az EKB-letöltés hálózati kérés, amelyet a felhasználó már jóváhagyott |
| TimeTracker G1 (jóváhagyva) | Munkaórák → munkaköltség (díjtétellel) |
| Equipment G1, Cast G1, Location G1 | Bérleti díj, karbantartás, szerződéses díj, helyszíndíj |
| Shooting Schedule G1 | A forgatási napok száma a tervezett költség bemenete |

## 3. CFA3/FA3

Költségvetési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`, `services/budget_service.py` | AGPL-3.0 | Produkciós költségvetés személyenként és részlegenként, napidíj alapján | Csak referencia |
| GnuCash | gnucash.org | GPL-2.0-or-later | Pénzügyi adatmodell, több pénznem, árfolyamkezelés | Csak referencia: teljes könyvelés, ennél jóval több |
| Movie Magic Budgeting, Showbiz Budgeting, AICP-költségvetés | Nyilvános dokumentáció | – | Filmes költségvetési szerkezet: összesítő lap (topsheet), „above the line” / „below the line”, számlaszámos kategóriák | **Funkcionális referencia** a kategóriasablonhoz |

## 5. Javasolt modell (G2-re előkészítve)

- **Pénzösszeg:** `numeric` érték + ISO 4217 pénznemkód; soha nem lebegőpontos szám. Átváltott érték mellett
  mindig ott az árfolyam és annak dátuma (#15, #29).
- **`BudgetTemplate`** (konfigurálható kategóriafa): alapsablon az iparági szerkezettel (above the line: jogok,
  forgatókönyv, rendező, szereplők; below the line: stáb, eszköz, helyszín, díszlet, utómunka, VFX;
  egyéb: biztosítás, jogi, általános költség). Saját sablon felvehető, országonként eltérő is.
- **`Budget`**: produkció, változat (pl. „előzetes”, „jóváhagyott”, „módosított”), állapot a Workflow
  Engine-ben. A jóváhagyott változat zárolt; módosítás új változat.
- **`BudgetLine`**: kategória, költséghely (részleg, egység vagy epizód), mennyiség × egység × díjtétel ×
  szorzó (pl. 20 nap × 1 fő × napidíj), pénznem.
- **`ActualCost`**: tényleges tétel dátummal, partnerrel, kategóriával, költséghellyel, pénznemmel,
  hivatkozással a bizonylatra (Document, File Services). Forrás: kézi rögzítés, CSV-import, vagy származtatott
  tétel (munkaórák, eszközbérlés), amelyet a felhasználó jóváhagy.
- **Eltérésvizsgálat:** tervezett és tényleges, kategóriánként és költséghelyenként; előrejelzés a
  hátralévő tervvel (estimate to complete). Túllépésnél jelzés; értesítés a 12. lépcsőtől.
- **Hozzáférés:** a díjtételek és a szereplődíjak érzékeny adatok, szűkített elérés (M2); M1-ben a helyi
  felhasználó látja (#42).
- **Riportok:** összesítő lap, kategóriánkénti részletezés, eltérésriport; export CSV-be, PDF-be és
  táblázatba (`.xlsx` a G2-n eldöntendő eszközzel).
- **Parancsok:** `budget.*`, `budget.line.*`, `cost.add`, `cost.import`, `budget.report`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Pénznem, árfolyam | Döntés megvan (#15, #29) |
| Kategóriasablon, költségvetési sorok, változatok | Own Implementation Required (iparági szerkezet mint referencia) |
| Tényleges költség, import, származtatott tétel | Own Implementation Required |
| Eltérésvizsgálat, előrejelzés, riportok | Own Implementation Required |
| Könyvelés | szándékosan nem része (terv 4.21) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
