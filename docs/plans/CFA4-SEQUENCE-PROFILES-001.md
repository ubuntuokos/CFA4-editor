# CFA4-SEQUENCE-PROFILES-001 — Projektprofil-szerkesztő (OSA-PROFILES)

Állapot: **JÓVÁHAGYVA (István, 2026-12-07)**. A §6 nyitott kérdésekre a javasolt válaszok érvényesek: P3 profil-import/-export igen; P5 (hangmintavétel, színtér) külön döntés; az export-beállítások a mentett előbeállításoktól külön maradnak.
Dátum: 2026-12-07 · Tulajdonos, jóváhagyó: ubuntuokos (István)
Helyettesíti a régi tárolóban elveszett OSA-PROFILES tervet (a régi #529/#886/#1585/#1586 számok az editorban nem léteznek).
Alap: `CFA4-editor` `main` (8aaf8bb8), `crates/engine/src/sequence_profiles.rs`, `python/cfa4_qt/panels/sequence_profiles.py`, `ELLENORZES-CFA4-EDITOR-2026-12-06.md`. A nyilvános hivatkozások: CFA4-QT6-UI-ELEMZES-001, SHOTCUT-ADAPTATION-001.

## 1. Összefoglaló

A „profil” elnevezett képformátum (méret, kép- és pixelarány, képsebesség, pásztázás, 360°), amelyre egy sorozat beállítható, és amelyet a felhasználó maga is szerkeszthet. A CFA4 saját megvalósítása: más projekt kódja vagy profilfájlja nem került be. A funkció kódja kész; ez a terv a leírást, az átvételi feltételeket és a hiányokat pótolja.

## 2. Ami kész (kódból és commitokból; tesztfutást nem végeztem)

| Elem | Tartalom | Bizonyíték |
|---|---|---|
| Motor | beépített profilok kódban (nem módosíthatók; mentés új néven felhasználói profilt ad), felhasználói profilok egy-egy JSON fájlban az `<adatkönyvtár>/sequence-profiles/` alatt (`format: cfa4.sequence-profile`, `version: 1`); a leírás egyedi (kis-nagybetű- és szóközfüggetlen); a megjelenítési és pixelarány egymásból számolódik, legkisebb tagokra egyszerűsítve; a mentés atomikus (az új fájl az előző törlése előtt íródik) | `crates/engine/src/sequence_profiles.rs`, `d7cbde8d` (2026-11-10) |
| Parancsok | `sequenceProfiles.list`, `.save`, `.duplicate`, `.delete`, `.apply` (visszavonható; a sorozat méretét, sebességét és pixelarányát állítja, `scaleMotion` opcióval) | ugyanott |
| Qt 6 felület | Sequence ▸ Sequence Profiles… párbeszéd és szerkesztő (`ProfileEditor`, `SequenceProfiles`); a megjelenítési arány és a pixelarány kétirányú szinkronja | `python/cfa4_qt/panels/sequence_profiles.py`, `python/tests/test_qt_sequence_profiles.py` |
| Export profilból | az exportméret, -sebesség és pixelarány kitöltése egy profilból | `849e7a2d` (2026-11-22) |
| i18n, típusok | 55 új Qt-szöveg minden katalógusban; mypy-barát típusok | `896b1ecb`, `4d4daddf` |
| Új sorozat profilból | a `claude/new-sequence-profile` ág beolvadt a g31 kötegbe (`01166aca`) | a tartalmát nem ellenőriztem |

## 3. Hiányok és ellenőrizendők

1. **Nincs profil-import/-export** (`.json` megosztása gépek között); a felhasználói profil csak az adatkönyvtárban él.
2. **Az „Új sorozat” párbeszéd és a profilok kapcsolata** nem igazolt (az ág beolvadt, de a működést nem vizsgáltam).
3. A profil csak képformátum: **nincs benne** hangmintavétel, színtér / HDR, mezősorrend (a `interlaced` jelző csak jelző: a CFA4 sorozatai progresszívek, alkalmazáskor a méret és a sebesség marad), kodek vagy exportelőbeállítás-hivatkozás. Hogy a sorozat modellje mely mezőket ismeri, nem ellenőriztem.
4. A beépített lista tartalma (közös szállítási formátumok) **nincs dokumentálva**; hiányzik a lista indoklása.
5. A felhasználói fájl betöltése sérült, óriás vagy ismeretlen verziójú fájlra: a tesztek meglétét külön kell igazolni (R2.4, R2.6).
6. Nincs felhasználói dokumentum (`docs/`) a funkcióról; a `docs/qt-parity.md` sorát nem ellenőriztem.

## 4. Lépések

| ID | Lépés | Átvételi feltétel |
|---|---|---|
| P1 | Ellenőrzés: sérült, csonka, óriás, ismeretlen verziójú, duplikált leírású fájlok betöltése; a hiányzó teszteket pótolni | Minden ellenséges eset a listán kihagyással jár, összeomlás nélkül; regressziós tesztek |
| P2 | Dokumentáció: a beépített profillista és a felhasználói fájlformátum leírása `docs/`-ban; a `qt-parity.md` sor ellenőrzése | Egy dokumentum, a formátum verzióival |
| P3 | Profil-import/-export (egy vagy több `.json`; ütköző leírásnál döntés: kihagy / átnevez) | A `format` és `version` ellenőrzése; az import sosem ír felül; Qt 6 gombok, i18n |
| P4 | Az „Új sorozat” párbeszéd ellenőrzése, szükség esetén kiegészítése profilválasztóval | A választott profil méret, sebesség, pixelarány szerint hozza létre a sorozatot; teszt |
| P5 | Profilmezők bővítése (hangmintavétel, színtér) **csak döntés után** | Új `version`, visszafelé kompatibilis olvasás; migrációs teszt |

Sorrend: P1 → P2 → P3 → P4; P5 döntés után.

## 5. Szabályok

- Az idő `cfa4_time::Tick`; a képsebesség tört (számláló : nevező), nem lebegőpontos (R5.10).
- Minden fordítás az `i18n/<nyelv>.tsv`-be, közös fájlokban csak a saját sorok (R5.8, R1.10).
- A Qt-felület PySide6 / Qt 6 Widgets, a modern API-val (`exec()`, `QScreen`), `.venv/bin/` Python, ruff + mypy + pytest (CLAUDE.md).
- Minden parancs azonosítóval, ellenséges paraméterekre tesztelve (R2.4); a mentés atomikus marad.
- Más projekt profilfájlját vagy kódját nem importáljuk (R3.2); a formátum a CFA4 sajátja.

## 6. Nyitott kérdések (a tulajdonosé)

1. Kell-e a profil-megosztás (P3), vagy a felhasználói profil maradjon helyi? Javaslat: igen, olcsó és hasznos.
2. Bővüljön-e a profil hangmintavétellel és színtérrel (P5)? Javaslat: külön döntés, mert verziót lép.
3. A profilokból készült exportbeállítások (`849e7a2d`) lépjenek-e a mentett export-előbeállítások mellé? Javaslat: nem, marad külön.

## 7. Változások

| Dátum | Változás |
|---|---|
| 2026-12-07 | Újraírva |
| 2026-12-07 | Jóváhagyva (István); a nyitott kérdésekre a javaslatok érvényesek |
