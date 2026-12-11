# BacklotHub 14. lépcső – Document Management: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.20 · **Előfeltétel:** CFA4 File Services
(tervvázlat: CFA4-FILE-SERVICES-001, #43, #45) · **Állapot:** G1-jelentés; a #47-től függ · implementáció
nincs

## 1. Mit kell tudnia (4.20)

- produkciós dokumentumok;
- dokumentumverziók;
- hozzáférési jogosultságok;
- dokumentumtípusok;
- kapcsolódó produkciós objektumok;
- aláírási és jóváhagyási állapotok.

„A fájlok tárolása a CFA4 File Services szolgáltatáson keresztül történjen.”

Tipikus dokumentumok: forgatókönyv-változatok, szerződések, engedélyek (helyszín, zene, archív anyag),
biztosítás, call sheet, átadási specifikáció, jogi nyilatkozatok (release form).

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Dokumentumkezelési terv vagy kód | **Nincs** |
| File Services tervvázlat | A fájl tárolása, kivonata, lezárása (`seal`), mentése (`attachment` vagy külön `document` gyökér) |
| Asset-modell (G1-08: verzió megváltoztathatatlan, új tartalom = új verzió) | Ugyanez a verziózási elv a dokumentumokra |
| Workflow Engine (G1-04) | Dokumentum-jóváhagyási folyamat mint újabb alapfolyamat |
| Search (G1-07, PostgreSQL FTS) | Dokumentumcím, típus és metaadat keresése. A dokumentum **szövegének** indexelése opcionális (PDF-szövegkinyeréssel) |
| PySide6 `QtPdf` | PDF-előnézet a felületen, új függőség nélkül (G3-on ellenőrizendő) |

## 3. CFA3/FA3

Dokumentumkezelési terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Mayan EDMS** | `gitlab.com/mayan-edms/mayan-edms` @ `834ffec1` | **GPL-2.0-only** | Dokumentumtípusok, verziók, metaadat-típusok, munkafolyamat, hozzáférés-szabályozás, aláírás-ellenőrzés | **Csak referencia.** A GPL-2.0-only nem kompatibilis a CFA4 GPL-3.0-or-later licencével, kód nem vehető át |
| **paperless-ngx** | `paperless-ngx/paperless-ngx` @ `d14cfc93` | GPL-3.0 | Dokumentumtípus, címkék, levelezőpartner, szövegkinyerés és -keresés | Referencia. A szövegkinyerés és -keresés mintája |
| **pyHanko** | `MatthiasValvekens/pyHanko` @ `9c98de7b` | MIT | PDF digitális aláírás létrehozása és **ellenőrzése** (PAdES) | **Jelölt függőség**, ha az aláírás-ellenőrzés kell (#47) |

## 5. Javasolt modell (G2-re előkészítve)

- **`DocumentType`** (konfigurálható): név, kötelező metaadatmezők (pl. szerződésnél felek, érvényesség,
  összeg és pénznem a #15 szerint), jóváhagyási folyamat, alapértelmezett hozzáférés.
- **`Document`**: UUIDv7, produkció, típus, cím, kapcsolódó objektumok (`EntityLink`: jelenet, helyszín,
  szereplő, stábtag, asset), állapot (Workflow Engine).
- **`DocumentVersion`**: sorszám, `FileObject` (File Services), feltöltő, megjegyzés, kivonat. Megváltoztathatatlan;
  a jóváhagyás és az aláírás konkrét verzióhoz kötődik (a Review-elv szerint).
- **Hozzáférés:** dokumentumtípusonként és dokumentumonként szerep szerinti láthatóság. A szerződések és a
  személyes adatot tartalmazó iratok (SEC-06) alapból szűkített elérésűek. M1-ben a helyi felhasználó
  mindent lát (#42); az adatmodell M2-re kész.
- **Aláírási állapot** (#47 javaslata): `nincs szükség`, `aláírásra vár`, `részben aláírva`, `aláírva`,
  `lejárt`. Az aláírt példány új verzióként kerül fel. PDF-aláírásnál a pyHanko ellenőrzi az aláírás
  épségét, és az eredmény a verzió mellé kerül.
- **Lejárat:** érvényességi dátum (pl. engedély, biztosítás); a figyelmeztetés a 12. lépcsőtől értesítés.
- **Szöveges keresés:** PDF-szövegkinyerés (opcionális, G2-n választandó eszköz), és a kinyert szöveg az FTS-be
  kerül. OCR M1-ben nincs.
- **Minden művelet auditált**; parancsok: `document.create`, `document.addVersion`, `document.sign.status`.

## 6. Döntést igénylő kérdés

**#47 – Mit jelent az „aláírási állapot”?** Két szint lehetséges:
1. **Követés:** a BacklotHub nyilvántartja, ki írta alá és mikor; az aláírt példány (szkennelt vagy
   digitálisan aláírt PDF) új verzióként kerül fel; PDF-aláírás esetén az épsége ellenőrizhető.
2. **Aláírás a BacklotHubban:** a felhasználó a programból ír alá digitálisan (tanúsítvány, időbélyeg).
   Ehhez kulcskezelés, tanúsítványlánc és jogi megfelelőség kell (eIDAS).

**Javaslat:** az 1. szint az M1-ben. A 2. szint külön döntéssel később, mert jogi és kulcskezelési kérdés,
és a produkciók többnyire külső aláírási szolgáltatást vagy papírt használnak.

## 7. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Fájltárolás | Existing Plan – Approval Required (CFA4-FILE-SERVICES-001) |
| Típusok, verziók, kapcsolatok | Own Implementation Required (Mayan, paperless mint referencia) |
| Jóváhagyás | Existing Plan (Workflow Engine) |
| Aláírás-követés és -ellenőrzés | Donor Candidate (pyHanko, MIT) – #47 |
| PDF-előnézet | Existing Dependency (PySide6 QtPdf) |
| Lejárati figyelmeztetés | 12. lépcső |

## 8. G1-eredmény

**Feltételes PASS** a #47 döntéséig. A megvalósítás a File Services FS-1 fázisára vár.
