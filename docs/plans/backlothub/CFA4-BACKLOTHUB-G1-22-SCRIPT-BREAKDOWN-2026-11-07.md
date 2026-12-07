# BacklotHub 22. lépcső – Script Breakdown: G1 forrásvizsgálat

**Dátum:** 2026-11-07 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.15 · **Előfeltétel:** 3., 19., 20. lépcső ·
**Állapot:** G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.15)

- forgatókönyv-elemek feldolgozása;
- jelenetek;
- szereplők;
- helyszínek;
- kellékek;
- jelmezek;
- speciális igények;
- produkciós kapcsolatok;
- kézi ellenőrzés és korrekció.

A breakdown a forgatókönyvből jeleneteket és jelenetenkénti elemlistát készít. Ez a Shooting Schedule (23.)
és a Budget (24.) bemenete.

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| Forgatókönyv-feldolgozási terv vagy kód (Fountain, Final Draft) | **Nincs** |
| Structure G1 | A jelenet és a forgatókönyvi helyszín (`set`) `ProductionEntity`; az elemek `EntityLink`-kel kötődnek a jelenethez |
| Cast G1 (karakter, cast ID), Location G1 (forgatókönyvi helyszín) | A breakdown ezeket hozza létre vagy köti össze |
| Document G1 | A forgatókönyv-változatok dokumentumként, verziózva; a breakdown konkrét változatból készül |
| `cfa4-ai-registry` (CFA4 Kdenlive-terv D2: a CFA3 Model Router utódja, a CFA4-AI_modules ADR 0006 része) | Gépi elemjavaslat forrása lehetne. **Nem ennek a projektnek a része**, és a BacklotHub nem építhet rá, amíg nincs kész. Ezért az M1-ben nincs gépi javaslat (lásd 5. pont) |

## 3. CFA3/FA3

Forgatókönyv-feldolgozási terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`. Az FA3 `CreativeProjectGraph`
(történet → snitt kapcsolat) szemlélete a Structure G1-ben már szerepel.

## 4. Külső donorok és formátumok

| Forrás | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **Fountain** | fountain.io, nyílt szövegformátum-specifikáció | nyílt | Jelenetfejléc (`INT.` / `EXT.`, napszak), szereplő, párbeszéd, akció | **Elsődleges bemeneti formátum** |
| **Screenplain** | `vilcans/screenplain` @ `abf0d080` | MIT | Python Fountain-feldolgozó; FDX- és HTML-kimenet | **Adaptálható** a Fountain-olvasóhoz (attribúcióval) |
| **Better Fountain** | `piersdeseilligny/betterfountain` @ `4f109ec1` | MIT | Fountain-feldolgozó (TypeScript), statisztikák jelenetenként és szereplőnként | Referencia |
| **Story Architect** (a KIT Scenarist utódja) | `story-apps/starc` @ `574c0160`, `src/core/management_layer/plugins/screenplay_breakdown*` | GPL-3.0 | Qt/C++ forgatókönyvíró, breakdown-bővítménnyel | **Funkcionális és UX-referencia** (Qt-alapú, közel a CFA4 felületéhez). A GPL-3.0 kompatibilis a CFA4 GPL-3.0-or-later licencével, de C++-kód, a BacklotHub üzleti logikája Python |
| **Final Draft (`.fdx`)** | XML-formátum, nyilvános minták (pl. a Screenplain `examples/*.fdx`) | – | A legelterjedtebb ipari formátum | **Második bemeneti formátum**: XML-olvasó saját kóddal |
| StudioBinder, Celtx, Movie Magic Scheduling | Nyilvános dokumentáció | – | Elemkategóriák színkóddal, jelenetlap (breakdown sheet), oldalnyolcadok | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **Import** egy konkrét forgatókönyv-változatból (Fountain vagy FDX):
  - jelenetek a fejlécből: sorszám, belső vagy külső, forgatókönyvi helyszín, napszak;
  - oldalhossz nyolcadokban (az iparági mértékegység);
  - szereplők a párbeszédből (karakterjelölt).
  Szabályalapú, determinisztikus feldolgozás. Hibás vagy szokatlan szövegnél figyelmeztetés, nem összeomlás.
- **Kézi ellenőrzés és korrekció:** minden importált elem **javaslat**, amíg a felhasználó el nem fogadja.
  Elfogadáskor jön létre a jelenet, a karakter és a forgatókönyvi helyszín (vagy kötődik egy meglévőhöz).
- **`BreakdownElement`**: jelenet + kategória + név + mennyiség + megjegyzés. Kategóriák (konfigurálható):
  szereplő, statiszta, kaszkadőr, kellék, jelmez, smink, díszlet, jármű, állat, speciális effekt, VFX, zene,
  hang, speciális felszerelés, biztonsági igény.
- **Jelölés a szövegben:** a felhasználó a forgatókönyv szövegében jelöl ki szót vagy kifejezést, és kategóriát
  ad neki (a megszokott „színes kiemelés”).
- **Új forgatókönyv-változat:** az import összeveti az előzővel: új, törölt, módosult jelenetek. A meglévő
  breakdown nem vész el; az eltérések listáját a felhasználó egyenként fogadja el.
- **Jelenetlap (breakdown sheet):** PDF és CSV export.
- **Gépi elemjavaslat:** az M1-ben nincs. Akkor kapcsolható be, ha a CFA4 AI-szolgáltatás (`cfa4-ai-registry`)
  elkészül, csak helyi modellel (SEC-02), és mindig javaslatként.
- **Parancsok:** `script.import`, `breakdown.element.*`, `breakdown.diff`, `breakdown.export`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Fountain-olvasó | Donor Candidate (Screenplain, MIT, adaptálható) |
| FDX-olvasó | Own Implementation Required |
| Elemek, kategóriák, jelenetlap, változat-összevetés | Own Implementation Required |
| Jelenet, karakter, helyszín létrehozása | Existing Plan (3., 19., 20. lépcső) |
| Gépi elemjavaslat | csak a CFA4 AI-szolgáltatás elkészülte után (nem ennek a projektnek a része) |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs.
