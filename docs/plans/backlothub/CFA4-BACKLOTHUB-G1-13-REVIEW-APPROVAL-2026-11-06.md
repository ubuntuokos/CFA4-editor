# BacklotHub 13. lépcső – Review és Approval: G1 forrásvizsgálat

**Dátum:** 2026-11-06 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.8 · **NFR:** REV-01…08 · **Előfeltétel:**
Media Services megvalósítva (ADR 0007 MS-2, a G5-höz MS-3); 4. és 10. lépcső; V2 a G5-ön · **Állapot:**
G1-jelentés · implementáció nincs

## 1. Mit kell tudnia (4.8)

- verziók áttekintése;
- képkocka- és időalapú megjegyzések;
- annotációk;
- rajzolási és jelölési lehetőségek;
- jóváhagyás, elutasítás, módosítás kérése;
- többkörös review;
- döntési előzmények;
- jóváhagyási jogosultságok.

„A jóváhagyás mindig konkrét verzióhoz kötődjön.”

## 2. CFA4

Commit: `cinemafundarchitecture4` `7e7b31c9`.

| Forrás | Eredmény |
|---|---|
| ADR 0007 (Media Services) | **MS-2:** képkocka-kiszolgálás verziókhoz, két verzió szinkron léptetése (REV-07), `Tick` ↔ képkocka ↔ időkód property-tesztek (REV-03). **MS-3:** lejátszás a Review felületén, A/V-szinkron mérés (REV-05) |
| Rust-motor dekóderei, `cfa4_time::Tick` | A képkockapontos idő alapja. A megjegyzés `Tick`-ben és képkocka-sorszámban tárolódik |
| `crates/scopes` | Később: waveform és vektorszkóp a review-ban (színellenőrzés) |
| `crates/interchange` (OTIO, EDL, …) | A review-megjegyzések exportja markerként a CFA4 szerkesztőbe vagy más vágóprogramba |
| `python/cfa4_qt` | A Review felület Qt6/PySide6-ban (CFA4 Blue), a meglévő panel- és parancskeretben |
| Workflow Engine G1 (4. lépcső) | A verzió-jóváhagyás alapfolyamat: `Jóváhagyva`, `Módosítás kérve`, `Elutasítva`; őrfeltétel a szerepre |
| Review-terv vagy -kód a BacklotHubhoz | **Nincs** |

## 3. CFA3/FA3

Review-terv nincs: CFA3 `a021ef36`, FA3 `a9c724da`. A Kitsu-minta („megjegyzés + státuszváltás egy
lépésben”) a G1-05-ben már szerepel.

## 4. Külső donorok

| Donor | Pontos forrás | Licenc | Mit ad | Értékelés |
|---|---|---|---|---|
| **OpenRV** (ASWF) | `AcademySoftwareFoundation/OpenRV` @ `2fd50d8f` | Apache-2.0 | Iparági review-lejátszó: összehasonlítás (wipe, egymás mellett), annotáció, színkezelés | **Funkcionális és UX-referencia.** Beágyazni nem javaslom: saját C++/Qt-alkalmazás, és a CFA4 saját Rust-dekódereit megkerülné |
| **xSTUDIO** (ASWF) | `AcademySoftwareFoundation/xstudio` @ `bb05faa3` | Apache-2.0 | Playlist, review-munkamenet, annotációk, jegyzetek exportja | **Funkcionális referencia**, főleg a playlist és a jegyzet-export modelljéhez |
| **Kitsu / Zou** | `cgwire/zou` @ `6204a805`: `models/playlist.py`, `preview_file.py` (`annotations`), `comment.py` | AGPL-3.0 | Playlist, annotáció a preview-fájlon képkockánként, megjegyzés státuszváltással | Csak referencia |
| ShotGrid Create/RV, ftrack Review, Frame.io | Nyilvános dokumentáció | – | Többkörös review, ügyféllátható jóváhagyás | Funkcionális referencia |

## 5. Javasolt modell (G2-re előkészítve)

- **`ReviewSession`** (playlist): UUIDv7, produkció, név, kör (1., 2., …), résztvevők, állapot. Elemei
  konkrét **verziók**, nem assetek.
- **`ReviewNote`**: verzió + képkocka-tartomány (kezdő és záró kocka, `Tick`) + szöveg + szerző + opcionális
  státuszváltás. A státuszváltás a Workflow Engine átmenete, egy tranzakcióban a megjegyzéssel.
- **`Annotation`**: a megjegyzéshez kötött vektoros rajz (vonal, nyíl, téglalap, ellipszis, szöveg),
  normalizált (0–1) koordinátákban, így a proxy és az eredeti felbontásán is ugyanott jelenik meg. A
  rendereléshez Qt `QPainterPath`; az exporthoz PNG-réteg vagy SVG.
- **Döntés:** a verzió-jóváhagyási folyamat átmenete (jóváhagyás, elutasítás, módosítás kérése). Mindig
  verzióhoz kötött. Ha egy újabb verzió érkezik, a korábbi döntés a régi verzión marad.
- **Többkörös review:** új kör = új `ReviewSession`, amely az előző kör „módosítás kérve” verzióinak
  utódverzióit tartalmazza. Az előző kör megjegyzései a felületen összehasonlíthatók.
- **Döntési előzmények:** az auditnapló objektumszűrt nézete (`version.approved`, `version.rejected`,
  `version.changes_requested`).
- **Jogosultság:** a jóváhagyási átmenet őrfeltétele a szerep (`approver`). M1-ben a helyi felhasználó
  minden szereppel bír (#42); M2-ben az Identity adja.
- **Lejátszás:** a Media Services képkocka-kiszolgálása és lejátszása (MS-2, MS-3), proxyval (V1 formátum).
  Ha a proxy hiányzik vagy hibás, kezelhető hiba és felajánlott proxykészítés (REV-08).
- **Export:** jegyzetek PDF-be és CSV-be; markerként OTIO-ba a `crates/interchange`-en keresztül.
- **Parancsok:** `review.session.*`, `review.note.add`, `review.decide`, `review.export`.

## 6. Hiánylista (15.4)

| Képesség | Állapot |
|---|---|
| Lejátszás, képkocka-kiszolgálás, összehasonlítás | Existing CFA4 Plan (ADR 0007 MS-2, MS-3) |
| Képkockapontos idő | Existing CFA4 Implementation (`Tick`) |
| Megjegyzés, annotáció, playlist, körök | Own Implementation Required (OpenRV, xSTUDIO, Kitsu mint referencia) |
| Jóváhagyási folyamat és jogosultság | Existing Plan (4. lépcső, #42) |
| Jegyzet-export markerként | Existing CFA4 Implementation (`crates/interchange`) |
| V2 elfogadási teszt | a G5 kapun |

## 7. G1-eredmény

**PASS.** Új döntési kérdés nincs. A megvalósítás a Media Services MS-2 fázisára vár (a G5-höz MS-3 és V2).
