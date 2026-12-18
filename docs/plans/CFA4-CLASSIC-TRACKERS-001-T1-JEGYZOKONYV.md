# CFA4-CLASSIC-TRACKERS-001 — T1 jegyzőkönyv: követési mérőkészlet

Állapot: **JÓVÁHAGYVA** (István, 2026-12-08). Dátum: 2026-12-08.
Kód: `crates/render/src/track_bench_tests.rs` (a főágon, #409).

## Mit mér
Kilenc szintetikus sorozat, ismert mozgással, mindkét klasszikus követőre ugyanúgy pontozva: a követő által jelzett objektumközéppont és az igazi közép távolsága kockánként, amíg a követő el nem veszíti az objektumot. Minden kép kódban, determinisztikusan készül (nincs fájl, nincs commitolt média). 320×260 kép, 35 px sugarú objektum, 20–25 kocka.

## Mért eredmény (képpont)
| Sorozat | Pontkövető: kocka / átlag / max | Korrelációs: kocka / átlag / max |
|---|---|---|
| lassú sodródás | 24 / 0,14 / 0,29 | 24 / 0,44 / 0,71 |
| gyors mozgás (11 px/kocka) | 19 / 0,03 / 0,05 | 19 / 2,10 / 3,04 |
| gyorsuló | 18 / 0,74 / 1,50 | 19 / 1,05 / 2,26 |
| növekvő | 19 / 0,21 / 0,63 | 19 / 0,32 / 0,54 |
| forgó | 19 / 0,83 / 1,83 | 19 / 0,47 / 1,06 |
| sima (jegyek nélküli) objektum | **0** (nincs sarok) | 24 / 0,97 / 1,35 |
| mozgáselmosódás | 19 / 0,11 / 0,24 | 19 / 0,77 / 1,07 |
| zaj | 19 / **4,16 / 6,41** | 19 / 0,72 / 1,91 |
| részleges takarás (8.–14. kocka) | **7** / 0,02 / 0,02 | 23 / 0,35 / 1,15 |

## Következtetések
- A két követő kiegészíti egymást: a pontkövető pontosabb éles, texturált, merev tartalmon (gyors mozgás 0,03 px), a korrelációs szűrő viszont elviseli a sima objektumot, a zajt és a takarást.
- **A pontkövető gyenge pontjai** (a T2 tárgya): zajra az átlaghiba 4,16 px (a többihez képest 5–30-szoros), takarásnál megáll a 7. kockánál, és nem folytatja, amikor az objektum újra látszik; jegyek nélküli objektumot nem követ.
- A korrelációs szűrő gyengébb gyors mozgásnál (átlag 2,10 px, max 3,04 px), ez a legnagyobb pontatlansága.
- Minden sorozaton a követő végig megtartotta az objektumot, kivéve a fent jelzett pontkövetős eseteket.

## Rögzített alapértékek
A tesztek (`point_tracker_keeps_its_baseline`, `correlation_tracker_keeps_its_baseline`) a mért érték kb. 50 %-os ráhagyásával + fél képponttal rögzítik a küszöböt: ha egy követő rosszabb lesz, a teszt elbukik; ha jobb, a küszöb szigorítható. A T2 lezárásakor a pontkövető takarás- és zajsorai szigorítandók.

## Eltérés a tervtől (jelzem, R1.2)
A terv „mért alapérték a referenciagépen” feltételt írt. A pontossági számok determinisztikusak (nem függenek a géptől), ezért a cloud-környezetben mért érték ugyanaz, mint a referenciagépen lenne. **Futási idő nincs a mérésben**, mert az a referenciagépet igényli (docs/development/reference-machine.md); ezt a T2 vagy egy külön mérés pótolhatja. Ha ragaszkodsz hozzá, jelezd.

## Nem ellenőriztem
A teljes workspace-tesztet helyben nem futtattam (csak a `cfa4-render`: 366 sikeres); a teljes validáció a gazda címkéjére vár.
