# BacklotHub 21. lépcső – Equipment Management: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.19 · **Előfeltétel:** 15. lépcső · **Állapot:**
G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.19)

- technikai eszközök;
- eszközcsoportok;
- állapot;
- foglalás;
- kiadás és visszavétel;
- karbantartási adatok;
- produkciós hozzárendelés.

Az eszköz itt **fizikai** felszerelés (kamera, objektív, világítás, hangtechnika, grip, adathordozó). Nem
azonos a 8. lépcső „assetjével” (produkciós digitális elem). A felületen és a kódban ezért a neve
`equipment`, nem `asset`.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Eszközkezelési terv vagy kód | **Nincs** |
| Resource Planning G1 (`Resource` típusa: `person`, **később `equipment`**) | Az eszköz a meglévő erőforrásmodell újabb típusa; foglalás, elérhetőség és ütközés ugyanott |
| Calendar G1 | A foglalás és a kiadási időszak a naptárban |
| Location G1 | Az eszköz tárolási helye (raktár, stúdió) és a forgatási helyszín, ahová kiadják |

## 3. CFA3/FA3

Eszközkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Snipe-IT** | `grokability/snipe-it` @ `297b1d40`: `app/Models/Asset.php`, `Checkoutable.php`, `CheckoutRequest.php`, `CheckoutAcceptance.php`, `Maintenance.php`, `PredefinedKit.php`, `Location.php` | AGPL-3.0 | Eszköz sorozatszámmal és állapottal; kiadás és visszavétel személyhez vagy helyhez, átvételi elfogadással; karbantartás típussal; előre összeállított készlet (kit) | **Csak referencia** (PHP, AGPL), de a kiadás–átvétel–karbantartás minta teljes |
| Rentman, Flex, Current RMS (bérlőcégek rendszerei) | Nyilvános dokumentáció | – | Csomaglisták, bérlési időszak, sérüléskezelés | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`EquipmentType`** (katalógus): kategória (kamera, objektív, világítás, hang, grip, adathordozó …),
  gyártó, típus, műszaki adatok (jsonb).
- **`Equipment`**: UUIDv7 (egyben `Resource`, `equipment` típussal), típus, leltári szám, sorozatszám,
  tulajdon (saját, bérelt: bérbeadó, bérleti időszak), állapot (`available`, `reserved`, `checked_out`,
  `maintenance`, `damaged`, `retired`), tárolási hely.
- **`EquipmentKit`**: eszközcsoport, egyben foglalható és kiadható (pl. „A-kamera csomag”).
- **Foglalás:** a Resource Planning foglalása; ütközés, ha ugyanazt az eszközt két produkció vagy egység
  ugyanarra az időre foglalja.
- **Kiadás és visszavétel** (`EquipmentCheckout`): kiadás stábtagnak (Crew) vagy helyszínre (Location),
  időponttal, állapotfelméréssel, megjegyzéssel; visszavételkor állapot és hiány rögzítése. A státuszváltás a
  Workflow Engine eszközfolyamata (foglalva → kiadva → visszavéve), auditálva.
- **Karbantartás** (`MaintenanceRecord`): típus (javítás, kalibrálás, tisztítás, szenzortisztítás),
  időpont, költség (#15 pénznemmel), következő esedékesség. Esedékes karbantartás alatt az eszköz nem
  foglalható; figyelmeztetés a 12. lépcsőtől.
- **Produkciós hozzárendelés:** foglalás produkcióhoz és opcionálisan forgatási naphoz (23.) vagy jelenethez.
- **Költség:** bérleti díj és karbantartás a Budget Trackinghez (24.).
- **Parancsok:** `equipment.*`, `equipment.checkout`, `equipment.checkin`, `equipment.maintenance.*`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Eszköz, csoport, állapot | Own Implementation Required (Snipe-IT mint referencia) |
| Foglalás, elérhetőség | Existing Plan (15. lépcső, új erőforrástípus) |
| Kiadás, visszavétel, karbantartás | Own Implementation Required; folyamat a Workflow Engine-nel |
| Költség | 24. lépcső |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
