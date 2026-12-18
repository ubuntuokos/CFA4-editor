# CFA4-CONTROL-SURFACE-GESTURE-001 — MG10: a Project Object mint kontextusfüggő húzási célpont — tervezési dokumentum (F0)

**Jóváhagyva: István, 2026-12-07 06:42 (t163u, szó szerint: „a tervet jóváhagyom véglegesitsd kezdheted”).** Végleges terv. Ugyanez az üzenet a 14 pont elfogadása is; a tételek a helyükön **[DÖNTÉS n, t163u]** döntések. Az AGENTS.md R1.14a szerint a terv változatlan tartalommal a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md` helyre kerül (F0); a megvalósítás a 6. fejezet fázisai szerint indul (t162u: csak jóváhagyás vagy döntés miatt áll meg).
**Alap (csak olvasva):** `origin/main` `8aaf8bb8a` (2026-12-07 02:36, Europe/Budapest, Merge #219 `koteg/20261206-8`) és az MG9-lánc feje `origin/cursor/gesture-mg9-f4` `68ee2460f` (2026-12-07 05:11, Europe/Budapest; a lánc: #227 F0, #231 F1, #232 F2, #233 F3, #238 F4; Gazda #228). Az MG9 PR-ok és a Gazda-issue mind nyitottak, nincsenek beolvasztva. Az F3 az `effects.tree`-t Effects-kontextusú panellé tette; ez megmarad.
**Dátum:** 2026-12-07 (Europe/Budapest). **Kérés:** István, t161u 06:30 („igen mehet”, arra a kérdésre, hogy az MG10 csak kérésre indul); t162u: haladjatok logikusan a terveknek és a szabályoknak megfelelően, csak jóváhagyás vagy döntés miatt álljatok meg. Az MG9 [DÖNTÉS 7, t159u] a Project Objectet külön tervbe (MG10) tette, csak a tulajdonos kérésére.
**Formai minta:** `MG9-TERV.md` (és annak v2-tervezete); a repóban `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`, `…-MG9-VALIDACIO.md`.

**Jelölések.** **[FORRÁS]** = repófájl vagy lekérdezés, fájl- és sorszámmal, a `68ee2460f` olvasó kivonatából (`/workspace/mg10-audit-src`, `git archive`). **[DÖNTÉS n, t163u]** = István elfogadta (t163u, 2026-12-07 06:42, Europe/Budapest, szó szerint: „a tervet jóváhagyom véglegesitsd kezdheted”); a 11. fejezet 1–14. tétele, a helyén döntéssé cserélve (nem a dokumentum végére került döntésjegyzék). Az elvetett alternatívák a tétel mellett, „elvetett alternatíva” jelöléssel szerepelnek.

**Változásnapló.**
- 2026-12-07 — első változat (tervezet). Előző változat nem volt.
- 2026-12-07 06:42 — t163u, szó szerint: „a tervet jóváhagyom véglegesitsd kezdheted”. Ez a 14 pont elfogadása is: a 14 javaslati tétel a helyén [DÖNTÉS n, t163u] döntések (mentve előtte: `MG10-TERV.v2-before-dontesek.md`), a szöveg a döntött viselkedésre igazítva, az alternatívák „elvetett alternatíva” jelöléssel; új döntésfejezet a végére nem került.
- 2026-12-07 06:42 — a terv jóváhagyva (t163u; mentve előtte: `MG10-TERV.v3-dontesek.md`). Az állapotsor és a forráslista a jóváhagyott állapotra frissítve; a technikai tartalom nem változott.
- 2026-12-07 — F0 pusholva: `cursor/gesture-mg10-f0` @ `7f20a9b41` (alap: `cursor/gesture-mg9-f4` `68ee2460f`), PR #273, `mg10-f0.bundle` (verify: okay). A repóbeli másolat a v4 jóváhagyott változattal bájtra azonos.
- 2026-12-07 — F1 pusholva: `cursor/gesture-mg10-f1` @ `1dd87b52a` (alap: `cursor/gesture-mg10-f0`), PR #278, `mg10-f1.bundle` (verify: okay). Szükséges, jelölt eltérés: meglévő MG8/MG9-tesztállítások (V-19 hossza 8 → 9, `source.open` már nem tiltott, `projectItem` már nem ellenséges); a Project-hatókörű `Shift+O` a PREMIERE táblában van, nem a `CFA4_PANEL`-ben (forráspontosítás).
- 2026-12-07 — F2 pusholva: `cursor/gesture-mg10-f2` @ `3929f807a` (alap: `cursor/gesture-mg10-f1`), PR #280, `mg10-f2.bundle` (verify: okay). Szükséges, jelölt eltérés: az F1 motortesztjeinek kötései `global` helyett `Project` kontextusban (a modulkontextus nem esik vissza `global`-ra); a [DÖNTÉS 7] következménye, hogy egy `global` kötés a Project panel fölött már nem fut (mint az MG9 F3 óta az Effects fán).
- 2026-12-07 — F3 (`cursor/gesture-mg10-f3`, alap: F2): validációs jelentés (`…-MG10-VALIDACIO.md`), `deferred-physical-tests.md` P-MG10-1…6, `qt-parity.md` 6.23 frissítés és új 6.33, `hardware-parity.md` gesztussor és naplósor. Az MG10 kapuja a P-MG10-1…6 méréséig részben teljesül. Utána új Gazda-issue a #228 (MG9), #162 (MG8) és #29 (MG7) után ([DÖNTÉS 12, t163u]).

## 1. Cél, és miért ez a következő lépés

A szülőterv 12. fejezete nyolc első kiadásos objektumot sorol (`docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md` 463–472. sor). Az MG5 a Media Assetet és a Timeline Clipet, az MG8 a Keyframe-et, az MG9 (jóváhagyott terv, megvalósított F0–F4, még nem mainen) a Transitiont, a Subtitle-t, a katalógus-Effectet, valamint a Title-t és az idővonalon lévő Audio Assetet (mindkettő `timelineClip`) lefedte. A Project Object kimaradt: az MG9 auditja szerint nincs köthető, elemet fogadó parancs, ezért V-19-listabővítés, AC-17 menü- és billentyűigazolás kellene hozzá; a [DÖNTÉS 7, t159u] ezt külön tervre (MG10) halasztotta, „csak a tulajdonos kérésére”. A t161u ezt a kérést megadta.

Az MG10 célja: a Project panel három nézetében (List / Icon / Freeform, beleértve a bin-füleket és a lebegő bin-ablakokat) a mutató alatti projektelem (`ProjectItem`) kontextusfüggő húzási célpont legyen, és egy már létező, elemet fogadó parancs (`source.open`) V-19-kötéssel, AC-17 menüvel és billentyűvel fusson. A gesztus nem az egyetlen út (GDR-25): a dupla kattintás és a tétel helyi menüje ma is megvan. Az MG8 [DÖNTÉS 8] (projektet módosító parancsok gesztusra) ebben a tervben külön, név szerint szerepel.

## 2. Hatókör

### 2.1 Benne van ([DÖNTÉS 1–14, t163u])

- Új célpontfajta: `projectItem` `{kind, item}` (elem-azonosító, `ItemId`), a motor ellenőrzi, hogy a tétel a projektben létezik (GDR-24: a Qt csak azonosítót küld).
- A Project panel három nézete, a fő panel (`prefix = "project"`) és a bin-fülek / lebegő ablakok (`prefix = "projectBin.N"`).
- A kötés elsődleges parancsa: `source.open` (Open in Source Monitor) — V-19 `GESTURE_TARGETED_COMMANDS` bővítés, nem `FREE` (a parancs a munkamenet-állapotot állítja, a projektfájlt és az undo-történetet nem).
- AC-17: a Project panel ≡ menüjébe „Open in Source Monitor” tétel (a Media Browser mintájára), a meglévő `Shift+O` (Project hatókör, `CFA4_PANEL`) megtartásával.
- Új **Project** gesztuskontextus (`module_of`: `panel.Project`, `project.*`, `projectBin.*`).
- HUD-hiba, ha a kötés elemet vár, de a mutató alatt nincs érvényes projektelem.
- Dokumentumok (szülőterv 12. fejezet, `qt-parity.md` 6.23, `control-protocol.md` `target` unió, MG10-VALIDÁCIÓ), rakott PR-ok a `cursor/gesture-mg9-f4` tetején, új Gazda-issue a #228 után.

### 2.2 Nincs benne

- **Bin** mint célpont (a bin megnyitása Qt-navigáció, `open_bin`; nincs köthető motorparancs „nyisd meg ezt a bint”).
- Projektet módosító parancsok gesztuskötése: `project.delete`, `project.moveToBin`, `file.newSequence` (`fromItem`), `clip.rename`, `project.renameBin`, `project.matteColor`, `project.setMarks`, `project.freeform.move` / `.stack`, stb. (MG8 [DÖNTÉS 8] / MG9 [DÖNTÉS 9] megtartása — [DÖNTÉS 6, t163u]).
- `sequence.open` V-19-kötése **nem** ([DÖNTÉS 4, t163u]; a szekvencia a Source Monitorban a `source.open`-nel is megnyílik).
- `file.reveal` és `project.select` V-19-kötése.
- Területkijelölés a Project listán (szülőterv 13. fejezet; az MG5 csak a Media Browser nézeteket tette `_AREA_VIEWS`-be). Csak tájékoztatás, nem része az MG10-nek.
- VFX Object, az Effect Controls fejlécén alkalmazott effekt, a Text panel mint célpont, HID++/libratbag, GDR-06 asztali gesztus, GDR-08 parancslánc (13. fejezet, csak tájékoztatás).
- CFA4-VIDEO-EXTERNAL-SOURCES-001 — tilos (a #2088 és a #2089 a régi tároló számai; ebben a tárolóban az F0 a #37, a Gazda-issue a #38, lásd az [előzményjegyzetet](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md)).
- egui-viselkedés mint döntési alap — tilos (R5.7; István 2026-12-05). A kódban előforduló „egui's …” megjegyzések csak történeti elnevezések.

## 3. Audit — forrásokkal (kód olvasása, futtatás nélkül)

Kivonat: `/workspace/mg10-audit-src`, `git archive` az `origin/cursor/gesture-mg9-f4` `68ee2460ffcb9f6301d7eacce938728243233d31` commitjából. A klón (`/workspace/cfa4-editor-gesture`) tiszta, a `cursor/gesture-mg9-f4` ágon áll, a push URL `DISABLED-no-push`.

### 3.1 A Project panel három nézete: rajzolás, találat, azonosítók

| Tétel | Állapot a `68ee2460f`-en | Forrás |
|---|---|---|
| Panel | `objectName = "panel.Project"`; a fő nézet `BinView(..., "project")`; a fülek `project.tabs` | `python/cfa4_qt/panels/project.py` 2161, 2176, 2168 |
| Bin-fül / ablak | `open_bin`: `BinView(..., f"projectBin.{k}", bin_id, …)`; lebegő ablak `projectBin.{k}.window` | uo. 2282–2316, 2297–2299, 2310 |
| List | `ProjectTree` (`QTreeWidget`); a fő panelen `objectName = "project.tree"`, bin-fülön `{prefix}.list` | uo. 445, 1143 |
| Icon | `IconList` (`QListWidget`); `{prefix}.icons` | uo. 513, 1174 |
| Freeform | `FreeformCanvas`; `{prefix}.freeform`, a görgető `{prefix}.freeformScroll` | uo. 704, 1205, 1207 |
| Szerepek | `ITEM_ROLE = UserRole`, `BIN_ROLE = UserRole+1`, `TYPE_ROLE = UserRole+2`, `ROW_ROLE = UserRole+3` | uo. 87–90 |
| List/Icon kitöltés | bin-sor: `BIN_ROLE`; tételsor: `ITEM_ROLE` + `TYPE_ROLE` (és a fa 0. oszlopán) | uo. 1489, 1509–1510, 1557, 1560–1561 |
| Freeform találat | `card_at(pos)`: a kártyákat fordított rajzolási sorrendben járja, `card_rect` tartalmazza-e a pontot; a kártyán `item` van | uo. 788–792 |
| List/Icon találat (mai, gesztus nélkül) | a panel a Qt `itemAt` / kijelölés útján olvassa a szerepeket (pl. 1650–1653, 1794–1800); a `target_at` **még nem** nézi ezeket a nézeteket | uo.; `gesture_hud.py` 279–318 |
| Dupla kattintás (`_open`) | bin → `open_bin` (inPlace / newTab / newWindow); matte → `project.select` + `project.matteColor`; szekvencia (`row.sequence` vagy `type == "sequence"`) → `sequence.open`; egyébként `source.open` | `project.py` 1582–1600 |
| Tétel helyi menü | mindig „Open in Source Monitor” (`source.open {item}`); szekvenciánál „Open in Timeline” (`sequence.open {item}`); ezen kívül rename, newSequenceFromClip, duplicate, reveal, delete, … | uo. 2534–2559, `file.reveal` 2577 |
| Panel ≡ menü | Close/Save/Reveal Project, New Bin, Rename, Delete, nézetek, betűméret, … — **nincs** „Open in Source Monitor” / „Open in Timeline” | uo. 2711–2760. A Media Browser ≡ menüjében van openInSource + `Shift+O` hint: `media_browser.py` 1079 |
| Védett vezérlők | a keresőmező `{prefix}.search` `QLineEdit`, a `_conflicts` ezt (és a görgetősávot, menüt, …) védi | `gesture_hud.py` 159–170; `project.py` 1118 |

A motoroldali sorok (`project.panel`): egy tételsor `item`, `type`, `sequence`, `subclip`, `media`, `file`, `matte`, `hasVideo`, `hasAudio`, … mezőket visel; egy bin-sor csak `bin`, `name`, `depth`, `count`, `open` — nincs `item`. **[FORRÁS]** `apps/cfa4-cli/src/serve_project.rs` 62–106 (`item_row`, `bin_row`).

Az `ItemId` és a `BinId` külön típus, de ugyanabból az `alloc_id()` számlálóból jön (egy projektben a számok nem ütköznek). A célpontot akkor is csak az `ITEM_ROLE` / kártya-`item` adhatja, soha a `BIN_ROLE`. **[FORRÁS]** `crates/project/src/lib.rs` 58–59, 1511, 1587, 1599.

### 3.2 `ProjectItem` fajták (`ItemKind`)

**[FORRÁS]** `crates/project/src/lib.rs` 340–375.

| Fajta | A Project panelen? | Megjegyzés |
|---|---|---|
| `Media` | igen | film / kép / csak hang ikon (`serve_project.rs` 25–29); a Color Matte `matte: true` |
| `Sequence` | igen | `sequence: true`; a dupla kattintás `sequence.open`-t hív |
| `Subclip` | igen | `subclip: true` |
| `AdjustmentLayer` | igen | ikon: `"adjust"` |
| `Volume` | igen (listázott, inspectelhető) | OpenVDB; „never placed on a timeline until … N2” (`lib.rs` 360–364); ikon: `"grid"` |
| `Graphic` | **általában nem** | „Not shown in the Project panel” (`lib.rs` 365–369). Kivétel: `listed()` akkor igaz, ha `source_graphics` tartalmazza az id-t (`crates/engine/src/project_panel.rs` 446–449) |

A `source_view` a Media, Sequence, Subclip ágakon kívül a többi fajtát (`_`, tehát AdjustmentLayer, Volume, és ha mégis listázott Graphic) is SourceView-vá alakítja. **[FORRÁS]** `crates/engine/src/clip_ops.rs` 473–515. Az **idővonalon lévő** graphic klipre az `open_clip` elutasít: „a graphic clip has no source to open” (`source_monitor.rs` 264) — ez nem a Project panel tétele.

### 3.3 Meglévő, projektelemet fogadó parancsok

| Parancs | Mit csinál | Menü / billentyű ma | Projektet módosít? | V-19 ma |
|---|---|---|---|---|
| `source.open` | `item` vagy a Project kijelölés; beállítja `source_item` / `source_playhead`, `Event::OpenSource`. Nincs undo, nincs projektmutáció. `CommandSpec` menü: `[]`. | Tétel helyi menü (2534–2557). Panel ≡ menüben nincs. Billentyű: `Shift+O`, hatókör **Project** (`shortcut_presets.rs` 278, `CFA4_PANEL`). Ugyanez a kötés a Media Browseren `mediaBrowser.openInSource` + `Shift+O` (`shortcut_presets.rs` 374). (A globális `markers.goToOut` is `Shift+O`, üres hatókör, 134. sor — meglévő állapot, lásd 12. fejezet.) | nem (munkamenet) | nem |
| `sequence.open` | kötelező `item`, `project.sequence(id)` kell; `active_sequence`, `open_sequences`, kijelölés törlése, `Event::OpenSequence`. Menü: `[]`. | Csak tétel helyi menü, ha `row.sequence` (2558–2559). Nincs alapértelmezett billentyű, nincs panel- vagy ablakmenü. | nem (munkamenet) | nem |
| `file.reveal` | `query` (nem szerkesztő parancs): útvonalakat ad, a frontend tárja fel. | Tétel helyi menü, ha `row.file` (2577). `CommandSpec` menü: `[]`, nincs billentyű (`project_tools.rs` 159). | nem (lekérdezés) | nem |
| `project.select` | munkamenet-kijelölés | nincs önálló menüje/billentyűje a gesztus szempontjából | nem | nem |
| `project.delete` | törlés; `Backspace`/`Delete`, hatókör Project (`commands.rs` 3838; `shortcut_presets.rs` 276) | igen (panel menü 2741, helyi menü) | **igen** | nem, és nem is lesz ([DÖNTÉS 6, t163u]) |
| `project.moveToBin`, `file.newSequence {fromItem}`, `clip.rename`, `project.matteColor`, `project.setMarks`, … | áthelyezés, új szekvencia, átnevezés, matte-szín, In/Out a hover-scrubon (`hover_mark`, 2241–2256) | helyi / panel menü, párbeszéd | **igen** | nem, és nem is lesz ([DÖNTÉS 6, t163u]) |
| `mediaBrowser.openInSource` | ha az útvonal nincs a projektben, **importál**, majd `source.open` | panel menü + `Shift+O` (Media Browser). Már V-19 targeted, noha importálhat. | import esetén igen | igen (targeted) |
| `clip.revealInProject` / `sequence.revealInProject` | fordított irány (idővonal → projekt) | nem ide tartozó | nem | nem |
| `window.panel.Project` | a panel megnyitása, nem a tételé | `window.*` névtér | nem | igen (névtér) |

**[FORRÁS]** `source.open`: `crates/engine/src/commands.rs` 2977–2988. `sequence.open`: uo. 2384–2393. `project.select` / `project.delete`: 3833, 3838.

### 3.4 AC-17 (minden pontos V-19-azonosító: menü **és** billentyű)

A `python/tests/test_qt_gesture_ac17.py` a V-19 listát (43–57. sor, 8 targeted + 5 free, `source.open` nélkül) végigjárja. Kivétel: `mediaBrowser.select` (nincs menü, nincs billentyű, 58, 294–298). A `mediaBrowser.openInSource` ki van véve a ablakmenü-`reached` szótárból (271–272), és külön állítás rögzíti: „keeps its Media Browser panel menu item and its Shift+O key” (292–293).

Következmény: ha a `source.open` bekerül a V-19-be, az AC-17 teszt elbukik, hacsak (a) a Project panel ≡ menüjébe bekerül a tétel a `Shift+O` hinttel, és (b) a teszt ugyanúgy kezeli, mint a `mediaBrowser.openInSource`-t (panelmenü + hatókörös billentyű, nem File/Clip ablakmenü). A billentyű **már megvan** (`CFA4_PANEL`, Project). A `sequence.open` V-19-be tételéhez **új** billentyű **és** menü kellene (ma egyik sincs a panelen/ablakon).

### 3.5 V-19 listák, `target_at`, Project kontextus, HUD, priorítás

A V-19 listák **változatlanok** az MG8/MG9 óta (8 targeted + 5 free). **[FORRÁS]** `crates/engine/src/control_surfaces.rs` 248–261.

A `target_at` ma: Media Browser lista/bélyeg; `effects.tree` → `effect` (MG9 F3, Effects kontextus — **megmarad**); `effectControls.lane` → keyframe; idővonal: caption → key → transition → clip. A Project nézetek nincsenek benne. Az `_AREA_VIEWS` csak `mediaBrowser.list` / `mediaBrowser.thumbnails`; a komment kifejezetten mondja: „The VFX catalog, the Effect library and the Project list come later.” **[FORRÁS]** `python/cfa4_qt/gesture_hud.py` 61–63, 279–318.

A `module_of` Timeline / MediaBrowser / Effects / Audio felé old; **nincs Project**. A `project.*` és `projectBin.*` widgetek ma globális kontextusba esnek. A beépített kontextusok listája (2518–2522) öt elemű (Timeline, MediaBrowser, Effects, VFX, Audio). **[FORRÁS]** `crates/engine/src/gesture_ui.rs` 2425–2446, 2518–2522.

A `read_target` elfogadott fajtái: `mediaAsset`, `timelineClip`, `keyframe`, `trackKeyframe`, `transition`, `caption`, `effect`. Egyéb `kind` hiba. A `playhead.set` időt a key/transition/caption/`timelineClip` ad; `effect` és `mediaAsset` esetén a ok: `"Nothing to jump to under the pointer"`. **[FORRÁS]** uo. 3050–3102, 2955–3000. HUD-szövegek: `NO_KEYFRAME`, `NOTHING_TO_JUMP`, `NO_EFFECT`. Project-elemre még nincs szöveg.

Prioritás: a Project panel saját felület, nincs átfedés az idővonallal vagy az Effects fával. A panelen belül csak tételsor / kártya legyen célpont (a bin, az üres terület, a Preview Area `{prefix}.previewArea`, a morzsa és a fejlécek nem).

### 3.6 Összegző táblázat

| Kérdés | Eredmény a `68ee2460f`-en |
|---|---|
| Van-e rajzolt, található projektelem a három nézetben? | igen (szerepek / `card_at`) |
| Van-e `target_at` a Project panelen? | **nincs** |
| Van-e Project gesztuskontextus? | **nincs** (`module_of` nem ismeri) |
| Van-e elemfogadó, nem romboló parancs? | igen: `source.open` (és `sequence.open`) |
| Köthető-e ma gesztusra? | **nem** (nincs a V-19 listán) |
| AC-17 készen áll-e a `source.open`-re? | billentyű igen (`Shift+O` / Project); panel ≡ menü **hiányzik**; ablakmenü nincs (a Media Browser mintája elfogadható) |
| Kell-e V-19-módosítás? | **igen**, pontos azonosító (`source.open`) |
| Köthető-e projektet módosító parancs? | **nem** (MG8 [DÖNTÉS 8]; [DÖNTÉS 6, t163u]) |

### 3.7 `merge-tree` az `origin/main` ellen (csak olvasva)

Közös ős: `5502b5796`. Az `origin/main`-en az ős óta 237 commit. Ütköző fájlok: **32 i18n-katalógus** (`i18n/*.tsv`, egy-egy conflict marker), **nincs** Rust- vagy Python-gesztusfájl-ütközés. Ez a gazda feladata a mainre célzásnál; az MG10 ágai nem rebase-elnek a mainre. (Az MG9 tervezet idején 184 main-commit volt ugyanebből az ősből; a konfliktuskép ugyanaz a 32 katalógus.)

## 4. Műveletek (a szülőterv 12. fejezetének listája szerint)

A 12. fejezet lehetséges műveletei: Preview, Open, Import, … .

- **Preview / Open a Source Monitorban:** a `source.open` pontosan ezt csinálja (a szekvenciát is: a `source_view` Sequence-ága létezik). Ez a gesztus-művelet ([DÖNTÉS 3, t163u]).
- **Open a Timeline-on (csak szekvencia):** a `sequence.open`. A dupla kattintás és a helyi menü ma is ezt hívja. Gesztusra **nem** köthető, nem kerül a V-19-be ([DÖNTÉS 4, t163u]), mert új billentyű és menü kellene, és a `source.open` a szekvenciát is megnyitja a Source-ban.
- **Import:** a tétel már a projektben van; a Media Browser importja (`mediaBrowser.openInSource` / `.import`) nem ide tartozik.
- **Reveal:** `file.reveal` lekérdezés, nem kerül a V-19-be ([DÖNTÉS 6, t163u]).
- **Delete / áthelyezés / új szekvencia / átnevezés / matte-szín:** projektet módosít, tiltva ([DÖNTÉS 6, t163u]).
- **Color Matte:** a dupla kattintás színválasztót nyit (`project.matteColor`); a gesztus ettől elválik, és `source.open`-t futtat (a gesztus nem a színválasztó).

## 5. Motor-, protokoll- és Qt-változások ([DÖNTÉS 1–14, t163u])

### 5.1 Protokoll (`surface.gesture.sample` `target`, additív, `PROTOCOL = 1`)

Új alternatíva: `{kind: "projectItem", item: <u64>}`. Az `item` előjel nélküli egész (ugyanaz a korlát, mint a többi id: a motor ellenőrzi, hogy a tétel létezik). Hiányzó vagy ismeretlen mező, vagy nem létező tétel: hiba, nincs küldés. A Qt időt, útvonalat, típust **nem** küld (GDR-24).

A `playhead.set` egy `projectItem` fölött **nem** kap időt: a meglévő `"Nothing to jump to under the pointer"` ok marad (mint a `mediaAsset` / `effect` esetén).

### 5.2 Motor (L4, `crates/engine`)

- `read_target` / `resolve_target`: a `projectItem` akkor érvényes, ha `s.project.item(ItemId(item))` Some. Bin-azonosító, hiányzó vagy törölt tétel: érvénytelen.
- `target_params`: `(projectItem, source.open)` kitölti az `item` mezőt, ha a kötés nem adta meg. Más V-19-parancshoz a `projectItem` nem tölt paramétert (a `playhead.set` a 5.1 szerint nem kap időt).
- `GESTURE_TARGETED_COMMANDS`: plusz `"source.open"` (a lista 8-ról 9-re nő). A `GESTURE_FREE_COMMANDS` (5) **változatlan**. A `project.delete` és a többi módosító parancs továbbra is a `GESTURE_COMMAND_REFUSAL`-lal utasítandó el.
- HUD: új konstans, angol forrásszöveg `"No project item under the pointer"`; a 34 i18n-katalógusban (`i18n/*.tsv`; az `en-gb` / `en-au` a korábbi MG-k szerinti részleges). A három meglévő HUD-szöveg változatlan.
- Kontextusok: `module_of` + `take_context` alias (`"project"` → `"Project"`) + a profilnézet 6. beépített sora: `{"context": "Project", "panel": "Project", "builtin": true, "mappings": [], "commands": PROJECT_COMMANDS}` ahol `PROJECT_COMMANDS = ["source.open", "window.panel.Project"]`. Az MG9 F3 Effects-fa-kötése (`effects.*` → Effects) **nem** változik.

### 5.3 Qt (`python/cfa4_qt`)

- `target_at`: ha a widget `objectName`je `project.tree`, `{prefix}.list`, `{prefix}.icons` vagy `{prefix}.freeform` (és a `{prefix}.freeformScroll` a vászonra képezendő), a mutató alatti tétel `{"kind": "projectItem", "item": id}`. List/Icon: `itemAt` a nézet koordinátaterében (viewport), csak `ITEM_ROLE` (a fa 0. oszlopa). Freeform: `card_at` a vászon koordinátáiban. Bin-sor, üres terület, Preview Area, morzsa: `None`. A `prefix` lehet `project` vagy `projectBin.N`.
- A bal kattintás, a helyi menü, a húzás az idővonalra, a dupla kattintás **változatlan** (a bal gomb csak próba, a panel megtartja a kattintást — 6.26).
- AC-17: a `fill_panel_menu` kap egy „Open in Source Monitor” tételt (`project.menu.openInSource`), hint `Shift+O`, engedélyezve, ha van kijelölt tétel (a Media Browser `media_browser.py` 1079 mintájára). A `test_qt_gesture_ac17.py` V19 listája bővül, és a `source.open` a `mediaBrowser.openInSource`-hoz hasonlóan a panelmenü + hatókörös billentyű állítással igazolandó, nem az ablakmenü-`reached` szótárból.

### 5.4 Dokumentumok

- A terv a jóváhagyás után a repóba kerül (`docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md`, R1.14a: addig a repón kívül, `/workspace/gesture-rebuild-bundles/`).
- Szülőterv 12. fejezet: a Project Object sora az MG10-re mutat (ma az MG9 [DÖNTÉS 7] halasztását írja).
- `docs/control-protocol.md` 274. sor: a `target` unió plusz `{kind: "projectItem", item}`.
- `docs/qt-parity.md` 6.23: a Project Object felvétele; a VFX Object továbbra is későbbi fázis (⏸). Új 6.33 sor, ha a gazda / a dokumentum-szokás külön sort kér az MG10-re.
- MG10-VALIDÁCIÓ a záró fázisban, a dobozkorlátokkal.

## 6. Fázisok (F0…F3) — rakott PR-ok a `cursor/gesture-mg9-f4` tetején

Alap: `cursor/gesture-mg9-f4` @ `68ee2460f`. Nem rebase, nem fast-forward a mainre, nem `--admin`. Minden kész PR „Ready for review”, a leírásban szerepel, hogy kész; a záró fázis után **új** Gazda-issue ([DÖNTÉS 12, t163u]), a #228-at nem bővítjük.

| Fázis | Ág | Tartalom | Gate |
|---|---|---|---|
| **F0** | `cursor/gesture-mg10-f0` | A jóváhagyott terv beemelése (`docs/plans/…-MG10-TERV.md`), a szülőterv 12. fejezetének Project Object sora, hivatkozások. Nincs motor- vagy Qt-kód. | A dokumentum a lánc tetején van; a tesztkészlet nem romlik. |
| **F1** | `cursor/gesture-mg10-f1` | Motor: `projectItem` célpont, `source.open` a `GESTURE_TARGETED_COMMANDS`-ban, `target_params` / `resolve_target` / HUD + 34 katalógus. AC-17: Project panel ≡ menü + `test_qt_gesture_ac17.py` (a V-19 és az AC-17 egy PR, különben a teszt elbukik). A módosító parancsok továbbra is elutasítva. | Motor- és AC-17-tesztek zöldek (debug). `project.delete` gesztusra továbbra is refusal. |
| **F2** | `cursor/gesture-mg10-f2` | Qt: `target_at` a három nézeten és a `projectBin.N` előtagokon; `module_of` Project kontextus; `PROJECT_COMMANDS`; `test_qt_gesture_mg10.py` (lista / ikon / freeform, bin nem célpont, üres terület HUD, a bal kattintás és a dupla kattintás változatlan). Az MG9 tesztjei zöldek maradnak; az `effects.tree` Effects-kontextusú. | A három nézet id-t küld; a motor kitölti a `source.open` `item` paraméterét; nincs küldés bin / üres terület fölött. |
| **F3** | `cursor/gesture-mg10-f3` | VALIDÁCIÓ, `control-protocol.md`, `qt-parity.md` 6.23 (és ha kell, 6.33), Gazda-issue. | A dokumentumok és a lánc zártak; a gazda a #228 után új issue-ban látja az MG10 PR-okat. |

*Elvetett alternatíva* ([DÖNTÉS 4, t163u]): a `sequence.open` is V-19 lett volna; ehhez az F1-be `GESTURE_TARGETED_COMMANDS` második új id, új billentyű + panelmenü „Open in Timeline” és HUD kellett volna, ha a tétel nem szekvencia.

## 7. Tesztterv (doboz, debug; a korlátok megnevezve)

A dobozon **nincs** fizikai egér, **nincs** `/dev/input`, a teljes `test_qt_gui.py` és a `cargo xtask ci` / release build OOM miatt nem futtatható. Ismert, a témától független bukások: cineform, két Qt-alapvonal. Az MG10 csak debug tesztet ígér, a fázis PR-jain:

- F1: a `projectItem` kitölti a `source.open` `item` mezőjét; hiányzó / bin-szerű / ellenséges célpontnál nincs küldés, a feedback `{status: "noTarget", reason: "No project item under the pointer"}`; a `playhead.set` `projectItem` fölött `NOTHING_TO_JUMP`; a V-19 lista tartalmazza a `source.open`-t, és továbbra is elutasítja a `project.delete` / `project.moveToBin` / `file.newSequence` / `clip.rename` azonosítókat; az AC-17 teszt zöld; a `source.open` után a projekt revíziója / History üres (nincs undo-bejegyzés).
- F2: a három nézet (és egy `projectBin.N` fül) id-t ad; a bin-sor és az üres terület `None`; a keresőmező `_conflicts`; a Timeline / Effects / Media Browser `target_at` útjai változatlanok (MG8/MG9 regresszió); a profilnézetben megjelenik a Project kontextus.
- F3: dokumentum-ellenőrzés, nem új viselkedés.

A fizikai igazolás István gépén van (8. fejezet). A „Mért” oszlopokat ez a terv **nem** tölti ki.

## 8. Fizikai tesztek István gépén (2026-12-24…27, az MG7 P0–P16, az MG8 P-MG8-1…4 és az MG9 P-MG9-1…6 mellett)

**[DÖNTÉS 14, t163u].** A sorok (mindegyik a Project fókuszában, a `source.open` kötéssel egy oldalsó gombos húzásra, a panel saját `Shift+O` ellenőrzésével is):

| Azon | Mi | Elvárt |
|---|---|---|
| P-MG10-1 | List nézet, média-tétel a mutató alatt | a Source Monitor a tételt nyitja; a History üres |
| P-MG10-2 | Icon és Freeform nézet, ugyanaz a tétel | ugyanaz, a kártya / ikon találata egyezik a rajzzal |
| P-MG10-3 | Szekvencia-tétel, `source.open` kötés | a szekvencia a Source Monitorban nyílik (nem a Timeline-on); a dupla kattintás továbbra is a Timeline-t nyitja |
| P-MG10-4 | Bin-sor, üres terület, Preview Area, keresőmező | HUD „No project item under the pointer”, nincs parancs; a keresőmező sajátja marad |
| P-MG10-5 | Bin-fül vagy lebegő bin-ablak (`projectBin.N`) | a tétel ott is célpont; a kontextus Project |
| P-MG10-6 | HiDPI, a panel saját viselkedése (helyi menü, húzás az idővonalra, Color Matte dupla kattintás → színválasztó) | a gesztus nem töri el; a matte gesztusa Source-t nyit, a dupla kattintás továbbra is a színválasztót |

## 9. Kockázatok

- **R1.11:** 2026-12-07 06:31 (Europe/Budapest) olvasó `gh` szerint **101** nyitott PR. Új téma csak akkor, ha a nyitott PR-ok száma 30 alatt van, **vagy** a tulajdonos kifejezetten kéri. A t161u + t162u a kérés; a terv jóváhagyása a harmadik kapu ([DÖNTÉS 13, t163u]).
- Az MG9 lánc (#227–#238, Gazda #228) nincs mainen. Az MG10 erre a fejezetre épül; a mainre célzás és az i18n-ütközés (32 katalógus, 237 main-commit az őstől) a gazdáé.
- A List/Icon `itemAt` koordinátaterét (viewport vs. widget) a megvalósításban a meglévő panelkóddal kell egyeztetni; Hibás tér → elcsúszott találat. A Freeform halmokban a `card_at` fordított rajzolási sorrendje a fölső kártyát adja — ezt kell megtartani.
- A `projectBin.N` előtag kimaradása a `module_of`-ból a füles/lebegő nézeteket globális kontextusban hagyná.
- A `Shift+O` már három helyen szerepel (`markers.goToOut` globális, `source.open` Project, `mediaBrowser.openInSource` Media Browser). Az MG10 új billentyűt **nem** vezet be; a meglévő hatókörös viselkedést nem „javítja”, csak felhasználja. A fókusz alatti feloldás fizikai ellenőrzése a P-MG10-1 része.
- Volume / AdjustmentLayer / Color Matte Source Monitor-képe a dobozon nincs vizuálisan igazolva (12. fejezet).
- Dobozkorlát: nincs evdev, nincs teljes GUI-teszt, nincs release CI.

## 10. PR- és gazdafolyamat (docs/coordination.md, AGENTS.md R1)

- Rakott PR-ok, mindegyik az előző MG10-fázis (az F0 az `cursor/gesture-mg9-f4`) tetején. A szabályzat kötelező ellenőrzései a mainre célzáskor: `cargo-check` és `full-validation-gate`; a láncon belüli PR-oknál a gazda / a szabályzat szerinti kép. Nincs `cfa4-full-validation` címke hozzáadása, nincs `--admin` / bypass, nincs már kinyomott ág rebase-e.
- Kész PR: „Ready for review”, a leírásban szerepel, hogy kész.
- **[DÖNTÉS 12, t163u]:** az F3 után új issue, címe: `Gazda: #N, … (CFA4-CONTROL-SURFACE-GESTURE-001 MG10 F0–F3: Project Object kontextusfüggő húzási célpont)`. A #228 (MG9) nem bővül az MG10 PR-okkal.
- Beolvasztás a mainbe: a gesztus-kivétel szabályai szerint, zöld kötelező ellenőrzésekkel, csak a gazda / a tulajdonos külön engedélye után. Ez a terv **nem** kéri a beolvasztást.

## 11. Döntések — [DÖNTÉS 1–14, t163u] (István elfogadta, 2026-12-07 06:42, Europe/Budapest)

**[DÖNTÉS 1, t163u].** Az MG10 hatóköre a Project panel projektétele (`ProjectItem`) a három nézetben (List, Icon, Freeform), a fő panelen és a `projectBin.N` bin-füleken / lebegő ablakokon. Benne van: Media (hang, kép, film, Color Matte), Sequence, Subclip, AdjustmentLayer, Volume, és a Graphic csak akkor, ha a `listed()` igaz (`source_graphics`). **Kívül:** bin, üres terület, Preview Area, morzsa, fejléc; az idővonal klipjei (azok `timelineClip`); területkijelölés; VFX; alkalmazott effekt. *Elvetett alternatíva:* a bineket is célponttá tenni — ehhez ma nincs köthető motorparancs.

**[DÖNTÉS 2, t163u].** Új célpontfajta: `projectItem` `{kind: "projectItem", item: <u64>}`. A motor akkor fogadja el, ha a tétel a projektben létezik. `PROTOCOL = 1`, additív. A Qt időt vagy típust nem küld. A `playhead.set` ezen a fajtán nem kap időt (`NOTHING_TO_JUMP`). *Elvetett alternatíva:* a `projectObject` elnevezés (a szülőterv szóhasználata); a motor típusa `ProjectItem`, ezért a `projectItem` a döntés.

**[DÖNTÉS 3, t163u].** A köthető parancs a `source.open`. Belekerül a `GESTURE_TARGETED_COMMANDS`-ba (nem a `FREE`-be): munkamenet-állapot, nem projektmódosítás, nem undo. A `target_params` kitölti az `item` mezőt. Ez a Preview / Open a Source Monitorban, szekvenciára is (a `source_view` támogatja). *Elvetett alternatíva:* új, kitalált `project.open` diszpécser, amely a dupla kattintás logikáját másolná (szekvencia → Timeline, matte → színválasztó, bin → navigáció) — GDR-08 (egy gesztus = egy parancs) és plusz AC-17 miatt elvetve.

**[DÖNTÉS 4, t163u].** A `sequence.open` **nem** kerül a V-19-be ebben a tervben. A szekvencia gesztusra a Source Monitorban nyílik; a dupla kattintás és a helyi menü továbbra is a Timeline-t nyitja (GDR-25). *Elvetett alternatíva:* a `sequence.open` is targeted V-19-parancs legyen — ekkor az F1-ben új billentyű, panelmenü-tétel („Open in Timeline”) és HUD kell, ha a tétel nem szekvencia.

**[DÖNTÉS 5, t163u].** AC-17 a `source.open`-re a Media Browser mintájára: a Project panel ≡ menüjébe „Open in Source Monitor” a `Shift+O` hinttel (a billentyű már a `CFA4_PANEL` Project hatókörében van); a `CommandSpec` menüje üresen marad; a `test_qt_gesture_ac17.py` a `mediaBrowser.openInSource` mintájára a panelmenüt és a hatókörös billentyűt igazolja, nem egy File/Clip ablakmenü-tételt. A tétel helyi menüje ma is megvan, és megmarad.

**[DÖNTÉS 6, t163u].** Az MG8 [DÖNTÉS 8] / MG9 [DÖNTÉS 9] **marad**: az MG10 **nem** tesz gesztusra köthetővé projektet módosító parancsot (`project.delete`, `project.moveToBin`, `file.newSequence`, `clip.rename`, `project.renameBin`, `project.matteColor`, `project.setMarks`, Freeform-mozgatás / stack, stb.). A `file.reveal` és a `project.select` sem kerül a V-19-be. A `mediaBrowser.openInSource` már V-19-es, noha importálhat — ez nem minta a Project panel módosító parancsaira, mert a `source.open` nem importál.

**[DÖNTÉS 7, t163u].** Qt-felület: csak a Project panel három nézete (és a `projectBin.N` előtagok). Új **Project** kontextus a `module_of`-ban és a profilnézetben; kínált parancsok: `source.open`, `window.panel.Project`. Az MG9 F3 óta az `effects.tree` Effects-kontextusú panel, ez **megmarad**. Nincs Text panel, nincs más dokk célpontként. *Elvetett alternatíva:* a Project widgetek globális kontextusban maradnak — ekkor a panel-hatókörös kötés nem oldódik a fára/kártyára.

**[DÖNTÉS 8, t163u].** Új HUD-szöveg, ha a kötés elemet vár, de nincs érvényes projektelem a mutató alatt: **„No project item under the pointer”**. A három meglévő szöveg (`No keyframe…`, `Nothing to jump to…`, `No effect…`) változatlan. A 34 i18n-katalógus megkapja a sort.

**[DÖNTÉS 9, t163u].** Prioritás: a Project panel saját felület, nincs ütközés az idővonallal vagy az Effects fával. A panelen belül csak a tételsor / kártya célpont; a bin, az üres terület, a Preview Area, a morzsa és a fejlécek nem.

**[DÖNTÉS 10, t163u].** Nincs új találati küszöb: a panel saját `itemAt` / `card_at` (és a Freeform rajzolási sorrendje) a mérce, ugyanúgy, mint az MG9 [DÖNTÉS 13] a sávtűréseknél.

**[DÖNTÉS 11, t163u].** A munka a `cursor/gesture-mg9-f4` @ `68ee2460f` tetejére rakódik, F0–F3 fázisokban (6. fejezet). Nincs rebase a mainre. A 32 i18n-ütközés a gazdáé.

**[DÖNTÉS 12, t163u].** Az F3 után **új** Gazda-issue a #228 után, csak az MG10 PR-okkal (cím a 10. fejezetben). A #228 nem bővül.

**[DÖNTÉS 13, t163u].** R1.11: 101 nyitott PR (2026-12-07 06:31, Europe/Budapest, olvasó `gh`). A t161u („igen mehet”) + a t162u + a terv **kifejezett** jóváhagyása együtt a tulajdonosi kérés; a javaslatok elfogadása önmagában nem indította volna a megvalósítást; a t163u a terv kifejezett jóváhagyása is, így a kapu teljesül.

**[DÖNTÉS 14, t163u].** A fizikai igazolás István gépén, 2026-12-24…27, az MG7/MG8/MG9 sorok mellett, a 8. fejezet P-MG10-1…6 táblázata szerint. A „Mért” oszlopok üresek maradnak, amíg István nem méri.

## 12. Amit nem ellenőriztem / nem tudok a dobozon

- A Volume, az AdjustmentLayer és a Color Matte **képe** a Source Monitorban (a `source_view` `_` ága létezik; vizuális eredmény nincs). A Color Matte gesztus vs. színválasztó szándék a 4. fejezetben le van írva, fizikai próba a P-MG10-6.
- A List nézet `itemAt` viselkedése behúzott fa-sorokon és nem a 0. oszlopon (a megvalósítás a 0. oszlop `ITEM_ROLE`-ját használja; ez a dobozon nincs egérrel végigkattintva).
- A lebegő bin-ablak (`projectBin.N.window`) eseményei biztosan eljutnak-e a gesztusréteg szűrőjéhez (a kód szerint a `BinView` ugyanaz; fizikai próba: P-MG10-5).
- A `Shift+O` háromszoros előfordulásának (`markers.goToOut` / Project `source.open` / Media Browser) fókusz alatti feloldása a valós ablakban — meglévő állapot, nem MG10-változás, de P-MG10-1-ben ellenőrizendő.
- A nyitott PR-ok száma a 2026-12-07 06:31-es olvasás óta változhatott.
- Az `origin/main` és az MG9-lánc későbbi, ennek az auditnak a `fetch`-e utáni commitjai nincsenek ebben a dokumentumban.

## 13. Ami a szülőtervben az MG10 után még hátravan (csak tájékoztatás; nincs javaslat az indításukra)

Az MG10 a 12. fejezet első kiadásos objektumai közül a **Project Object**et (és vele a Project panel Audio Asset elemét) fedné le. Ezután a gesztusprojektben — döntés és kérés nélkül **nem** indul:

- **VFX Object** — későbbi fázis, az MG8 [DÖNTÉS 2, t155u] szerint a CFA4-VFX-001 VFX-2 csomagja után; addig a VFX-effektek az „Effect” objektumhoz tartoznak. Más munkafolyamat (R1.3).
- **Alkalmazott effekt** az Effect Controls fejlécén — az MG9 [DÖNTÉS 8, t159u] szerint nem célpont; külön döntés kellene, és a köthető parancs ma az `effects.remove` (romboló).
- **Területkijelölés** (szülőterv 13. fejezet, 496–498. sor): a Media Browser nézetek az MG5 óta bent vannak; hátravan a VFX-katalógus, az Effect library és a **Project object list**. Az idővonal területkijelölése csak ütközésvizsgálat után.
- **HID++ / libratbag** — az első kiadásból kizárva (V-08; a szülőterv 25. / 27. fejezete).
- **GDR-06** — globális asztali gesztus nem része az első kiadásnak.
- **GDR-08** — parancslánc nincs az első kiadásban, csak a közös makró-/láncmodell után.
- A **Text panel** mint gesztuscélpont — az MG9 [DÖNTÉS 12] elvetette (csak Qt idővonal + Effects fa).
- **Details** műveletek — az MG8/MG9 szerint nincs külön Details-parancs a gesztusra.
- **Fizikai tesztek** az MG7 P0–P16, MG8 P-MG8-1…4, MG9 P-MG9-1…6 (és elfogadás esetén a P-MG10-1…6) sorokra, 2026-12-24…27, István gépén. A doboz ezeket nem pótolja.

## 14. Források

- Olvasó kivonat: `/workspace/mg10-audit-src` ← `git archive origin/cursor/gesture-mg9-f4` (`68ee2460ffcb9f6301d7eacce938728243233d31`).
- Klón (tiszta, push letiltva): `/workspace/cfa4-editor-gesture`, ág `cursor/gesture-mg9-f4`.
- Fejek a fetch idején (2026-12-07, kb. 06:31, Europe/Budapest): `origin/cursor/gesture-mg9-f4` `68ee2460f`, `origin/main` `8aaf8bb8a`.
- Nyitott MG9 PR-ok: #227, #231, #232, #233, #238; Gazda #228; mind OPEN, nincs merge.
- Nyitott PR-ok száma: 101 (olvasó `gh`, 2026-12-07 06:31, Europe/Budapest).
- `merge-tree` ős: `5502b5796`; 237 commit a mainen; 32 i18n-ütközés.
- Szülőterv: `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`.
- MG9 terv (döntésekkel): `/workspace/gesture-rebuild-bundles/MG9-TERV.md` és a repó `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md`.
- Ez a fájl: `/workspace/gesture-rebuild-bundles/MG10-TERV.md`; jóváhagyva (t163u), a repóbeli másolata `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG10-TERV.md` (F0).
