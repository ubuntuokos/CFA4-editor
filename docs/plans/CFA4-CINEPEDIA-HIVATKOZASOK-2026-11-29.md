# Jóváhagyásra: a Cinepedia „References” oldal és a projektfájlok összevetése

> **Állapot: a benne lévő javaslatok eldöntve (István, 2026-12-06: „javaslatok elfogadva”); a terv (md-fájl) jóváhagyása függőben.** A tartalom változatlan; a „jóváhagyásra / nem kerül PR-ba” megjegyzések a korábbi állapotot írják le.

Ez nem kerül PR-ba. Forrás: https://cinepedia.com/references/ (mkpe consulting, oldal beolvasva 2026-11-29-én; a hivatkozott szabványok szövegét az oldal nem tartalmazza, csak IEEE Xplore / SMPTE / ISDCF linkeket). Nincs fejlesztés, amíg ezt nem hagyod jóvá.

## A. Tények

### A.1 Mit sorol fel az oldal
Szabványok: ST 428-1, RP 431-2, ISO/IEC 15444-1; ST 429-2/-3/-4/-5/-6/-7/-8/-10/-16, RFC 4122; ST 377, 379, 390; ST 430-1/-2/-3/-4/-5/-6, RDD 20; ST 428-2, 428-12, 377-4, ISDCF Doc 4; ST 428-7, 428-10, 429-5, 429-12, 430-10, 430-11. További linkek: ST 431-1, DCI, ASC kijelző-értékelés, ISDCF dokumentumok és névadás (DCNC), Interop DCP dokumentáció, két prezentáció (NAB 2002, SMPTE Interop–SMPTE DCP).

### A.2 Mi volt meg a projektfájlokban (feltöltés előtt)
ST 429-3…-20 (gyökér), ST 377-1/-2/-4/-41/-42, 378, 380, 382, ST 429-2 csak a 2009-es „Version_” fájl, ISDCF Doc 15, ISDCF DCP-teszt utasítás.

### A.3 Ami hiányzott, és ma letöltöttem
A SMPTE nyilvános kiadási oldaláról (pub.smpte.org, ingyenes, a korábbi feltöltések is onnan valók; szerzői jogvédett, repóba nem kerül, csak számmal hivatkozunk). Új, külön mappa: **`/mnt/project-files/smpte/dcp-cinepedia/`** (PDF-ek a mappában, az eredeti „-pub.zip” csomagok a `zip/` alatt, 30 csomag).

| Szabvány | Kiadás | Cím / tartalom |
|---|---|---|
| ST 429-2 | 2023-09-12 | DCP működési megszorítások (legújabb; eddig csak a 2009-es volt meg) |
| ST 428-1 | 2019 | DCDM képkarakterisztika |
| ST 428-2 | 2006 | DCDM hang (24 bit, 48/96 kHz) |
| ST 428-3 | 2006, **visszavont** | hangcsatorna-leképezés; helyét az ST 377-4 vette át |
| ST 428-7 | 2014 | DCDM felirat (a repóban 2007/2010/2014-et már olvassa a `captions`) |
| ST 428-9 | 2008 | képpixel-szerkezet, SDI formázás |
| ST 428-10 | 2008 | closed caption / closed subtitle |
| ST 428-11 | 2013 | további frame rate-ek (25/30/50/60/96/100/120) |
| ST 428-12 | 2013 | közös hangcsatornák és soundfield-csoportok |
| ST 428-19 | 2010 | AFR2/AFR4 SDI formázás |
| ST 428-21 | 2011 | archív frame rate-ek |
| ST 430-1 | 2023 | KDM |
| ST 430-2 | 2017 | digitális tanúsítvány |
| ST 430-3 | 2012 | általános extra-theater üzenet (ETM) |
| ST 430-4 | 2008 | naplórekord-formátum |
| ST 430-5 | 2023 | biztonsági napló esemény-osztályok |
| ST 430-6 | 2010 | auditórium biztonsági üzenetek |
| ST 430-7 | 2008, **visszavont** | Facility List Message (régi) |
| ST 430-9 | 2008 | Key Delivery Bundle |
| ST 430-10 | 2010 | Aux Content Synchronization Protocol |
| ST 430-11 | 2010 | Auxiliary Resource Presentation List (ARPL) |
| ST 430-14 | 2022 | digitális szinkronjel és aux-adat átviteli protokoll |
| ST 430-15 | 2017 | Facility List (XSD-vel) |
| ST 430-16 | 2017 | Extended Facility List Message (XSD-vel) |
| ST 431-1 | 2006 | képernyő-fénysűrűség és színezet (névleges 48,0 cd/m² = 14 fL) |
| RP 431-2 | 2011 | referencia vetítő (Annex C: xenon primerek, fehérpont) |
| ST 379-1 / 379-2 | 2009 / 2010 | MXF Generic Container / Constrained GC |
| ST 390 | 2011 | MXF OP-Atom |
| RDD 20 | 2010 | CineLink 2 (média-blokk és projektor közötti kapcsolat) |

### A.4 Ami nem jött le, és miért
- **ISDCF dokumentumok:** nem töltöttem le (a `files.isdcf.com` 429-et adott). Már nem is kell: István feltöltötte őket (Doc 3, 4, 5, 7–15, DCI 1.5.1, HDR és Direct View addendum, RDD 52/57), és az ISDCF-dokumentumok szál dolgozza fel őket. Ebben az md-ben nem nyúlok hozzájuk. A Doc 2 és Doc 6 a coordinator felsorolásában nincs: ha kell, külön kérdés.
- **ISDCF Doc 1 (névadás, DCNC)** nem PDF, hanem a registry-oldal (registry-page.isdcf.com).
- **ISO/IEC 15444-1 (JPEG 2000)**: fizetős (ISO), nem töltöttem. A J2K-kodek terve ezt már a szabvány szövege nélkül, ST 429-4-re és a JPEG 2000 nyilvános anyagaira építi.
- **ST 428-6** (SMPTE oldalon nincs), **ST 431-2** (a mai RP 431-2 a utódja), **ST 430-8**: nincs közzétett csomag.
- IEEE Xplore (a Cinepedia fő hivatkozási helye) fizetős, ezért a SMPTE saját oldalát használtam.
- Letöltés-ellenőrzés: minden fájl érvényes ZIP volt, bennük PDF/XSD/XML; programot nem futtattam belőlük. Szöveges teljes átolvasás **nem** történt, csak címek és a lent idézett tények (48 cd/m², frame rate-lista, ST 430-10 hatóköre) lettek ellenőrizve.

### A.5 Mit mond ma a repo ezekről (grep a `docs/` és a crate README-k között)
- Hivatkozza: ST 428-1, 428-2, 428-7, 428-21, 430-1/-2/-3, 379-1/-2, 390, 377-4, ISDCF Doc 2 és Doc 15; CINECERT 2.3 tervben a szabványmátrix (487–520. sor) ezekre épül.
- Nem hivatkozza sehol: ST 428-10, 428-11, 428-12, 428-19, 431-1, RP 431-2, ST 430-4/-5/-6/-9/-10/-11/-14/-15/-16, RDD 20, ISDCF Doc 4/5/7/9/10/11/13.
- **Tényhiba a CINECERT 2.3 tervben (301. sor):** „ISDCF Doc 2 (Digital Cinema Naming Convention)”. Az ISDCF oldala szerint a névadás **Doc 1**, a Doc 2 az „SMPTE DCP és Interop DCP összehasonlítása” (tájékoztató). A 249. és 520. sor ugyanezt a számot használja.
- A DCP-felirat a `captions`-ban kész, a titkosítás (ST 429-6, 430-1/-3) a 2.3 terv szerint hatókörön kívül, csak olvasás.

## B. Következtetések (javaslat, nem tény)

| # | Javaslat | Miért | Hová |
|---|---|---|---|
| 1 | **ISDCF Doc 1/2 felcserélés javítása** a CINECERT tervben (301., 249., 520. sor): névadás = Doc 1 (DCNC registry), Doc 2 = átmeneti összehasonlítás | téves hivatkozásból téves generátor/ellenőrző lenne | CINECERT (md-módosítás, jóváhagyás után) |
| 2 | **ST 429-2:2023 beemelése** a hangkorlátok és csatornakonfigurációk ellenőrzésébe (`DCP.AUD.001`), a 2009-es helyett | a legfrissebb kiadás; a korábbi javaslat (`mxf-st429`) is a kiadások közti eltérést kérte | DCP-VALIDATION |
| 3 | **ST 428-11 és 428-21 vs. a DCP-export frame rate-listája** (25/30/50/60/96/100/120 fps, archív ráták) | az IAB 96/100/120 fps-éhez és az ST 429-13-hoz kell; ma nincs hivatkozva | DCP-export, WP09 |
| 4 | **ST 428-12 (soundfield-csoportok, csatornaneveket) és ST 428-2 (24 bit, 48/96 kHz)** a hang-MCA ellenőrzésbe, ISDCF Doc 4-gyel együtt (a Doc 4 feltöltve, az ISDCF-szál dolga) | a 16 csatornás kiosztás és a MainSound konfiguráció (CPL `MainSoundConfiguration`) alapja | WP10 / IAB (nincs ütközés a 10-IAB-C-vel) |
| 5 | **ST 428-10 + ST 429-12 (closed caption/subtitle) + ST 430-10/-11 (aux sync, ARPL)** a WP15 akadálymentesítésbe | a Cinepedia „Accessibility” szekciója ugyanezt a láncot használja: CCAP track, külső eszköz szinkronja; a terv a CCAP-t említi, a 430-10/-11-et nem | WP15 |
| 6 | **ST 431-1 + RP 431-2** a színkezelés és a „referenciafehér 48 cd/m²” (CINECERT 247. sor) forrásaként hivatkozni | ma a 48 cd/m² forrás nélkül áll a tervben; a szabványban 48,0 cd/m² (14 fL) névleges | `cfa4-color` dokumentáció / WP07 |
| 7 | **ST 430-4/-5/-6/-9/-14/-15/-16, RDD 20, ST 428-9/-19, 430-7 (visszavont): nem tervezzük** | média-blokk/mozi-oldali működés, SDI és vetítő-interfész; szerkesztő/mastering termék nem implementálja | csak a szabványmátrixban „nem cél” sor |
| 8 | **ST 430-15/-16 (Facility List)** mégis érdemes egy sor: a KDM-célok (tanúsítvány-lista) importja a 2.3 tervben már szerepel; a Facility List a mozik tanúsítványainak tipikus szállítási formája | csak akkor, ha a titkosítás hatókörét a tulajdonos kinyitja (CineCert D3) | CINECERT D3 döntés |
| 9 | **ST 379-1/-2, ST 390** (MXF GC, OP-Atom): a `crates/mxf` README már hivatkozza; a mostani PDF-ekkel az érintett ellenőrzéseket (OP-Atom egyfájlos track file, GC ele-típusok) lehet a 377-1:2019 + 429-20 lelet mellé tenni | a 429-20 szerinti `DCinema` minta javítása úgyis a DCP-export dolga | `mxf` / DCP-VALIDATION (lásd `mxf-st429-szabvanyok-2026-11-29.md`) |
| 10 | **ISDCF dokumentumok:** Doc 4 (hang), 9/10 (felirat), 11 (hangosság), 13 (jelnyelv), 5 (KDM) terv-bejegyzése | a CINECERT terv jelnyelvi videót és hangsávokat említ, de forrás nélkül | az ISDCF-szál dolga (a dokumentumok feltöltve); innen csak a hivatkozási igény |

## C. Döntést igénylő pontok

1. Jóváhagyod az 1–6. javaslatot (terv-/szabványmátrix-szöveg és ellenőrzési tételek, kód nélkül), a 7–8.-at (nem cél / döntésre vár), a 9-et (ráteszem a meglévő 429-20 lelet mellé)?
2. (Elesett: az ISDCF dokumentumokat az ISDCF-szál kezeli.)
3. Ez az md melyik tervszálhoz menjen: a CINECERT és DCP-VALIDATION projektek gazdáinak jelzés a Gazda issue-n át, a saját PROCODEC területemen nincs teendő?

## D. Nyitott / nem ellenőrzött
- A szabványok teljes szövegét nem olvastam végig; a 6. pont tényeit (48 cd/m², 14 fL) és a 428-11 frame rate-listát a PDF szövegéből idéztem.
- A „SMPTE DCP Migration Project” (smptedcp.com) oldal bejelentkezést kér (Google), tartalma nem elérhető innen.
