# CFA4-CONTROL-SURFACE-GESTURE-001 — MG11: az elhalasztott gesztuspontok (Text panel, alkalmazott effekt, területkijelölés a Project panelen) és a tovább halasztandók — tervezési dokumentum (F0, döntésekkel)

**Állapot: Jóváhagyva (István, 2026-12-10 20:46); fejlesztés folyamatban.** (Szó szerint: „a terv véglegesítése után a fejlesztés mehet”.) Az AGENTS.md R1.1 és R1.2a szerint a jóváhagyás előtt fejlesztés nem indulhatott; a tételek elfogadása nem a terv jóváhagyása (István, 2026-12-05: „a kettő nem ugyan az”). A 18 tétel a helyén **[DÖNTÉS n] (István, 2026-12-10)** döntéssé vált; a 6. döntés billentyűje `Alt+Shift+B` (István, 2026-12-11). Az R1.14a szerint a terv először csak Markdown-fájl, PR-ban nem szerepel; a jóváhagyás után kerül változatlan tartalommal a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md` helyre (F0).
**Alap (csak olvasva):** `origin/main` `a23856237a976e82ac5dace49897a6f5f6e55824` (2026-12-08 14:31:29 +01:00, Europe/Budapest, Merge pull request #436 `koteg/20261208-19`). Az MG7–MG10 a #403-as köteggel (`f80550dff1264be6ef76665c9a8aba039a107cb4`) a mainen van; az `f80550dff` őse az `a23856237`-nek (`git merge-base --is-ancestor`: igaz). A tervben érintett nyolc fájl (`gesture_ui.rs`, `gesture_runtime.rs`, `control_surfaces.rs`, `gesture_hud.py`, `project.py`, `effect_controls.py`, `text.py`, `effects.py`) az `f80550dff` és az `a23856237` között **nem változott** (`git diff --stat`: üres).
**Dátum:** 2026-12-10 (Europe/Budapest). **Kérés:** István, t173u (2026-12-10), szó szerint: „3.  4. 5. pontok mehetnek” — a 4. pont: a következő fázis terve, **csak terv, kód nincs**. A megvalósítás csak a terv kifejezett jóváhagyása után indulhat.
**Nyitott PR-ok:** 23 (`gh pr list -R ubuntuokos/CFA4-editor --state open --limit 500`, 2026-12-10 19:58, Europe/Budapest). Ez 30 alatt van, így az R1.11 számszerű feltétele teljesül; a terv jóváhagyása ettől függetlenül kell.
**Formai minta:** `MG10-TERV.md` és `MG9-TERV.md` (`/workspace/gesture-rebuild-bundles/`); a repóban `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`, `…-MG10-TERV.md`, `…-MG10-VALIDACIO.md`.

**Jelölések.** **[FORRÁS]** = repófájl, fájl- és sorszámmal, az `a23856237` olvasó kivonatából (`/workspace/mg11-src`, `git archive origin/main`). **[DÖNTÉS n] (István, 2026-12-10)** = István 2026-12-10 20:25-én (Europe/Budapest) szó szerint: „jóváhyagyom véglegesítsd”; ezt úgy értelmeztük, hogy az MG11-TERV.md mind a 18 korábbi tételét elfogadta a bennük leírt változattal. A tételek a helyükön döntéssé cserélődtek (nem a dokumentum végére került döntésjegyzék). **A tervet István 2026-12-10 20:46-kor jóváhagyta.** **[ELLENŐRIZETLEN]** = a dobozon nem igazolható állítás. Mérést ez a dokumentum nem tartalmaz; a „Mért” értékek István gépén töltendők ki.

**Változásnapló.**
- 2026-12-10 — első változat (tervezet). Előző változat nem volt.
- 2026-12-10 20:25 — István, szó szerint: „jóváhyagyom véglegesítsd”. Értelmezés: a 18 korábbi tétel elfogadva a bennük leírt változattal; a tételek a helyükön **[DÖNTÉS n] (István, 2026-12-10)** döntéssé cserélve (mentve előtte: `MG11-TERV.pre-dontes.md`). A 6. döntés billentyűje nem volt megnevezve, ezért nyitott maradt. A terv maga nincs jóváhagyva; a push, a PR-nyitás és a saját beolvasztás külön engedély.
- 2026-12-10 20:46 — István jóváhagyta a tervet (szó szerint: „a terv véglegesítése után a fejlesztés mehet”), és megadta a push és a PR-nyitás engedélyét („a push és PR nyitás engedélyt megadom”). Beolvasztás továbbra sem engedélyezett. A 6. döntés billentyűje akkor még nyitott volt.
- 2026-12-11 04:37 — István döntése a 6. döntés billentyűjéről: `Alt+Shift+B` (szó szerint: „Az Alt+Shift+B legyen”). A [DÖNTÉS 6] a helyén átírva (mentve előtte: `MG11-TERV.v3-billentyu-elott.md`).
- 2026-12-13 — F5 (István: „MG11 F5  indítsd el”, 2026-12-13 19:52): a validáció (új 14. fejezet ebben a fájlban, R1.14b), a P-MG11-1…9 sorok a `deferred-physical-tests.md`-ben, a `qt-parity.md` 6.22 / 6.23 / 6.34, a `control-protocol.md` és a `hardware-parity.md`. A repóbeli példány az F0 óta nem tartalmazta a 6. döntés billentyűjét (`Alt+Shift+B`, 2026-12-11), ezért ebben a PR-ban a jóváhagyott példánnyal bájtra azonosra szinkronizálva; a naplósoron kívül más tartalmi változás nincs.
- 2026-12-13 20:48 — István, A opció: a validáció a `…-MG11-TERV.md` 14. fejezete legyen (az R1.14b szerint; a `cfa4-plan-index` a külön `…-MG11-VALIDACIO.md` fájlt nem engedi). Az 5.3 és a 6. fejezet F5 sora helyben átírva; a „mehet a push, a Ready for review és a Gazda issue” engedély. Beolvasztás továbbra sem.

## 1. Cél, és miért ez a következő lépés

Az MG7–MG10 a mainen van: evdev-út, kulcskocka (MG8), átmenet / felirat / katalógus-effekt / cím / hangklip (MG9), Project panel tétele (MG10). A szülőterv 12. és 13. fejezetéből, valamint a 9., 25., 27. és 29. fejezetéből néhány pont szándékosan **elhalasztva** maradt (VFX Object, az Effect Controls fejlécén alkalmazott effekt, területkijelölés a további felületeken, HID++, GDR-06, GDR-08, Text panel, Details műveletek).

Az MG11 célja: ezeket a pontokat egyenként a szülőterv és a kód alapján megvizsgálni, és megmondani, melyik építhető **most** (hatókör), melyik **túl nagy egy fázisra** (bontás), melyik **blokkolt vagy a szülőterv szerint kizárt** (nem indul). Döntés ([DÖNTÉS 1] (István, 2026-12-10)): az MG11 három építhető témát valósít meg (területkijelölés a Project panelen, Text panel mint felületi célpont, alkalmazott effekt mint célpont), a többi öt pont marad halasztva, indoklással.

A gesztus soha nem az egyetlen út egy parancshoz (GDR-25), és minden új felület csak Qt6 (R5.7); az egui nem alap és nem összehasonlítás (István, 2026-12-05).

## 2. Hatókör

### 2.1 Benne van ([DÖNTÉS 1, 2] (István, 2026-12-10))

**[DÖNTÉS 1] (István, 2026-12-10) Az MG11 hatóköre három téma:** (a) területkijelölés a Project panelen (List, Icon, Freeform; a szülőterv 13. fejezetének „Project object list” célterülete), (b) a Text panel Captions és Graphics listája gesztuscélpontként, új `Text` kontextussal, (c) a klipen alkalmazott effekt (Effect Controls fejléc) mint új célpontfajta és egyetlen új V-19 parancs. *Elvetett alternatíva:* csak (a) — gyorsabb és kisebb, de a (b) és (c) kicsi, jól körülhatárolt, és az MG9 óta kéri a terv (MG9 [DÖNTÉS 8, 12, t159u] külön döntést ígért).

**[DÖNTÉS 2] (István, 2026-12-10) Fázissorrend és bontás: F0 terv, F1 területkijelölés List és Icon, F2 területkijelölés Freeform, F3 Text panel, F4 alkalmazott effekt, F5 validáció és Gazda-issue.** A területkijelölést két fázisra bontom, mert a Freeform nézet nem ugyanazt a Qt-modellt használja (saját `selected` halmaz, kártyák), mint a List és az Icon (`QAbstractItemView`). Az F1 (Qt-only) a legkisebb kockázatú, ezért az első. *Elvetett alternatíva:* egy PR a teljes területkijelölésre (nagyobb diff, nehezebb átnézni); vagy az alkalmazott effekt elöl (V-19 és AC-17 módosítás, nagyobb kockázat).

### 2.2 Nincs benne

- **VFX Object** — blokkolt, lásd 3.2 és **[DÖNTÉS 3] (István, 2026-12-10)**.
- **HID++ / libratbag** — a szülőterv szerint az első kiadásból kizárt, lásd 3.7 és **[DÖNTÉS 14] (István, 2026-12-10)**.
- **GDR-06** (globális asztali gesztus) — ellentmond az AC-16-nak, lásd 3.7 és **[DÖNTÉS 15] (István, 2026-12-10)**.
- **GDR-08** (parancslánc) — blokkolt a közös makró-/láncmodell hiánya miatt, lásd 3.7 és **[DÖNTÉS 16] (István, 2026-12-10)**.
- **Details műveletek** — nincs köthető, célpontot fogadó „Details” parancs, lásd 3.6 és **[DÖNTÉS 13] (István, 2026-12-10)**.
- Területkijelölés az Effects fán / a „VFX-katalógusban” / az „Effect library”-ben és az idővonalon, lásd **[DÖNTÉS 9] (István, 2026-12-10)**.
- Projektet módosító parancs gesztuskötése (törlés, áthelyezés, átnevezés, matte-szín, Freeform-mozgatás, …): az MG8 [DÖNTÉS 8] / MG9 [DÖNTÉS 9] / MG10 [DÖNTÉS 6] marad. Kivétel csak a **[DÖNTÉS 5] (István, 2026-12-10)** egyetlen, visszavonható, nem romboló parancsa.
- Új billentyű-kiosztás elfogadása István nélkül, új függőség, új crate, profilséma-változás, egui-változtatás, a Properties panel mint célpont.
- CFA4-VIDEO-EXTERNAL-SOURCES-001 (#2088 / #2089) — tilos. PG, MIDI-control-surface-v4 és más munkafolyamat — R1.3, nem érintem.

## 3. Audit — a szülőterv követelménye és a kód állapota (kód olvasása, futtatás nélkül)

Kivonat: `/workspace/mg11-src` ← `git archive origin/main` (`a23856237`). A klón (`/workspace/cfa4-editor-gesture`) nem változott (a `git fetch` kivételével, ami csak a távoli ágakat frissítette), a push URL `DISABLED-no-push`.

### 3.1 Összefoglaló: pont, követelmény, állapot

| Pont | Követelmény (szülőterv, `CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`) | Állapot a mainen | MG11 |
|---|---|---|---|
| VFX Object | 12. fejezet, 474. sor: „későbbi fázis (MG8 [DÖNTÉS 2, t155u]: a CFA4-VFX-001 VFX-2 után; addig a VFX-effektek az »Effect« objektumhoz tartoznak)” | **blokkolt:** a `VfxGraph` szerkesztési modell nincs a kódban (3.2) | nem |
| Alkalmazott effekt (Effect Controls fejléc) | 12. fejezet „Effect” (467. sor), MG9 [DÖNTÉS 8, t159u]: nem célpont az MG9-ben, „későbbi, külön döntéssel jöhet” | a fejléc, az `effects.*` parancsok és az index megvan; célpontfajta és köthető parancs nincs (3.3) | igen (F4) |
| Területkijelölés | 13. fejezet, 489–512. sor: elsődleges célterületek: Media Browser, VFX catalog, Effect library, Project object list; műveletek: Select, Deselect, Multi-select, Preview, Import, Bulk action, Context action; „A meglévő modulok kijelölési logikáját kell használni.” | Media Browser kész (MG5); a Project lista nincs (3.4) | Project: igen (F1, F2); a többi nem |
| Text panel | a 12. fejezet nem nevezi célfelületnek; az objektumok (Title, Subtitle) az MG9-ben az idővonalon kész; MG9 [DÖNTÉS 12, t159u] a Text panel listáit és az új `Text` kontextust kihagyta | két lista megvan, id-t hordoz; kontextus nincs (3.5) | igen (F3) |
| Details | 12. fejezet, 482. sor: lehetséges művelet; 18. fejezet (Media Browser profil, 641. sor): „Details” | nincs célpontot fogadó Details-parancs (3.6) | nem |
| HID++ | 5.1 tábla D út (169. sor): „nem része az első kiadásnak”; 25. fejezet 933. sor és 27. fejezet 983. sor: kizárt (V-08) | semmi nincs a kódban (3.7) | nem |
| GDR-06 | 29. fejezet 1010. sor: „Global desktop gesture nem része az első kiadásnak”; 27. fejezet 968. sor; AC-16 (825. sor) | nincs (3.7) | nem |
| GDR-08 | 9. fejezet 413–420. sor és 29. fejezet 1012. sor: csak a közös makró-/láncmodellen, amelyről a tulajdonos dönt; a gesztusprojekt nem hozhatja létre | a közös modell nincs (3.7) | nem |

### 3.2 VFX Object — blokkolt

- A `VfxGraph` szó a mainen **csak dokumentumokban és egy README-ben** fordul elő; `.rs` és `.py` találat nincs (`grep -rn VfxGraph` a kivonaton). **[FORRÁS]** `crates/expr/README.md` 19. sor: „those need the `VfxGraph` edit model, which does not exist yet”.
- A VFX-2 (`VfxGraph` L1-adatmodell + parancsok) a `docs/plans/CFA4-VFX-001.md` munkacsomag-táblájában szerepel, függősége a render C0 és F3; a VFX-3 (Qt csomópont-szerkesztő) a VFX-2-re épül. **[FORRÁS]** Hogy a render C0 / F3 elkészült-e, a dobozon nem vizsgáltam [ELLENŐRIZETLEN].
- A gesztusmotor maga rögzíti: „The Qt GUI has no separate VFX panel, so `VFX` is a context the user names; no widget resolves to it.” **[FORRÁS]** `crates/engine/src/gesture_ui.rs` 2439–2440. sor; a VFX-kontextus profilsora `"panel": ""`.
- Következmény: VFX-célpont definiálása vagy a meglévő „Effect” átnevezése volna, vagy egy másik projekt adatmodelljébe nyúlna (R1.3, coordination §2.8 — az MG8 terv 2.4 szerint). Nincs mit megépíteni.

**[DÖNTÉS 3] (István, 2026-12-10) A VFX Object marad halasztva; az MG11-ben nincs fázis hozzá.** Újrafelvétel feltétele: a CFA4-VFX-001 VFX-2 (`VfxGraph`) a mainen van, és a projekt meghatározza a csomópont-azonosítót. A következő terv elején ezt újra ellenőrzöm.

### 3.3 Az alkalmazott effekt (Effect Controls fejléc)

| Tétel | Állapot | Forrás |
|---|---|---|
| Fejlécsor | `EffectHeader(LinedRow)`: csavarás, „fx” kapcsoló, név, „↺” visszaállítás; a sor neve `effectControls.<index>` (a hangklipé `effectControls.audio.<index>`) | `python/cfa4_qt/panels/effect_controls.py` 225–265., 2087., 2109. sor |
| Mit hordoz | `self.clip` (klip-azonosító), `self.index` (az effekt sorszáma a klipen), `self.effect_id`, `self.intrinsic` | uo. 225–240. sor |
| Bal kattintás | a fejléc kijelöli az effektet: `effects.select {clip, effect: index}` | uo. 289–292. sor |
| Jobb gombos menü | „Save Preset…”, és ha nem beépített (`intrinsic`): „Clear” = `effects.remove {clip, index}` | uo. 294–305. sor |
| „fx” gomb | `effects.toggleEnabled {clip, index}` | uo. 257. sor |
| Az effektpéldány azonosítása | az `EffectInstance` (`effect: String, enabled, params, masks, …`) **nem hordoz stabil azonosítót**; a klipen a **sorszám** azonosítja | `crates/project/src/effect.rs` 105–119. sor |
| `effects.remove` | V-19 **szabad** lista tagja; paraméter: `{clip, index}` | `crates/engine/src/commands.rs` 3531–3533. sor; `control_surfaces.rs` 263–264. sor |
| `effects.toggleEnabled` | **nincs** a V-19 listán; egy undo-lépés (a kód megjegyzése: „one undo step”); paraméter `clip` + `index` vagy `indices`, vagy `effect` (azonosító) | uo. 3706–3745. sor |
| `effects.select` | nincs a V-19 listán; `journal: false` (munkamenet-állapot, nem undo) | uo. 3556–3566. sor |
| A Qt `target_at` ma | az `effectControls.lane` (kulcssáv) → `keyframe`; a fejléc **nem** célpont | `python/cfa4_qt/gesture_hud.py` 324–366. sor |
| Kontextus | `effectControls.*` és `panel.EffectControls` már az `Effects` kontextus | `gesture_ui.rs` 2441–2443. sor |
| AC-17 minta új V-19 parancsra | `effects.applySelected` / `effects.removeSelected` Qt-futtatott forma, Clip menü, billentyű (`removeSelected`: `Cmd+Alt+Shift+E`) | `python/cfa4_qt/main_window.py` 133–146. sor; `crates/engine/src/shortcut_presets.rs` 29. sor |
| `effects.toggleEnabled` menü / billentyű | a `shortcut_presets.rs`-ben a `grep` nem találja; az Effect Controls `fx` gombján kívül más Qt-út nincs (`effect_controls.py` 257., 1881. sor) | grep |

Következtetés: az alkalmazott effekt célpontja **építhető**, de két ponton nem triviális: (1) az effekt azonosítása sorszámmal történik, amely a vonás és a végrehajtás között elmozdulhat (egy másik effekt törlése eltolja); (2) minden új V-19 parancshoz AC-17 menü **és** billentyű kell (MG10 3.4; `python/tests/test_qt_gesture_ac17.py` 43–58. sor V-19 lista, 60–62. sor kivételek).

**[DÖNTÉS 4] (István, 2026-12-10) Új célpontfajta: `appliedEffect` `{kind, clip, index, effect}`** (klip-azonosító, az effekt sorszáma a klipen, és az effekt azonosítója őrként). A Qt a teljes fejlécsort (a gombjait is) célpontnak veszi: gesztust oldalgomb indít, a bal gombos „fx” / csavarás / visszaállítás kattintás nem ütközik vele. A motor a végrehajtáskor ellenőrzi, hogy a klip létezik, a sorszámú effekt létezik, **és az azonosítója egyezik**; különben nincs parancs, a HUD hibát jelez (új szöveg: „No applied effect under the pointer”, 34 katalógus). A hangklip fejléce (`effectControls.audio.<index>`) a kapcsolt hangklip azonosítójával ugyanígy célpont. `PROTOCOL = 1`, additív. *Elvetett alternatíva:* csak `{clip, index}` (egy közbeeső törlés után rossz effektre fut a parancs).

**[DÖNTÉS 5] (István, 2026-12-10) Egyetlen új V-19 parancs: `effects.toggleEnabled` (a `GESTURE_TARGETED_COMMANDS` 9-ről 10-re nő).** Ok: visszavonható (egy undo-lépés), nem romboló, és az Effect Controls „fx” kapcsolójának pontos megfelelője (GDR-25: a gomb marad az elsődleges út). A `target_params` az `appliedEffect` célpontból kitölti a `clip` és `index` mezőt, **csak ehhez a parancshoz**. `effects.remove` (romboló, szabad listán) **nem** kapja meg az `appliedEffect` indexét: a véletlen törlés nem lesz könnyebb (MG9 [DÖNTÉS 8] szelleme, GDR-13). `effects.select` és `effects.reset` nem kerül a listára. A beépített (`intrinsic`) effektek kapcsolhatóságát a motor oldalán nem ellenőriztem [ELLENŐRIZETLEN]; az F4 elején kódolvasással és teszttel el kell dönteni, és ha a motor elutasítja, az `intrinsic` fejléc nem célpont. *Elvetett alternatíva:* nincs új V-19 parancs, az `appliedEffect` csak `effects.remove`-hoz adna indexet — ez épp a romboló utat könnyítené.

**[DÖNTÉS 6] (István, 2026-12-10) AC-17 útvonal a `effects.toggleEnabled`-hez** az `effects.applySelected` / `removeSelected` mintájára: Qt-futtatott `effects.toggleSelected` (a döntött azonosító) forma a Clip menüben („Toggle Effect” — a felirat az F4-ben a meglévő katalógusokhoz igazítva), és billentyű. **A billentyű: `Alt+Shift+B`, Linux; az ütközésvizsgálat szerint mind a 4 beépített presetben szabad (István döntése, 2026-12-11 04:37, Europe/Budapest).** Az ütközésvizsgálat forrása: a motor `builtin_for` kötései, a `CFA4_PANEL` tábla és a Qt-literálok (`MG11-F4-BILLENTYU.md`); a `CFA4_PANEL` sora: `("effects.toggleSelected", "Alt+Shift+B", "")`, alkalmazásszintű. A `test_qt_gesture_ac17.py` V-19 listája és kivételei bővülnek. *Elvetett alternatíva:* az AC-17 kivételek közé tenni (az AC-17 lényegét — minden gesztusparancs menüből és billentyűvel is elérhető — gyengítené, és István 2026-12-05-i döntésével ellenkezne).

### 3.4 Területkijelölés

**A szülőterv követelménye (13. fejezet, 489–512. sor):** natív CFA4-objektumokra; elsődleges célterületek: Media Browser grid/list, VFX catalog, Effect library, Project object list; Timeline csak külön konfliktusvizsgálat után; „A meglévő modulok kijelölési logikáját kell használni.”

**Mi van meg (MG5):**

| Tétel | Állapot | Forrás |
|---|---|---|
| A gesztus-trigger | `Trigger::Area` és `AreaOp {Select, Add, Deselect}`; az area-kötés 1–8 szerepet vár, parancsot nem futtat, a panel saját kijelölésére hat | `gesture_ui.rs` 93., 106., 2158., 2189–2203., 2393–2406. sor |
| A vonás vége | `finish_stroke`: az area az első; `{"area": {"op", "context", "from", "to"}}` megy vissza a Qt-nak | uo. 2769–2800. sor; teszt: `an_area_drag_is_handed_to_the_panel_and_runs_no_command`, 4221–4245. sor |
| Melyik nézeten él | `_AREA_VIEWS = ("mediaBrowser.list", "mediaBrowser.thumbnails")`; a komment: „The VFX catalog, the Effect library and the Project list come later.” | `gesture_hud.py` 65–67. sor |
| Lenyomás / elengedés | a lenyomáskor `self._area = (view, global_pos)`; a `_sampled` az `area` választ kapva hívja az `apply_area`-t | uo. 575–577., 682–684., 765–779. sor |
| Alkalmazás | `apply_area(view, start, end, op)`: a nézet **saját** kijelölési modelljén át (`QItemSelectionModel`), a téglalapot a viewportra képezve | uo. 369–390. sor |
| Beállító felület | a kombináció-szerkesztő „Area selection” triggerrel és `select / add / deselect` választóval | `python/cfa4_qt/panels/gesture_settings.py` 294–334., 808–809. sor |
| Védett vezérlők | `_conflicts`: dupla kattintás, jobb / középső gomb, modális / felugró ablak, `QScrollBar`, `QSplitterHandle`, `QLineEdit`, `QTextEdit`, … | uo. 178–192. sor |
| Qt-teszt az `apply_area`-ra | a `python/tests/test_qt_gesture*.py` fájlokban az `apply_area`-ra **nincs** teszt (`grep`: csak a kombináció-szerkesztő tesztje, `test_qt_gesture_mg5.py` 98–132. sor); a Rust-oldali teszt van | grep |

**A Project panel kijelölési logikája (amelyet használni kell):**

| Nézet | Kijelölés | Forrás |
|---|---|---|
| List | `ProjectTree(QTreeWidget)`, `ExtendedSelection`; a **bin-ek beágyazott fa-elemek** (`addTopLevelItem` / `parent.addChild`), a tételsor `ITEM_ROLE`, a bin-sor `BIN_ROLE` | `project.py` 1141–1145., 1486–1500., 1534–1536. sor |
| Icon | `IconList(QListWidget)`, `ExtendedSelection` | uo. 1172–1181. sor |
| Kijelölés-változás | `itemSelectionChanged → _selection_changed` → `project.select {items}` (a bin-választás külön: `selected_bin`) | uo. 1199–1200., 1569–1579. sor |
| Freeform | `FreeformCanvas`: **saját** `selected: set[int]`, saját gumiszalag (`_marquee`), a `mouseReleaseEvent` a kártyák `card_rect`-jével metszi, és a `_select` `project.select {items}`-t küld | uo. 704–735., 915–927., 983–985. sor |

**Két ellenőrzött korlát, amely miatt az MG5 `apply_area`-ja a Project listára nem használható változtatás nélkül:**
1. Az `apply_area` a modell `rowCount()`-ját és `index(row, 0)`-t járja, azaz csak a **legfelső szint** sorait éri el (`gesture_hud.py` 369–390. sor); a Project lista bin-jei alatti tételek beágyazottak, így kimaradnának. **[FORRÁS]**
2. A Freeform nézet nem `QAbstractItemView`: `_area_view` `isinstance(widget, QAbstractItemView)` szűrője (uo. 204–209. sor) nem találja meg; a kijelölést a vászon `selected` halmaza és a `project.select` viszi.

**Más célterületek:** az Effects fa `QTreeWidget`, a `setSelectionMode` nincs beállítva (`effects.py` 189–215. sor); a Qt alapértelmezés szerint egyes kijelölés, ezt a dobozon nem futtattam [ELLENŐRIZETLEN]. Az effektkönyvtár `PresetGrid` `SingleSelection` (uo. 157. sor). Önálló VFX-katalógus panel nincs (3.2). Ezeken a felületeken a „Multi-select / Bulk action” fogalma nem értelmezhető a mai UI-val.

**[DÖNTÉS 7] (István, 2026-12-10) Területkijelölés a Project panel List és Icon nézetén (F1).** Az `_AREA_VIEWS` név-listája helyett (a bin-füleknek `projectBin.N.list` / `projectBin.N.icons` neve van) a `_PROJECT_VIEW` reguláris kifejezés (79. sor) szerint azonosítom a nézeteket. Az `apply_area` a List nézeten **fa-bejárással** (`QTreeWidgetItemIterator` vagy ekvivalens, látható / kibontott sorok) keresi a téglalapba eső sorokat. **Csak tétel kerül a kijelölésbe, bin nem** (a bin-választás a `selected_bin` állapotot állítja, és a `project.select` csak tételeket visz — `project.py` 1569–1579. sor). A kijelölés a panel saját útján megy (`itemSelectionChanged` → `project.select`), tehát a Qt-ban nincs új felismerési vagy leképezési logika (GDR-24). Az area-kötés kontextusa a Project (az MG10 óta létezik). *Elvetett alternatíva:* a bin-eket is kijelölni (a `project.select` ezt nem viszi, és a `selected_bin` szemantikát felborítaná).

**[DÖNTÉS 8] (István, 2026-12-10) Területkijelölés a Freeform nézeten (F2), külön fázisban.** A `FreeformCanvas` kap egy panel-metódust (a gumiszalag `mouseReleaseEvent` logikájának — `card_rect`-metszés, `_select` — újrahasznosításával), amelyet a `gesture_hud` a vásznon vagy a `….freeformScroll` görgetőn át hív. A halom (stack) kártyái a panel saját szabálya szerint viselkednek (a gumiszalag ma is `card_rect`-metszéssel dönt). A „Select / Add / Deselect” a `selected` halmazon: `hit` / `selected | hit` / `selected - hit`. *Elvetett alternatíva:* a Freeform kimarad (a Project lista „kész” lenne két nézeten, de a harmadik nézeten a gesztus nem működne, és a P-MG10-2 már mindhárom nézetet teszteli).

**[DÖNTÉS 9] (István, 2026-12-10) Nincs területkijelölés az Effects fán, a „VFX katalógusban”, az „Effect library”-ben és az idővonalon.** Indok: az Effects fa és az effektkönyvtár egyes kijelölésű (fent), önálló VFX-katalógus panel nincs, és a szülőterv az idővonal területkijelölését külön konfliktusvizsgálathoz köti. A „Preview, Import, Bulk action, Context action” műveleteknek az MG11 **nem készít új parancsot**: a kijelölés után a meglévő kötések futnak a kijelölésen (a kötéssel nem rendelkező lépések a P-MG11 sorokban jelölve). A szülőterv 13. fejezet pontjai közül ezek külön tervet kapnak, ha István kéri.

### 3.5 Text panel

| Tétel | Állapot | Forrás |
|---|---|---|
| Panel | `objectName = "panel.Text"`; fülek: Transcript, Captions, Graphics | `python/cfa4_qt/panels/text.py` 704–721. sor |
| Captions lista | `QTableWidget` `text.captions.list`, 5 oszlop; **minden cella** `ID_ROLE = c["id"]` (felirat-azonosító); a sorok kereső szerint szűrtek | uo. 50., 325., 460–468. sor |
| Graphics lista | `QTableWidget` `text.graphics.list`, 3 oszlop; minden cella `ID_ROLE = (clip, layer)` | uo. 620., 653–664. sor |
| Transcript | `text.transcript.words` — szavak, azonosító nélkül | uo. 157. sor |
| Szerkeszthetőség | a Captions 2., 3. és 5. oszlopa, a Graphics 3. oszlopa szerkeszthető cella; a szerkesztő megnyitásakor a cellaszerkesztő várhatóan `QLineEdit`, és a `_conflicts` `QLineEdit` fölött igaz; hogy a Qt itt valóban `QLineEdit`-et használ, nem futtattam [ELLENŐRIZETLEN] | uo. 468–472., 662–664. sor; `gesture_hud.py` 178–192. sor |
| A felirat célpont már létezik | `{"kind": "caption", "caption": <id>}`; Preview = `playhead.set` a felirat kezdetére | `gesture_ui.rs` `read_target` 3074–3178. sor (`caption` ág); MG9 terv |
| A klip célpont már létezik | `{"kind": "timelineClip", "clip": <id>}`; Preview = `playhead.set` a klip elejére (a cím grafikus klip) | MG9 [DÖNTÉS 2, 5, t159u] |
| Kontextus | `module_of` nem ismeri a `panel.Text` / `text.*` neveket → `global` | `gesture_ui.rs` 2431–2458. sor |
| A felirat a panelben | a sor kattintása / dupla kattintása a panel saját viselkedése (`captions.goTo`, a Text panelre váltás) — változatlan marad | MG9 terv 107. sor |

**[DÖNTÉS 10] (István, 2026-12-10) A Captions lista sora `caption` célpont (meglévő fajta, nincs új protokollfaj).** A `target_at` a `text.captions.list` cellájának `ID_ROLE`-jából küld `{"kind": "caption", "caption": id}`-t; a motor ugyanúgy ellenőrzi, mint az idővonali felirat-sort. A fejlécsor és az üres terület nem célpont.

**[DÖNTÉS 11] (István, 2026-12-10) A Graphics lista sora `timelineClip` célpont** (csak a sor klipje; a réteg — `layer` — nem számít, mert a `timelineClip` Preview-ja a klip eleje). A motor ellenőrzi, hogy a klip létezik. Új fajta nincs. A Transcript fül **nem** célpont (nincs azonosító). *Elvetett alternatíva:* `graphicLayer` új fajta (nincs hozzá köthető parancs, MG9 [DÖNTÉS 2] indoka).

**[DÖNTÉS 12] (István, 2026-12-10) Új `Text` gesztuskontextus.** `module_of`: `panel.Text` és `text.*` → `Text`; `canonical_context`: `"text"` → `"Text"`; a profilnézet 7. beépített sora `{"context": "Text", "panel": "Text", "builtin": true, "mappings": [], "commands": ["playhead.set", "window.panel.Text"]}`; a `_panel_widget` a `text.` előtagot a panel-névhez sorolja (`gesture_hud.py` 145–154. sor mintájára). A felkínált parancsok: a meglévő, V-19-ben nem szereplő `playhead.*` / `window.*` névtér (`gesture_command_allowed`, `control_surfaces.rs` 272–281. sor); új V-19 parancs nincs. Szükséges i18n-sor csak akkor készül, ha a profilnézet / beállítófelület új, még nem fordított feliratot ír ki — ezt az F3 elején ellenőrzöm, nem feltételezem [ELLENŐRIZETLEN]. *Elvetett alternatíva* (MG9 [DÖNTÉS 12] szerint akkor elvetve, most újra mérlegelve): a Text panel `global` kontextusban marad — ekkor a `Text`-hez kötött kötés nem oldódik fel, és a panel fölötti `global` kötés nem a panelhez igazodik.

### 3.6 Details műveletek

- A szülőterv a „Details”-t lehetséges műveletként nevezi (12. fejezet 482. sor; 18. fejezet, Media Browser profil, 641. sor), parancsot nem ad meg.
- **Nincs célpontot fogadó, gesztusra köthető Details-parancs.** A meglévő lekérdezések (`source.inspect`, `project.inspect`, `sequence.inspect`, `effects.inspect`) adatot adnak, nem jelenítenek meg felületet; a `file.mediaPropertiesFile {path}` lekérdezés, amelynek a Properties-párbeszédét a `main_window.py` `pick_and_run` útja nyitja (1758–1791. sor). **[FORRÁS]** `crates/engine/src/commands.rs` 3063., 4058., 4060., 3570. sor; `crates/engine/src/project_tools.rs` 126., 874. sor.
- Az MG8 [DÖNTÉS 6, t155u] és az MG9 (Details: „nincs külön művelet”) már kimondta: új felület és új fordítások kellenének, és a GDR-25 miatt a gesztus nem lehetne az egyetlen út.
- Hogy a gesztus `surfaceAction`-útja a `file.mediaPropertiesFile` válaszából megnyitná-e a párbeszédet, nem igazolt [ELLENŐRIZETLEN]; a `path` paraméter kitöltése új `target_params` ágat és új V-19 azonosítót kérne (új AC-17 útvonallal).

**[DÖNTÉS 13] (István, 2026-12-10) A Details nem az MG11 része; az MG11 nem vezet be Details-parancsot.** Ha István Details-gesztust kér, külön, kicsi terv készül, amely először a párbeszéd-út működését vizsgálja (olvasó audit), és csak utána dönt a V-19-bővítésről.

### 3.7 HID++, GDR-06, GDR-08 — a szülőterv szerint kizárt vagy blokkolt

- **HID++:** a szülőterv az első kiadásból kizárja (V-08): 5.1 tábla D út, 169. sor; 25. fejezet 933. sor; 27. fejezet 983. sor. A kódban HID++ / libratbag / Solaar **nincs** (a `grep -rIl` csak az MG8–MG10 terv- és a szülőterv-dokumentumokat találja). A meglévő HID-út a ShuttlePRO hidraw-olvasója (`crates/surface/src/hid.rs`, `hid_in.rs`), nem gyártói protokoll; a HID-értékelés a hidapi-t és a libusb-t elutasította (`docs/plans/CFA4-CONTROL-SURFACE-HID-EVALUATION.md` 11–13. sor). Gyártói protokollhoz kell: konkrét eszköz (modellek listája), jogosultságmodell, licencvizsgálat, új függőség — egyik sem adott. Licencet és eszközkörnyezetet nem vizsgáltam [ELLENŐRIZETLEN].
- **GDR-06 (globális asztali gesztus):** 27. fejezet 968–969. sor: „Globális Linux desktop gesture kezelés”, „KDE/GNOME rendszerintegráció” az első kiadáson kívül; AC-16 (825. sor): az evdev-út csak bekapcsolva, csak a kiválasztott eszközön, aktív CFA4-ablak nélkül nem indul parancs. A mai evdev-út ezt az ablak-aktív kapuval tartja (MG7). Globális gesztus ennek éppen ellenkezője volna.
- **GDR-08 (parancslánc):** 9. fejezet 413–420. sor és 29. fejezet 1012. sor: a CFA4-ben nincs parancslánc-rendszer; a többparancsos kötés csak a közös makró-/láncmodell után jöhet, amelyről a tulajdonos a CFA4-CONTROL-SURFACE-001 és a HW-CONTROL-SURFACES-001 keretében dönt; a gesztusprojekt **nem hozhatja létre** ezt a modellt. A mainen `crates/` alatt nincs `cfa4-control-macros` crate (a HW-CONTROL-SURFACES terv 219. sora csak tervezi), és nincs `macro.*` parancs. **[FORRÁS]** `ls crates`, `grep`.

**[DÖNTÉS 14] (István, 2026-12-10) A HID++ nem az MG11 része.** Ha István gyártói protokollt kér, külön **olvasó audit-terv** készül (nem kód): kell hozzá a konkrét egér(ek) megnevezése, a jogosultság- és licencvizsgálat, és a szülőterv V-08 felülvizsgálata.
**[DÖNTÉS 15] (István, 2026-12-10) A GDR-06 marad kizárva.** Csak a szülőterv 27. fejezetének és az AC-16-nak tulajdonosi felülírásával (új terv, új jóváhagyás) vehető fel.
**[DÖNTÉS 16] (István, 2026-12-10) A GDR-08 nem az MG11 része és a gesztusprojektben nem is lehet.** A közös makró-/láncmodell a CFA4-CONTROL-SURFACE-001 és a HW-CONTROL-SURFACES-001 dolga (R1.3); a gesztusprojekt akkor folytathatja, ha ott a tulajdonos döntött. Én ezt nem nyitom meg.

## 4. Műveletek (a szülőterv 12. és 13. fejezetének listája szerint)

- **Select / Deselect / Multi-select** a Project panelen: új, F1–F2 (a `select` / `add` / `deselect` area-művelet; a `deselect` a kijelölésből vesz ki).
- **Preview** (Text panel): a Captions-sor `playhead.set` a felirat kezdetére; a Graphics-sor `playhead.set` a klip elejére — meglévő viselkedés új felületen (F3).
- **Context-specific action** (alkalmazott effekt): `effects.toggleEnabled` az `appliedEffect`-en (F4).
- **Open:** a Project tételén már MG10 (`source.open`); a Text panelből a `window.panel.Text` meglévő, szabad.
- **Import / Favorite / Bulk action:** a területkijelölés ezekhez a kijelölést adja; új parancs nincs ([DÖNTÉS 9] (István, 2026-12-10)).
- **Details:** nincs ([DÖNTÉS 13] (István, 2026-12-10)).
- **Destruktív / projektet módosító:** a szülőterv 12. fejezete és a GDR-13 szerint nem véletlen gesztusra. Egyetlen kivétel a visszavonható `effects.toggleEnabled` ([DÖNTÉS 5] (István, 2026-12-10)).

## 5. Motor-, protokoll- és Qt-változások ([DÖNTÉS 1–18] (István, 2026-12-10))

### 5.1 Protokoll (`surface.gesture.sample` `target`, additív, `PROTOCOL = 1`)

- Új alternatíva: `{kind: "appliedEffect", clip: <u64>, index: <u64>, effect: <str>}` ([DÖNTÉS 4] (István, 2026-12-10)). Hiányzó vagy ismeretlen mező, nem létező klip / sorszám, vagy nem egyező effektazonosító: hiba, nincs küldés. A `caption` és a `timelineClip` fajta változatlan.
- Az area-válasz alakja (`{"op", "context", "from", "to"}`) változatlan; csak az `context` lehet `Project`.

### 5.2 Motor (L4, `crates/engine`)

- `read_target` (`gesture_ui.rs` 3074–3178. sor): `appliedEffect` ág; `resolve_target` (3179. sor): a klip / sorszám / azonosító ellenőrzése a projektből (GDR-24: a Qt csak azonosítót küld).
- `target_params` (3006. sor): `(appliedEffect, effects.toggleEnabled)` kitölti a `clip` és `index` mezőt, ha a kötés nem adta meg; más parancshoz nem; a `NO_APPLIED_EFFECT` HUD-szöveg („No applied effect under the pointer”) hiányzó célpontnál.
- `GESTURE_TARGETED_COMMANDS` (`control_surfaces.rs` 248–261. sor): plusz `"effects.toggleEnabled"` (9 → 10); `GESTURE_FREE_COMMANDS` (5) változatlan; a `GESTURE_COMMAND_REFUSAL` a többi módosító parancsra marad (a negatív teszt a listát őrzi).
- Kontextusok: `module_of` + `canonical_context` + profilnézet 7. sora ([DÖNTÉS 12] (István, 2026-12-10)). Az area-kötés motoroldalon általános (`take_context` bármely érvényes kontextust fogad), tehát a `Project` területkijelöléshez motorváltozás **várhatóan nem kell**; ezt az F1-ben teszttel igazolom, nem feltételezem [ELLENŐRIZETLEN].
- Új HUD-szöveg: `NO_APPLIED_EFFECT` — a 34 `i18n/*.tsv` katalógusban saját sor (R5.8, R1.10: csak a saját sor, nincs átrendezés); magyar fordítás ugyanabban a commitban.

### 5.3 Qt (`python/cfa4_qt`)

- `gesture_hud.py`: `_area_view` a Project nézeteket is felismeri (`_PROJECT_VIEW`, 79. sor); `apply_area` fa-bejárással a `QTreeWidget`-re; Freeform-ág a vászon új metódusán át; `target_at` új ágai: `text.captions.list` → `caption`, `text.graphics.list` → `timelineClip`, az `EffectHeader` sora → `appliedEffect`; `_panel_widget` a `text.` előtaggal.
- `panels/project.py`: a `FreeformCanvas` új, nyilvános „terület-kijelölés” metódusa (a meglévő `_select`-et hívja); a List / Icon nézet kijelölési útja változatlan.
- `panels/effect_controls.py` / `panels/text.py`: a gombok, kattintások, szerkesztés és helyi menü **változatlan** (a bal gomb csak próba, a panel megtartja a kattintást — qt-parity 6.26).
- `main_window.py`: az `AC17_COMMANDS` (140–147. sor) bővül az `effects.toggleSelected` (a döntött azonosító) Qt-futtatott formával ([DÖNTÉS 6] (István, 2026-12-10)).
- A bal kattintás, a jobb gombos menü, a húzás-ejtés, a dupla kattintás és a Text panel szerkesztése **nem változik**.

### 5.4 Dokumentumok

- A terv a jóváhagyás után a repóba kerül (`docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`, R1.14a).
- Szülőterv 12. és 13. fejezet: additív pontosító mondatok (a Text panel, az alkalmazott effekt és a Project object list állapota; a VFX Object, a Details változatlanul halasztva) — az MG10 mintájára, a `…-1.1.md` 461–488. és 489–512. sorában.
- `docs/qt-parity.md` 6.22 (Area selection) és 6.23 frissítése, új 6.34 (Text panel; alkalmazott effekt), ha a dokumentumszokás külön sort kér; `docs/control-protocol.md` `target` unió: `appliedEffect`; `docs/hardware-parity.md` gesztussor.
- `docs/development/deferred-physical-tests.md`: új sorok P-MG11-1…n (R1.15), az MG10 sorai (62–67. sor) után.
- A validáció ennek a fájlnak a 14. fejezete (R1.14b; István, 2026-12-13 20:48, A opció), a dobozkorlátokkal.

## 6. Fázisok (F0…F5) — rakott PR-ok

Alap: friss `origin/main` (R1.5; a fázis indulásakor újra `git fetch`, a fej a dokumentumban rögzítve). Az F1–F5 mindegyike az előző MG11-fázis ágán áll (coordination §2.4, mint az MG7–MG10-nél). Nem rebase a mainre egy kitolt ágon, nem `--admin`, nem címke.

| Fázis | Ág | Tartalom | Érintett fájlok | Elfogadási feltétel |
|---|---|---|---|---|
| **F0** | `cursor/gesture-mg11-f0` | A jóváhagyott terv beemelése (`docs/plans/…-MG11-TERV.md`), a szülőterv 12. és 13. fejezetének pontosító mondatai. Nincs kód. | `docs/plans/`, szülőterv | A dokumentum a lánc tetején; a tesztkészlet nem romlik |
| **F1** | `…-mg11-f1` | Területkijelölés a Project **List és Icon** nézetén ([DÖNTÉS 7] (István, 2026-12-10)). | `python/cfa4_qt/gesture_hud.py`, tesztek | A téglalap alatti **tételek** (bin nem, beágyazott bin alatti is) a panel kijelölésén át kerülnek ki-/be; a Media Browser area változatlan; `project.select` a panel útján; nincs új parancs |
| **F2** | `…-mg11-f2` | Területkijelölés a **Freeform** nézeten ([DÖNTÉS 8] (István, 2026-12-10)). | `panels/project.py`, `gesture_hud.py`, tesztek | A kártyák a gumiszalag szabályával jelölődnek ki; `project.select` egyszer megy; a Freeform saját gumiszalagja, mozgatás, halom változatlan |
| **F3** | `…-mg11-f3` | **Text panel**: `caption` ([DÖNTÉS 10] (István, 2026-12-10)) és `timelineClip` ([DÖNTÉS 11] (István, 2026-12-10)) célpont, `Text` kontextus ([DÖNTÉS 12] (István, 2026-12-10)). | `gesture_ui.rs`, `gesture_hud.py`, `panels/gesture_settings.py` (ha a kontextus-lista kéri), tesztek | A két lista id-t küld; a Transcript, a fejléc és az üres terület nem; a szerkesztés védett; az MG9 idővonali felirat-viselkedése változatlan |
| **F4** | `…-mg11-f4` | **Alkalmazott effekt**: `appliedEffect` ([DÖNTÉS 4] (István, 2026-12-10)), `effects.toggleEnabled` V-19-ben ([DÖNTÉS 5] (István, 2026-12-10)), AC-17 ([DÖNTÉS 6] (István, 2026-12-10)), HUD-szöveg + 34 katalógus. A billentyű `Alt+Shift+B` ([DÖNTÉS 6], István, 2026-12-11). | `gesture_ui.rs`, `control_surfaces.rs`, `effect_controls.py` (csak olvasás a célponthoz), `gesture_hud.py`, `main_window.py`, `shortcut_presets.rs`, `i18n/*.tsv`, `test_qt_gesture_ac17.py` | Elavult sorszám / effektazonosító → nincs parancs, HUD-hiba; `effects.remove` nem kap indexet; az AC-17 teszt zöld; a V-19 lista 10 + 5 |
| **F5** | `…-mg11-f5` | VALIDÁCIÓ (ennek a fájlnak a 14. fejezete, R1.14b), `deferred-physical-tests.md` P-MG11 sorok, `qt-parity.md`, `control-protocol.md`, `hardware-parity.md`; **új Gazda-issue**. | dokumentumok | A dokumentumok és a lánc zártak |

## 7. Tesztterv (doboz, debug; a korlátok megnevezve)

A tesztnevek **javasoltak**, még nem léteznek. A dobozkorlátok (az MG10 tervben, 2026-12-07-én rögzítve; most nem mértem újra [ELLENŐRIZETLEN]): nincs fizikai egér, nincs `/dev/input`, a teljes `test_qt_gui.py` és a `cargo xtask ci` / release build OOM miatt nem futtatható; ismert, a témától független bukások: cineform, két Qt-alapvonal. A fázisok csak debug tesztet ígérnek; a #403 köteg nem kötelező ellenőrzéseinek (Qt6 GUI teszt, csomagolás) állapotát ebben a munkamenetben nem ellenőriztem újra [ELLENŐRIZETLEN]. Minden fázison: `cargo test -p cfa4-engine gesture`, `cargo clippy -D warnings`, `cargo xtask fmt-check`, `cargo xtask layers`; Pythonnál `ruff`, `mypy`, a `python/tests/test_qt_gesture*.py` fájlok (az MG5–MG10 tesztjei zöldek maradnak).

- **F1:** Rust: `an_area_drag_over_the_project_list_is_handed_to_the_panel` (`context: "Project"`, `widget: "project.tree"`, a `…_runs_no_command` mintájára). Python: `test_project_list_area_selects_nested_items_and_no_bins`, `test_project_icon_area_selects_cells`, `test_project_bin_tab_views_are_area_views` (`projectBin.N`), `test_area_add_and_deselect_use_the_selection_model`, regresszió: a Media Browser area és a `_conflicts` védelme (keresőmező, görgetősáv) változatlan. Az `apply_area`-hoz ma nincs Qt-teszt (3.4), ezért az F1 az MG5-ös viselkedésre is regressziós tesztet ad.
- **F2:** `test_freeform_area_selects_cards_in_the_rectangle`, halom-eset, `add` / `deselect`, a `project.select` egyszer megy, a meglévő gumiszalag-teszt zöld.
- **F3:** Rust: `module_of("text.captions.list") == Text`, `canonical_context("text")`, a profilnézet 7. sora, a `caption` és `timelineClip` célpont a `Text` kontextusban `playhead.set`-et ad (a `NOTHING_TO_JUMP` nem). Python: `target_at` a Captions- és Graphics-cellákon; a Transcript, a fejléc, az üres terület `None`; szerkesztés alatt a `_conflicts` véd; az MG9 idővonali felirat-ág változatlan.
- **F4:** Rust: `read_target` ellenséges esetek (hiányzó mező, túl nagy sorszám, nem létező klip, eltérő effektazonosító, rossz típus); a `target_params` csak a `toggleEnabled`-hez tölt; `effects.remove` `appliedEffect`-tel **nem** kap indexet; a V-19 lista 10 + 5, és a `GESTURE_COMMAND_REFUSAL` továbbra is elutasítja `effects.reset`-et, `effects.setParam`-ot, `project.delete`-et; egy `toggleEnabled` gesztus után pontosan egy undo-bejegyzés. Python: a fejlécsor → `appliedEffect`, a keyframe sáv → `keyframe` (MG8 regresszió); az `fx` gomb bal kattintása a panel viselkedése marad; AC-17 teszt zöld az új azonosítóval.
- **F5:** dokumentum-ellenőrzés, nem új viselkedés.

A fizikai igazolás István gépén van (8. fejezet). A „Mért” oszlopokat ez a terv **nem** tölti ki.

## 8. Fizikai tesztek István gépén

**[DÖNTÉS 17] (István, 2026-12-10) Időzítés:** a P-MG11 sorok a `deferred-physical-tests.md`-be kerülnek (R1.15). Az MG7 P0–P16, MG8 P-MG8-1…4, MG9 P-MG9-1…6 és MG10 P-MG10-1…6 a 2026-12-24…27-i ablakban marad; a P-MG11-1…9 sorokat **akkor** vennéd fel ugyanabba az ablakba, ha az MG11 addigra a mainen van; különben közvetlenül utána, külön körben, hogy a mérések ne keveredjenek. Döntés: ha az MG11 2026-12-23-ig nincs a mainen, a P-MG11-1…9 sorok külön körben, a 2026-12-24…27-i ablak után következnek; ha addigra a mainen van, felvehetők ugyanabba az ablakba.

A sorok (mindegyik KDE Plasma Waylanden, valódi egérrel; a tanult oldalgombos vonás, illetve az area-kötés):

| Azon | Mi | Elvárt |
|---|---|---|
| P-MG11-1 | Project **List** nézet: area-kötés (`select`, `add`, `deselect`), bin-ek kibontva és összecsukva | a téglalap alatti tételek kijelölődnek / kikerülnek, bin nem; a számláló („N of M items selected”) egyezik; a keresőmező és a görgetősáv fölött nincs area |
| P-MG11-2 | **Icon** nézet, bin-ablak és bin-fül (`projectBin.N`) | ugyanaz; a kijelölt tételek a Source Monitor / `project.select` szerint egyeznek |
| P-MG11-3 | **Freeform** nézet, halmokkal | a téglalapot metsző kártyák kijelölődnek (a halom a panel szabálya szerint); a kártya mozgatása, a gumiszalag változatlan |
| P-MG11-4 | Rövid kattintás (utazás nélkül), és az area-kötéssel azonos gombbal húzás a **Media Browseren** | a kattintás nem area; a Media Browser area az MG5 szerint működik |
| P-MG11-5 | Text panel **Captions** lista: `playhead.set` kötés a sor fölött; szerkesztés alatt, fejlécen, üres területen | a lejátszófej a felirat kezdetére áll; szerkesztés alatt, fejlécen, üres területen nincs parancs; a dupla kattintás és a cellaszerkesztés a panelé |
| P-MG11-6 | Text panel **Graphics** lista, és a **Transcript** fül | a lejátszófej a klip elejére áll; a Transcript fölött HUD-hiba / nincs parancs |
| P-MG11-7 | **Alkalmazott effekt**: `effects.toggleEnabled` kötés az Effect Controls fejléc fölött (videó- és hangklip), az „fx” gomb bal kattintása | az effekt ki-/bekapcsol, egy undo-lépés; a bal kattintás az „fx” gombon továbbra is a panel viselkedése |
| P-MG11-8 | Elavult cél: az effekt törlése / áthelyezése a vonás közben (ha kivitelezhető) | nincs parancs a rossz effektre; HUD-hiba |
| P-MG11-9 | HiDPI (125%, 150%): a területkijelölés téglalapja és a fejléc / cella találata | a kijelölés a rajzzal egyezik; nincs elcsúszás |

A „Mért” oszlopok üresek maradnak, amíg István nem méri.

## 9. Kockázatok és függőségek

- **R1.11:** 23 nyitott PR (2026-12-10 19:58, Europe/Budapest); a szám változhat, a terv jóváhagyása így is szükséges.
- **Index-eltolódás (alkalmazott effekt):** az effektpéldánynak nincs stabil azonosítója (`effect.rs` 105–119. sor); a sorszám elmozdulhat a vonás és a végrehajtás között. Védelem: az effektazonosító őr és a végrehajtáskori ellenőrzés ([DÖNTÉS 4] (István, 2026-12-10)); a P-MG11-8 sor ellenőrzi.
- **V-19 bővítés és AC-17:** az új azonosító új menü- és billentyűútvonalat kér; a billentyű ütközhet. István az `Alt+Shift+B`-t választotta, amely az ütközésvizsgálat szerint mind a 4 beépített presetben szabad ([DÖNTÉS 6], 2026-12-11); a szabadságát Rust-teszt őrzi.
- **Beépített (`intrinsic`) effektek** kapcsolhatósága a motorban és a hangklip fejlécének `effectControls.audio.<index>` klip-azonosítója ellenőrizetlen; az F4 elején kódolvasás és teszt dönt.
- **A List nézet fa-bejárása:** a látható / kibontott sorok kezelése és a viewport-koordináták elcsúszása (görgetés, HiDPI) hibás találatot adhat; a P-MG11-1 és -9 mér. A bin-ek kihagyása a `selected_bin` szemantikát védi.
- **Freeform halmok:** a `card_at` / gumiszalag a panel saját szabálya; az area ezt örökli, nem írja felül.
- **Szerkesztés alatti cellák a Text panelben:** a `_conflicts` védelem a cellaszerkesztőre (`QLineEdit` a szülői láncban) kódolvasás alapján áll; fizikai igazolás a P-MG11-5.
- **i18n:** új HUD-sor a 34 `i18n/*.tsv` katalógusban (R1.10: csak a saját sor). Az alap a friss main, és az MG7–MG10 a mainen van, ezért `merge-tree` vizsgálat az ősre nem kell.
- **Dobozkorlát:** nincs evdev, nincs valódi egér, nincs teljes GUI-teszt / release CI (7. fejezet).
- **Más projekt:** a CFA4-VFX-001 (VFX Object), a CFA4-CONTROL-SURFACE-001 / HW-CONTROL-SURFACES-001 (makró-/láncmodell) döntései az MG11-et nem blokkolják, de a tovább halasztott pontok rájuk várnak (R1.3).

## 10. PR- és gazdafolyamat (docs/coordination.md, AGENTS.md R1)

**[DÖNTÉS 18] (István, 2026-12-10) Alap, lánc és engedélyek.** (a) Az F0 a friss `origin/main`-ből indul (R1.5); az F1–F5 mindegyike az előző MG11-ágra épül, rakott PR-okként (coordination §2.4, mint az MG7–MG10-nél). (b) Minden kész PR „Ready for review”, a leírásban szerepel, hogy kész; `Munkamenet:` sor és `Claude-Session:` commitsor az R1.9 szerint. (c) Az F5 után **új** issue: `Gazda: #N, … (CFA4-CONTROL-SURFACE-GESTURE-001 MG11 F0–F5: …)` a beolvasztandó PR-okkal. (d) A beolvasztás a gazdán keresztül, köteg-PR-ral (coordination §3a), `cargo-check` és `full-validation-gate` kötelező, az ág naprakész; nincs `cfa4-full-validation` címke (a címkét csak a gazda teszi fel, §3b.2), nincs `--admin` / bypass, **és amíg nyitott köteg-PR van, nem olvasztok be (§3a.6)**. (e) A 2026-12-08-i beolvasztási engedély (MG7–MG10) elfogyott; az MG11 beolvasztásához új, kifejezett engedély kell — enélkül a PR-okat a gazda olvasztja. (f) A `push` és a PR-nyitás **külön engedélyt kér**: a klón push URL-je `DISABLED-no-push`; a terv jóváhagyó üzenetében István nevezze meg a pusholást és a PR-ok nyitását, különben a kész fázisokat helyi git-csomagként (`/workspace/gesture-rebuild-bundles/mg11-fN.bundle`, `git bundle verify`) mentem, és megállok. **A 2026-12-10-i elfogadás ezt a két engedélyt (push és PR-nyitás) és a saját beolvasztás engedélyét NEM adja meg**; ezek külön, kifejezett döntést kérnek.

Minden fázis után azonnali, ellenőrzött biztonsági mentés (`git bundle` + `verify` + sha256) a `/workspace/gesture-rebuild-bundles/` alá. A `/workspace/gesture-ops/land.sh`-t nem használom.

## 11. Amit nem ellenőriztem / nem tudok a dobozon

- A render C0 / F3 és a VFX-2 állapota (a VFX Object függősége) — csak a dokumentumok és a README alapján.
- Az Effects fa alapértelmezett kijelölési módja (a kód nem állítja be; a Qt alapértelmezését nem futtattam).
- A beépített (`intrinsic`) effektek `effects.toggleEnabled` viselkedése a motorban; a hangklip fejlécének azonosító-kezelése.
- Hogy a gesztus `surfaceAction`-útja a `file.mediaPropertiesFile` Properties-párbeszédét megnyitná-e (Details).
- A Text panel cellaszerkesztőinek és a `_conflicts` védelmének viselkedése valódi egérrel.
- A List nézet fa-bejárásának és a Freeform halmok találatának valós egérrel mért pontossága, HiDPI-n.
- Az area-trigger motoroldali általánossága a `Project` kontextusra (az F1 teszttel igazolja).
- A doboz korlátai a `origin/main` mai állapotán (a `cargo xtask ci`, a release build, a teljes Qt-készlet); a #403 köteg nem kötelező ellenőrzéseinek mai állapota.
- Anyanyelvi ellenőrzés a magyar fordításokra (az új HUD-sorra is).
- A HID++ / libratbag licenc- és eszközkörnyezete; a GDR-06 Wayland-oldali lehetőségei (nem vizsgáltam; a szülőterv kizárja).
- A nyitott PR-ok száma a 2026-12-10 19:58-as olvasás óta változhat.

## 12. Ami az MG11 után még hátravan (csak tájékoztatás; nincs javaslat az indításukra)

- **VFX Object** — a VFX-2 (`VfxGraph`) után ([DÖNTÉS 3] (István, 2026-12-10)).
- **Details műveletek** — külön, kis olvasó audit után ([DÖNTÉS 13] (István, 2026-12-10)).
- **HID++ / libratbag** — külön olvasó audit-terv, ha István kéri ([DÖNTÉS 14] (István, 2026-12-10)).
- **GDR-06** — csak tulajdonosi felülírással ([DÖNTÉS 15] (István, 2026-12-10)).
- **GDR-08** — a közös makró-/láncmodell tulajdonosi döntése után, nem a gesztusprojektben ([DÖNTÉS 16] (István, 2026-12-10)).
- **Területkijelölés az idővonalon** — csak külön konfliktusvizsgálat után (szülőterv 13. fejezet).
- **Fizikai tesztek** az MG7 P0–P16, MG8 P-MG8-1…4, MG9 P-MG9-1…6, MG10 P-MG10-1…6 sorokra, 2026-12-24…27, István gépén; a doboz ezeket nem pótolja.

## 13. Források

- Olvasó kivonat: `/workspace/mg11-src` ← `git archive origin/main` (`a23856237a976e82ac5dace49897a6f5f6e55824`).
- Klón (push letiltva): `/workspace/cfa4-editor-gesture`; csak `git fetch` futott, a munkafa és az ágak nem változtak.
- `origin/main` fej: `a23856237` (2026-12-08 14:31:29 +01:00); a #403 köteg `f80550dff1264be6ef76665c9a8aba039a107cb4` őse.
- Nyitott PR-ok száma: 23 (`gh`, 2026-12-10 19:58, Europe/Budapest).
- Szabályok: `AGENTS.md` (R0–R7), `docs/coordination.md` (§3a, §3b), `VISION.md` (Qt6, Linux).
- Szülőterv: `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`; változáslista `…-1.1-VALTOZASOK.md`; MG0 audit `docs/audit/CFA4-CONTROL-SURFACE-GESTURE-001-MG0.md`.
- Korábbi tervek: `…-MG8-TERV.md`, `…-MG9-TERV.md`, `…-MG10-TERV.md` és `…-MG10-VALIDACIO.md` (repó); `/workspace/gesture-rebuild-bundles/MG9-TERV.md`, `MG10-TERV.md` (formai minta).
- Más dokumentumok: `docs/plans/CFA4-VFX-001.md`, `crates/expr/README.md`, `docs/plans/CFA4-CONTROL-SURFACE-HID-EVALUATION.md`, `docs/plans/CFA4-HW-CONTROL-SURFACES-001-FINAL-1.1.md`, `docs/development/deferred-physical-tests.md`, `docs/qt-parity.md`.
- Ez a fájl: `/workspace/gesture-rebuild-bundles/MG11-TERV.md`; jóváhagyás nélküli tervezet.

## 14. Validáció (F5) – területkijelölés a Project panelen, a Text panel listái és az alkalmazott effekt

Állapot: **F0–F4 a mainen van, F5 ez a dokumentum.** „Kész” csak az, ami a mainen van; az F5 PR addig nincs kész, amíg a gazda be nem olvasztja. Ez a dokumentum különválasztja a dobozon (felhős gép, debug build) futtatott ellenőrzéseket és az István gépén még elvégzendő méréseket. A terv: [`CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md`](CFA4-CONTROL-SURFACE-GESTURE-001-MG11-TERV.md), jóváhagyva 2026-12-10 20:46-kor (Europe/Budapest); a [DÖNTÉS 6] billentyűje (`Alt+Shift+B`) István 2026-12-11 04:37-es döntése. A szülőterv: [`CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`](CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md) 12. és 13. fejezet.

**Szabály a számokra:** ebben a dokumentumban minden szám vagy a dobozon mért szintetikus érték (így jelölve), vagy üres, és István gépén kell kitölteni. A referenciagépre vagy valódi egérre vonatkozó számot nem írok be.

### 14.1 Lépések és PR-ok

| Lépés | PR (alap) | Commit | Tartalom | Állapot 2026-12-13 20:30 (Europe/Budapest) |
|---|---|---|---|---|
| F0 | #465 (`main`) | `4ecccf258` | a jóváhagyott terv a `docs/plans/` alatt; a szülőterv 12. és 13. fejezetének MG11-jelölései | a mainen (a #515 „Köteg 21” beolvasztásával, 2026-12-11 23:06 UTC = 2026-12-12 00:06 CET) |
| F1 | #468 (`cursor/gesture-mg11-f0`) | `3a653e7b2` | területkijelölés a Project List és Icon nézetén (`gesture_hud.py`), motorteszt, `test_qt_gesture_mg11.py` | a commit a mainen van (`Merge #468 into bundle 21`, #515); a PR GitHub-állapota nyitott (az alapja egy rakott ág) |
| F2 | #469 (f1) | `273660be8` | területkijelölés a Freeform nézeten (`FreeformCanvas.select_area`) | a commit a mainen van (#515); a PR nyitott |
| F3 | #470 (f2) | `a02803531` | Text panel: `caption` és `timelineClip` célpont, `Text` kontextus | a commit a mainen van (#515); a PR nyitott |
| F4 | #473 (f3) | `b4a9af04e`, `021466228` | alkalmazott effekt (`appliedEffect`), `effects.toggleEnabled` a V-19-ben, AC-17 (Clip ▸ Toggle Effect), HUD-szöveg 34 katalógusban; a billentyű `Alt+Shift+B` | mindkét commit a mainen van (#515); a PR nyitott |
| F5 | ez a PR (`main`) | – | ez a dokumentum; `deferred-physical-tests.md` P-MG11-1…9; `qt-parity.md` 6.22, 6.23 és új 6.34; `control-protocol.md`; `hardware-parity.md`; a terv repóbeli példányának szinkronja | a gazdánál |

Az F5 az `origin/main` 05dcbbbca fejére épül (a #839 „Köteg 28” beolvasztása után, 2026-12-13 17:43 CET), nem az F4 ágra, mert az F0–F4 tartalma már a mainen van. A #468–#470 és #473 PR-okhoz nem nyúltam (nem zártam le, nem frissítettem az águkat, nem pusholtam rájuk); a sorsuk a gazdáé.

### 14.2 Elfogadási feltételek (a terv 5–7. fejezete szerint)

| Feltétel | Állapot | Bizonyíték (dobozon futott teszt / kódhely) | Ami István gépén marad |
|---|---|---|---|
| [DÖNTÉS 7] A Project List és Icon nézetén (a panelen, a bin-fülön és a bin-ablakon) az area-kötés a téglalap alatti **tételeket** jelöli ki / adja hozzá / veszi ki; bin soha, a kibontott bin alatti tétel igen, a becsukott vagy rejtett bin alatti sor nem. A kijelölés a nézet saját modelljén megy, így a panel saját útja küld egy `project.select`-et. | ✅ offscreen | `test_project_list_area_selects_nested_items_and_no_bins`, `test_project_icon_area_selects_cells`, `test_project_bin_tab_views_are_area_views`, `test_area_add_and_deselect_use_the_selection_model`, `test_an_area_stroke_over_the_project_list_selects_through_the_panel` | P-MG11-1, P-MG11-2, P-MG11-9 |
| Új parancs nincs; a motor a Project kontextusban felvett area-kötést a panelnek adja, és a Media Browser area-kötése a Project nézeten nem fut. | ✅ szintetikus | `gesture_ui::mg11_tests::an_area_drag_over_the_project_list_is_handed_to_the_panel`, `a_media_browser_area_is_not_a_project_area` | – |
| A Media Browser area és a `_conflicts` védelem (keresőmező, görgetősáv) változatlan; a Media Browser Favorites nézete nem area-nézet. | ✅ offscreen | `test_media_browser_area_and_conflicts_are_unchanged` (`_conflicts` a keresőmezőre és a görgetősávra; `_area_view` a Favorites nézetre `None`); az MG5-ös teszt zöld | P-MG11-4 |
| [DÖNTÉS 8] Freeform nézet: a gumiszalag szabályával (a halom hátsó kártyája is, ha a téglalap eléri) jelöl ki; select / add / deselect; egyetlen `project.select`; a kártyák nem mozdulnak; a gumiszalag változatlan. | ✅ offscreen | `test_freeform_area_selects_cards_in_the_rectangle`, `test_freeform_area_takes_a_stack_by_the_marquee_rule`, `test_freeform_area_add_and_deselect`, `test_an_area_stroke_over_the_freeform_canvas_selects_once` | P-MG11-3 |
| [DÖNTÉS 9] Az Effects fán, a VFX-katalógusban, az Effect library-ben és az idővonalon nincs területkijelölés. | ✅ kódhely | `python/cfa4_qt/gesture_hud.py` `_area_view`: csak a Media Browser két nézete, a Project List / Icon és a Freeform vászon area-nézet | – |
| [DÖNTÉS 10, 11] A Text panel Captions listájának cellája `caption`, a Graphics lista sora a klipje (`timelineClip`, a réteg nem számít); a kötött `playhead.set` idő nélkül a felirat, illetve a klip kezdetére ugrik; hiányzó vagy törölt objektumnál nincs parancs (`NOTHING_TO_JUMP`). | ✅ szintetikus, offscreen | `caption_and_graphics_rows_in_the_text_context_jump_the_playhead`; `test_a_captions_row_is_a_caption_target`, `test_a_graphics_row_is_its_clip` | P-MG11-5, P-MG11-6 |
| A Transcript fül, a fejlécsor, az üres terület és a szerkesztett cella (`QLineEdit`, a `_conflicts` védi) nem célpont. | ✅ offscreen | `test_the_transcript_and_the_editor_are_no_target` | P-MG11-5, P-MG11-6 |
| [DÖNTÉS 12] A Text panel és fülei / listái a `Text` kontextusban vannak (a `panel.TextToSpeech` nem): a 7. beépített profilsor (`playhead.set`, `window.panel.Text`); a globális kötés a Text panel fölött nem fut. | ✅ szintetikus, offscreen | `the_text_panel_is_the_text_context`, `a_global_binding_does_not_run_over_the_text_panel`; `test_the_text_panel_is_the_text_context` | P-MG11-5 |
| [DÖNTÉS 4] Az Effect Controls fejlécsora (hangklipé is) `appliedEffect` célpont (`clip`, `index`, `effect`); elavult sorszám vagy eltérő effektazonosító, hiányzó mező, nem létező klip, rossz típus → nincs parancs, HUD-hiba „No applied effect under the pointer”. | ✅ szintetikus, offscreen | `hostile_applied_effect_targets_are_refused`, `a_stale_or_missing_applied_effect_dispatches_nothing`, `target_params_for_applied_effects`; `test_an_effect_header_is_an_applied_effect_target`, `test_a_linked_audio_header_and_bad_header_values` | P-MG11-7, P-MG11-8 |
| [DÖNTÉS 5] Egy `effects.toggleEnabled` gesztus egy undo-lépés; a beépített (intrinsic) effektet a motor ugyanúgy kapcsolja, mint az „fx” gomb; `effects.remove` nem kap indexet; a V-19 lista 10 + 5, a többi módosító parancs (`effects.reset`, `setParam`, `project.delete`) elutasítva. | ✅ szintetikus | `an_applied_effect_fills_toggle_enabled_and_is_one_undo_step`, `toggle_enabled_is_the_one_new_v19_command`; `control_surfaces::tests::v19_option_c_allows_the_exact_ids_and_refuses_the_rest` (a `cargo test -p cfa4-engine` teljes futásában zöld) | P-MG11-7 |
| [DÖNTÉS 6] AC-17: Clip ▸ Toggle Effect (`effects.toggleSelected`, Qt-futtatott), billentyű `Alt+Shift+B`, alkalmazásszintű; mind a 4 beépített presetben szabad. | ✅ szintetikus, offscreen | `shortcuts_tests::mg11_toggle_effect_key_is_free_in_every_preset`, `ac17_gesture_command_keys_are_free_and_scoped`; `test_qt_gesture_ac17.py` (9 zöld, köztük `test_the_toggle_effect_key_is_decided`) | P-MG11-7 (a billentyű élesben) |
| A panelek saját bal gombja, dupla kattintása, cellaszerkesztése, a jobb gombos menü és az „fx” gomb változatlan. | ✅ offscreen | `test_the_fx_switch_keeps_its_left_button`; az MG5–MG10 tesztek zöldek (14.3) | P-MG11-4, P-MG11-5, P-MG11-7 |
| i18n: az új HUD-szöveg („No applied effect under the pointer”) és a „Toggle Effect” mind a 34 katalógusban; az en-gb és az en-au azonos írásmódú. | ✅ | `test_qt_translations.py` (99 zöld); `test_the_applied_effect_error_is_shown_in_the_users_language` | a nem angol szövegek anyanyelvi átnézése |
| GDR-24: a Qt csak azonosítót küld, a létezést a motor ellenőrzi. | ✅ kódhely | `crates/engine/src/gesture_ui.rs` `read_target`, `resolve_target`, `applied_effect_known` | – |
| Valódi egérrel, KDE alatt és HiDPI-n a találatok és a területkijelölés pontosak. | ⏸ fizikai tesztre vár | – | P-MG11-1…9 |

### 14.3 A dobozon futtatott ellenőrzések (debug)

A doboz felhős gép, 8 vCPU-val és 15 GB RAM-mal; nincs rajta valódi egér, KDE-ülés, Wayland, HiDPI-kijelző és `/dev/input`. A release workspace-build és a teljes `test_qt_gui.py` itt memóriahiány miatt nem fut, ezért minden futás debug profilban, a `cursor/gesture-mg11-f5` ágon történt, 2026-12-13-án 20:15–20:22 között (Europe/Budapest). Az ág az `origin/main` 05dcbbbca-ra épül, és csak dokumentumfájlokban tér el tőle (`git diff --stat origin/main..HEAD`: 7 fájl, mind `docs/` alatt), ezért a Rust- és a Python-kód azonos a main 05dcbbbca-val. A fordítási, teszt-, clippy- és Qt-futások a dokumentumok végleges szövege előtti, azonos kódú állapoton mentek; a dokumentumot érintő ellenőrzések (`xtask fmt-check`, `layers`, `parity --check-checklist` és a Python-sorozat, köztük a `test_plan_index.py`) a PR fején újra lefutottak, az eredményük a PR leírásában van.

**Környezeti megjegyzés.** A doboz cseréje óta nem volt rajta `pkg-config` és `libasound2-dev`, ezért az első futás `alsa-sys` hibával állt le (a `cargo check`, a clippy, a surface- és a CLI-teszt, a CLI-build). Én telepítettem őket (`sudo apt-get install pkg-config libasound2-dev`), és az egész futást újraindítottam; az első két próbálkozás naplói a `prepush/mg11-f5-first-attempt/` és `prepush/mg11-f5-second-attempt/` mappában maradtak, nem bizonyíték. A második próbálkozásban véletlenül két futás ment egyszerre ugyanabba a naplófájlba (a `smart_cut_mkv` teszt ott egyszer elbukott); azt leállítottam, és a lenti eredmények egyetlen, tiszta futásból valók.

| Ellenőrzés | Parancs | Eredmény | Napló |
|---|---|---|---|
| Fordítás | `cargo check --locked --workspace --lib --bins` | EXIT 0 | `prepush/mg11-f5-cargo-check.log` |
| Gesztus motorteszt | `cargo test -p cfa4-engine --lib gesture` | 112 zöld (ebből 10 `mg11_tests`) | `prepush/mg11-f5-engine-gesture.log` |
| A motor összes tesztje | `cargo test -p cfa4-engine --no-fail-fast` | 1468 zöld, 1 bukás, 6 kihagyva; a bukás az ismert `export_tests::cineform_presets_export_and_read_back` | `prepush/mg11-f5-engine-all.log` |
| Surface | `cargo test -p cfa4-surface` | 84 zöld (lib), 2 zöld (`product_source_has_no_uinput`), 1 kihagyva (`uinput_reader`, MG7 P12) | `prepush/mg11-f5-surface.log` |
| CLI `serve_surface` | `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` | 23 zöld | `prepush/mg11-f5-cli-serve.log` |
| clippy | `cargo clippy -p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings` | EXIT 0, nincs figyelmeztetés | `prepush/mg11-f5-clippy.log` |
| fmt, rétegezés, paritás | `cargo xtask fmt-check`, `cargo xtask layers`, `cargo xtask parity --check-checklist` | EXIT 0 mindhárom (`parity checklist: ok`) | `prepush/mg11-f5-fmt.log`, `-layers.log`, `-parity.log` |
| CLI-build a valódi motoros Qt-tesztekhez | `cargo build -p cfa4-cli` | EXIT 0 | `prepush/mg11-f5-cli-build.log` |
| Qt offscreen, fájlonként (`CFA4_ENGINE` a fenti binárisra): `test_qt_gesture_mg11.py` 18, `_mg10` 8, `_mg9` 9, `_mg8` 7, `_mg7` 9, `_mg6` 20, `_mg5` 11, `_ui` 7, `_ac17` 9, `_display_servers` 2 (+1 kihagyva) | mind zöld (100) | `prepush/mg11-f5-test_qt_gesture_*.log` |
| `test_qt_control_surfaces.py` 16; `test_qt_translations.py` 99 | zöld | `prepush/mg11-f5-test_qt_control_surfaces.log`, `-test_qt_translations.log` |
| `test_qt_gui.py -k project` 9; `-k "text or caption"` 20 | zöld | `prepush/mg11-f5-qtgui-k-project.log`, `-k-text.log` |
| `test_qt_gui.py -k "effect and (tree or panel)"` | 1 zöld, 1 bukás (`test_control_channel_names_effects_tree_rows_as_egui`, az alapon is bukik, 14.4) | `prepush/mg11-f5-qtgui-k-effects.log` |
| `test_qt_gui.py -k gesture` | 0 teszt (EXIT 5: a fájlban nincs ilyen nevű teszt, az MG8–MG10-ben is így volt) | `prepush/mg11-f5-qtgui-k-gesture.log` |
| CI-egyenértékű Python-sorozat: minden `python/tests/test_*.py` fájlonként, a `test_qt_gui.py` nélkül | 111 fájl-eredménysor, 1093 zöld, 10 bukás; az összevetést a 14.4 adja | `prepush/mg11-f5-ci-pytest.log` |
| `ruff check python`; `mypy` (PySide6 típusokkal) a `gesture_hud.py`, `test_qt_gesture_mg11.py` és `test_qt_gesture_ac17.py` fájlon | zöld; nincs hiba | `prepush/mg11-f5-ruff.log`, `-mypy.log` |
| `ruff format --check` a `test_qt_gesture_mg11.py` és `test_qt_gesture_ac17.py` fájlon | a `test_qt_gesture_ac17.py` egy sort átformázna (282. sor, az `effects.toggleEnabled` bejegyzése); a `test_qt_gesture_mg11.py` tiszta. A sor a 021466228 commitból (Alt+Shift+B) van a mainen; a CI-ben a `ruff format --check` csak jelentő (`cfa4-gate.yml`), nem blokkol. Nem javítottam: az F5 csak dokumentum. | `prepush/mg11-f5-ruff-format.log` |

**Amit a dobozon nem lehet lefuttatni:**
- a teljes `cargo xtask ci` (release build, memória);
- a teljes `python/tests/test_qt_gui.py` sorozat (memória, hosszú futás); csak a fenti szűrt futások mentek le;
- a valódi egér, a KDE-ülés és a HiDPI.

A GitHub CI-ellenőrzések (`cargo-check`, `branch-ownership`, `full-validation-gate`) állapotát a PR leírása és a Gazda-issue a PR megnyitása utáni olvasás szerint adja meg; a `full-validation-gate` címke nélkül piros (coordination §3b.1), a címkét csak a gazda teszi fel.

### 14.4 Az alapon is meglévő hibák

Az alap a tiszta `origin/main` 05dcbbbca (külön, nem módosított munkafán), ugyanazzal a `CFA4_ENGINE` binárissal és ugyanazzal a fájlonkénti futtatással (`prepush/mg11-f5-base-main-ci-pytest.log`). A két futás eredménye egyetlen sorban tér el: a `test_plan_index.py::test_the_repository_register_is_valid` az F5 első, ennek a dokumentumnak a nélkül készült állapotában bukott (a `docs/plans/README.md` az új fájlt már felvette, a fájl még nem létezett); ezt az F5 ezen dokumentummal oldja meg, és a végső fejen újra lefutott (a PR leírása adja az eredményt).

| Hiba | Alap (main) | F5 | Megjegyzés |
|---|---|---|---|
| `export_tests::cineform_presets_export_and_read_back` (Rust) | bukik (a korábbi MG10 és MG11 F4 futásokban is) | bukik | nem gesztuskód |
| `test_qt_control_surface_gui.py`: `test_devices_show_state_enable_and_counters`, `test_learn_panel_shows_state_hint_and_timers`, `test_profile_editor_pickup_mute_load_and_warnings`, `test_midi_monitor_filters`, `test_menus_open_the_control_surface_page`, `test_built_engine_serves_the_panels` | 6 bukik | ugyanaz a 6 | a kérésben 5 szerepelt; a 6. (`test_built_engine_serves_the_panels`) csak akkor fut, ha a `CFA4_ENGINE` be van állítva, ezért a motor nélküli futásokban nem látszott |
| `test_qt_live_studio.py::test_the_window_shows_the_empty_scene_and_survives_a_host_crash` | bukik | bukik | a témától független (Live Studio); a kérésben nem szerepelt |
| `test_qt_playback.py::test_real_engine_draft_decoding_while_playing_at_reduced_resolution`, `::test_real_engine_perf_stats_counts_shown_and_dropped_frames` | 2 bukik | ugyanaz a 2 | a témától független (lejátszás, valódi motor); a kérésben nem szerepelt |
| `test_qt_gui.py::test_control_channel_names_effects_tree_rows_as_egui` | bukik | bukik | a kérésben nem szerepelt; az MG11 alapnaplóban (`mg11-base-qtgui-real-fails.log`) is hibás volt |
| `test_qt_gui.py` `test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`, `test_tools_menu_groups_video_audio_and_publication_tools` | nem bukik (átmegy) | nem bukik (átmegy) | a kérésben alapvonali hibaként szerepeltek; ezen a mainen és ebben a gépen mindhárom zöld (`prepush/mg11-f5-qtgui-known-compare.log`) |

Az F5 új hibát nem okozott: a Rust-oldali és a Python-oldali eredmény a tiszta mainnel azonos (a kód nem változott).

### 14.5 István gépén: eljárások és jegyzőkönyv (P-MG11-1…9)

Időzítés ([DÖNTÉS 17]): a sorok akkor kerülnek a 2026-12-24…27-i ablakba, ha az MG11 2026-12-23-ig a mainen van (az F0–F4 igen, az F5 a gazdától függ); különben külön körben, az ablak után. A sorok a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md)-ben is szerepelnek, az MG7 P0–P16, az MG8 P-MG8-1…4, az MG9 P-MG9-1…6 és az MG10 P-MG10-1…6 mellett. A „Mért” oszlopot István tölti ki.

Előfeltételek:
- a demóprojekt: média-, szekvencia- és Color Matte-tétel, két bin (az egyik beágyazott, kibontva és összecsukva is kipróbálható), Freeform nézethez halom; felirat a Text panel Captions listájában és egy grafikus klip a Graphics listában; egy videó- és egy kapcsolt hangklip két-három effekttel (köztük egy beépített);
- a tanult oldalgomb;
- kötések: a Project kontextusban az area-kötés (select, add, deselect); a Text kontextusban a `playhead.set` időparaméter nélkül; az Effects kontextusban az `effects.toggleEnabled` paraméter nélkül.

| # | Eljárás | Elvárt | Állapot | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|---|---|---|
| P-MG11-1 | Project **List** nézet: az area-kötés (select, add, deselect), bin-ek kibontva és összecsukva; a keresőmező és a görgetősáv fölött is | a téglalap alatti tételek kijelölődnek / kikerülnek, bin nem; a számláló („N of M items selected”) egyezik; a keresőmező és a görgetősáv fölött nincs area | fizikai tesztre vár | | | |
| P-MG11-2 | **Icon** nézet, bin-ablak és bin-fül (`projectBin.N`) | ugyanaz; a kijelölt tételek a Source Monitor / `project.select` szerint egyeznek | fizikai tesztre vár | | | |
| P-MG11-3 | **Freeform** nézet, halmokkal | a téglalapot metsző kártyák kijelölődnek (a halom a panel szabálya szerint); a kártya mozgatása és a gumiszalag változatlan | fizikai tesztre vár | | | |
| P-MG11-4 | Rövid kattintás (utazás nélkül), és az area-kötéssel azonos gombbal húzás a **Media Browseren** | a kattintás nem area; a Media Browser area az MG5 szerint működik | fizikai tesztre vár | | | |
| P-MG11-5 | Text panel **Captions** lista: `playhead.set` kötés a sor fölött; szerkesztés alatt, fejlécen, üres területen | a lejátszófej a felirat kezdetére áll; szerkesztés alatt, fejlécen, üres területen nincs parancs; a dupla kattintás és a cellaszerkesztés a panelé | fizikai tesztre vár | | | |
| P-MG11-6 | Text panel **Graphics** lista, és a **Transcript** fül | a lejátszófej a klip elejére áll; a Transcript fölött HUD-hiba / nincs parancs | fizikai tesztre vár | | | |
| P-MG11-7 | **Alkalmazott effekt**: `effects.toggleEnabled` kötés az Effect Controls fejléc fölött (videó- és hangklipen), az „fx” gomb bal kattintása, a Clip ▸ Toggle Effect menü és az `Alt+Shift+B` | az effekt ki-/bekapcsol, egy undo-lépés a History panelen; a bal kattintás az „fx” gombon továbbra is a panel viselkedése; a menü és a billentyű a kijelölt effektet kapcsolja | fizikai tesztre vár | | | |
| P-MG11-8 | Elavult cél: az effekt törlése / áthelyezése a vonás közben (ha kivitelezhető) | nincs parancs a rossz effektre; HUD-hiba | fizikai tesztre vár (kivitelezhetősége is ott dől el) | | | |
| P-MG11-9 | HiDPI (125%, 150%): a területkijelölés téglalapja és a fejléc / cella találata | a kijelölés a rajzzal egyezik; nincs elcsúszás | fizikai tesztre vár | | | |

Ha valami nem így van, az eltérésből külön, jóváhagyandó javítás lesz. Az MG11 kapuja (mint az MG6–MG10-é) addig **részben teljesül**: a dobozon mérhető rész teljesült, a fizikai rész nyitott.

### 14.6 Ismert határok (nem hiba, vállalt)

- Területkijelölés csak a Project panelen (List, Icon, Freeform) és a Media Browseren van; az Effects fán, a VFX-katalógusban, az Effect library-ben és az idővonalon nincs ([DÖNTÉS 9]). Az idővonali területkijelölés külön konfliktusvizsgálathoz kötött (szülőterv 13. fejezet).
- A területkijelölés a kijelölést a panel saját útján végzi: új parancs nincs. A „Preview, Import, Bulk action, Context action” lépésekhez az MG11 nem készít parancsot; a meglévő kötések a kijelölésen futnak.
- A Text panel gesztus-célpontja csak a Captions és a Graphics lista; a Transcript nem ([DÖNTÉS 11]).
- A köthető új parancs egyedül az `effects.toggleEnabled`. A többi effektmódosító parancs gesztussal nem köthető ([DÖNTÉS 5]); az `effects.remove` nem kap indexet az alkalmazott effektből.
- A VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva ([DÖNTÉS 3]); a Details műveletek külön, kis olvasó audit után ([DÖNTÉS 13]); a HID++ / libratbag, a GDR-06 és a GDR-08 nem része az MG11-nek ([DÖNTÉS 14–16]).
- A nem angol katalógusok MG11-szövege („No applied effect under the pointer”, „Toggle Effect”) a bot első fordítása; anyanyelvi átnézés kell.
- A P-MG11-4 rövid kattintás esetére nincs MG11-specifikus szintetikus teszt; az MG5–MG6 tesztjei változatlanul zöldek.
- A dobozon a valódi egér, a KDE-ülés és a HiDPI nem érhető el; semmilyen mérési szám nem szerepel ebben a dokumentumban.

### 14.7 Változási napló

- 2026-12-13 — F5: első változat. Tartalma: a lépések és PR-ok, az elfogadási feltételek táblája, a dobozon futott ellenőrzések, az alapon is meglévő hibák összevetése, István gépének sorrendje és jegyzőkönyve.
