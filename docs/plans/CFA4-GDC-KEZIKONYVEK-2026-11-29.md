# GDC kézikönyvek áttekintése (jóváhagyásra, 2026-11-29)

> **Állapot: a benne lévő javaslatok eldöntve (István, 2026-12-06: „javaslatok elfogadva”); a terv (md-fájl) jóváhagyása függőben.** A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a korábbi állapotot írják le.

Forrás: https://www.gdc-tech.com/support/manuals/ (letöltve 2026-11-29). Állapot: **javaslat, nem terv**, jóváhagyásra. Jelölés: **[T]** = tény a kézikönyvből, **[K]** = következtetés / javaslat.

## 1. Rövid eredmény

**[T]** A GDC kézikönyvek üzemeltetési és telepítési leírások (webes felület, automatizálás, tárolás, hangfeldolgozás). **Nem tartalmaznak** kodekspecifikációt: nincs benne bitráta-korlát, JPEG 2000 profilszint (Rsiz/Ccap), HTJ2K, IMF-támogatás vagy MXF-megkötés. A szöveges keresés ezekre (HTJ2K, IMF, ST 2067, Mbps, Rsiz) a hat átnézett felhasználói és két telepítői kézikönyvben nem hozott találatot (az „IMB" a Integrated Media Block rövidítése, nem az IMF).

**[K]** A CFA4 kodekmunkához ezért közvetlen műszaki követelményt nem adnak; a hasznuk a cél-lejátszók **képességeinek és kompatibilitási szokásainak** dokumentálása a DCP-exportnál.

## 2. A kézikönyvek listája (29 PDF)

Eszközök: QMS1000, ACS-2800/2800L, PMA-1000/2000, SR-1000 (+S1 Kit Plus), SR-5400C, SR-5520, SX-4000, SX-3000, LPU-1000, TMS-2000, CLA-2000, AIB-2000v2/3000, AE-6703, Espedeo DAC-28xx és PM-2000A.
Letöltve és átolvasva (szövegkivonat): **SR-1000, SR-5400C, SR-5520, SX-4000, SX-3000, TMS-2000** felhasználói kézikönyv, továbbá az **SR-1000** és **SX-4000** telepítői kézikönyv. A többi (hangprocesszor, tárhely, kapcsolódobozok, Espedeo) a kodekmunkához nem releváns, nem olvastam át.

## 3. Releváns tények

| # | Tény **[T]** | Forrás |
|---|---|---|
| 1 | SR-5520: 4K@96 fps (2D) és 4K@48 fps/szem (3D) nagy képfrekvenciájú (HFR) DCP-lejátszás | SR-5520 kézikönyv, 1. fejezet |
| 2 | SR-5400C: 4K 3D és legfeljebb 4K@96 fps | SR-5400C kézikönyv, 1. fejezet |
| 3 | Az SX-4000 telepítés utáni tesztje MPEG-2 és JPEG 2000 lejátszást, Scope/Flat/3D tartalmat ellenőriz | SX-4000 telepítői, 14. fejezet |
| 4 | HFR 3D beállítás 24/48/60 fps-hez külön (FRM 6:2, 4:2, 2:2) | SX-4000 telepítői, 7.4 |
| 5 | Az SX-3000/4000 hálózati adást (multicast) MPEG-2 vagy H.264 videóval, AC3 vagy MPEG-2 hanggal fogad | SX-4000 kézikönyv, élő bemenet |
| 6 | Az IMB-szinkronlejátszás (két szerver) **csak JPEG 2000** tartalommal működik, MPEG nem | SR-1000 kézikönyv, szinkron fejezet, 4. megjegyzés |
| 7 | Két feliratmód: SMPTE (428-7) és Interop (régi); „Legacy" opció a japán feliratok kompatibilitásához; SMPTE esetén SMPTE-kompatibilis RPL küldhető a vetítőnek | SR-1000, SR-5520, SX-4000 |
| 8 | Hang: SMPTE hangcsatorna-címkék szerinti kimenet, 48 kHz-es kimenet; 96 kHz „a jelenlegi verzióban nem támogatott" | SR-1000 |
| 9 | Immersive hang: IAB (belső dekódolás, 16 csatorna) vagy külső Dolby Atmos; IAB-hoz licenc és konfigurációs fájl kell | SR-1000, SR-5520, SX-4000 |
| 10 | Tartalom-ellenőrzés: „Quick Verify", azonnali teljes és ütemezett teljes ellenőrzés (CPL/PKL); hibaleírás állapotlapon | SR-1000, 6. fejezet |
| 11 | Beolvasás: csomag vagy CPL szintű ingest, KDM külön; van „gyorsabb, de kevésbé megbízható" beolvasási opció | SR-1000 |
| 12 | SMPTE audit napló (SMPTE log) kinyerhető | SR-1000, SR-5520 |
| 13 | A TMS-2000 szerver-kategóriái között vannak más gyártók (Qube, Dolby, Sony, Christie, IMAX) is | TMS-2000, Preferences |
| 14 | A TMS egyes beállításai az ASSETMAP-ot javítják, ha a megjegyzésszöveg nem felel meg az SMPTE XSD-nek | TMS-2000 |

## 4. Következtetések és javaslatok **[K]**

1. **HFR-célprofil a DCP-exportnál.** A 4K@96 (2D) és 4K@48/szem (3D) a gyakorlati felső határ a GDC IMB-kre. Javaslat: a DCP-export érvényesítője (WP DCP-validálás) figyelmeztessen, ha a kért képfrekvencia/felbontás ezen kívül esik; ez **figyelmeztetés legyen, nem tiltás**, mert más gyártók többet bírhatnak. A tényleges DCI-határokat az ISDCF-tesztleírásból és az SMPTE ST 429-x szabványokból kell venni, nem innen.
2. **Szinkronlejátszás.** Az IMB-szinkron csak JPEG 2000-rel megy, ezért az exportnál a „többszerveres vetítés" célja nem használhat MPEG/H.264 DCP-t. Ez dokumentációs megjegyzés a DCP-export súgójába, kód nem kell hozzá.
3. **Feliratok.** Az SMPTE/Interop kettősség a tesztmátrixba való: legyen DCP-tesztcsomag Interop és SMPTE feliratos változattal is, és japán (CJK) felirattal is, mert a „Legacy" opció ismert kompatibilitási problémára utal.
4. **Hang.** Az exportnál 48 kHz az alap; 96 kHz-et a GDC szerint nem minden IMB játszik le. Javaslat: 96 kHz kimenet esetén a validátor jelezze a kockázatot.
5. **HTJ2K / IMF.** A GDC kézikönyvek **nem erősítik meg**, hogy ezek az IMB-k HTJ2K-t vagy IMF-et játszanának. Ne feltételezzük a támogatást; HTJ2K DCP-t csak az ST 429-x és ST 2067-21 alapján, külön megerősített lejátszó-oldali forrással ígérjünk. Ha István szerzi a GDC-től a „Capabilities" lap kimenetét vagy egy műszaki lapot (datasheet), az dönthet ebben.
6. **Ellenőrzés mint minta.** A GDC háromszintű ellenőrzése (gyors, teljes, ütemezett) jó minta a CFA4 DCP-validátor kimenetéhez (gyors: szerkezet/hash-mentes; teljes: hash- és méretellenőrzés).

## 5. Mit nem tudtunk meg (hiányzó források)

- A GDC **adatlapjai** (datasheet) és az IMB „Capabilities" lapja: ezekben lennének a támogatott J2K-profilok és bitráták. A kézikönyvek oldalán nincsenek; a gdc-tech.com termékoldalairól érdemes külön megnézni (nem csináltam meg, mert a megbízás a kézikönyvekre szólt).
- A hangprocesszor-, tárhely- és kapcsolódoboz-kézikönyveket nem olvastam át, mert nem kodekrelevánsak.
- A PDF-ekből szöveget nyertem ki (`pdftotext`); az ábrákban/táblázatképekben lévő adat kimaradhatott.

## 6. Mit javaslok a tervekbe írni (jóváhagyás után)

- DCP-validálás WP: HFR-figyelmeztetések (1., 4. pont) és a feliratteszt-mátrix (3. pont).
- DCP-export súgó: szinkronlejátszás csak J2K (2. pont).
- Nyitott kérdés az ownernek: kell-e a GDC adatlap/Capabilities lap (5. pont)?

Fájlok: a letöltött PDF-ek a munkakönyvtárban maradtak (nem kerülnek repóba; szerzői jogvédett anyag).
