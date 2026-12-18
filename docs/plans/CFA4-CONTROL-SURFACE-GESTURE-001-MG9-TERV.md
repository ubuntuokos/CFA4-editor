# CFA4-CONTROL-SURFACE-GESTURE-001 — MG9: kontextusfüggő húzás átmenetre (Transition), feliratra (Subtitle), effektre (Effect), címre (Title) és hangklipre (Audio Asset az idővonalon); a Project Object kérdése — tervezési dokumentum (F0)

**Jóváhagyva: István, 2026-12-07 04:36 (t160u, szó szerint: „A tervet jóváhagyom, véglegesítsd”).** Végleges terv. A 17 pontot István korábban elfogadta (t159u, 2026-12-07 04:32, Europe/Budapest, szó szerint: „Javaslataidat elfogadom”); a tételek a helyükön **[DÖNTÉS n, t159u]** döntések. Az AGENTS.md R1.14a szerint a terv változatlan tartalommal a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md` helyre kerül (F0), és onnan a gazda beolvasztásával a `main`-re.
**Alap (csak olvasva):** `origin/main` `e800b425c` (2026-12-06 22:45, Europe/Budapest) és az MG8-lánc feje `origin/cursor/gesture-mg8-f4` `df2280f61` (2026-12-06 20:35, #178; a lánc: #161, #165, #171, #175, #178, Gazda #162, mind NYITOTT, egyik sincs beolvasztva). Minden sorszám, ahol mást nem jelölök, a `df2280f61` állapotra vonatkozik (kinyert másolat: `/workspace/mg9-audit-src`, a klón munkafája érintetlen).
**Dátum:** 2026-12-06 (Europe/Budapest). **Kérés:** István, t157u („Haladj tovább logikusan”); az MG8 [DÖNTÉS 1, t155u] a hat hiányzó húzási célpontot külön tervbe (MG9) sorolta.
**Formai minta:** `MG8-TERV.md`, `MG7-EVDEV-TERV.md`; a repóban `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`, `…-MG8-VALIDACIO.md`.

**Jelölések.** **[FORRÁS]** = repófájl vagy lekérdezés, fájl- és sorszámmal. **[DÖNTÉS n, t159u]** = István elfogadta (t159u, 2026-12-07 04:32, Europe/Budapest, szó szerint: „Javaslataidat elfogadom”); a 11. fejezet 1–17. tétele, a helyén döntéssé cserélve (t141u, t142u, t143u). **[MÉRÉSRE VÁR]** = csak István gépén dönthető el (fizikai tesztek: 2026-12-24…27, t152u). Amit a dobozon nem ellenőriztem, azt nem állítom megoldottnak (12. fejezet).

**Változásnapló.**
- 2026-12-06 — első változat (tervezet). Előző változat nem volt.
- 2026-12-07 04:32 — t159u, szó szerint: „Javaslataidat elfogadom”. A 17 nyitott pont a helyén [DÖNTÉS n, t159u] döntés (mentve előtte: `MG9-TERV.v2-before-dontesek.md`). Technikai tartalom a döntött viselkedésre cserélve, új fejezet a dokumentum végére nem került. A terv jóváhagyása továbbra is nyitott; megvalósítás nem kezdődött.
- 2026-12-07 04:36 — t160u, szó szerint: „A tervet jóváhagyom, véglegesítsd”. A terv jóváhagyva és véglegesítve (mentve előtte: `MG9-TERV.v4-before-jovahagyas.md`); csak az állapotsor, ez a napló és a jóváhagyásra utaló állapotszövegek (6. fejezet bevezetője, 11. fejezet bevezetője, [DÖNTÉS 16, t159u] utolsó mondata) változtak, technikai tartalom nem. Az F0 indul.
- 2026-12-07 — F0 pusholva: `cursor/gesture-mg9-f0` @ `f7c6fe2b9` (alap: `cursor/gesture-mg8-f4` `df2280f61`), PR #227 (Ready for review, `tulajdonosi-commit`), mentve: `mg9-f0.bundle` (verify: okay). Gazda-issue: #228 („Gazda: #227 (… MG9 F0–F4 …)”); a #162 egy hivatkozó megjegyzést kapott ([DÖNTÉS 15, t159u]). Részletrend: a `control-protocol.md` sora az F1-ben változik (nem dokumentálunk még meg nem írt viselkedést); a `qt-parity.md` 6.23 sora az F0-ban az MG9 tervét nevezi meg, a megvalósult állapot az F4-ben.
- 2026-12-07 — F1 pusholva: `cursor/gesture-mg9-f1` @ `fa0f638c5` (alap: F0), PR #231, `mg9-f1.bundle` (verify: okay); a #228 frissítve. Részletrend, ahol a terv hallgat: (1) a klip vagy klipen lévő kulcs fölött az `effects.apply` saját `effect` nélkül az MG5/MG8 viselkedést tartja (a klip kitöltődik, a parancs maga jelzi a hiányt), a „No effect under the pointer” a többi esetre (nincs célpont, ismeretlen effekt, más fajta) szól; (2) az `effect` célpont a motorban `known` mezőt kap (`find_effect`), a Qt nem küldheti; (3) a katalógus minden azonosítója megfelel a `target_id` karakterkészletének (teszt), a katalógus-keresésre cserélés nem kellett (12. fejezet); (4) az en-gb/en-au katalógusba megjegyzéssor került, fordítási sor nem (a két szöveg ott azonos írásmódú, a fájlok fejléce szerint ilyen sor nem kerül beléjük); (5) a tesztek új fájlban (`gesture_ui_mg9_tests.rs`, gyermekmodul), meglévő kód nem költözött.
- 2026-12-07 — F2 pusholva: `cursor/gesture-mg9-f2` @ `0a68b9392` (alap: F1), PR #232, `mg9-f2.bundle` (verify: okay); a #228 frissítve. Részletrend, ahol a terv hallgat: a használhatatlan azonosítójú átmenet- vagy felirat-találat semmit nem nevez meg (nem a mögötte lévő klipet, az MG8 sávkulcs-mintájára); zárolt és kikapcsolt felirat-sávon a blokk célpont marad (a panel találata ezt adja; a lejátszófej mozgatása nem szerkesztés); új i18n-sor nem kellett.
- 2026-12-07 — F3 (`cursor/gesture-mg9-f3`, alap: F2): az `effects.tree` effekt- és átmenetsora `effect` célpont (a sor katalógus-azonosítója, amit a dupla kattintás alkalmaz); preset-, Lumetri-, mappasor és üres hely nem. Hiánypótlás, ahol a terv hallgat: a fa eseményei a nézetablakától (`qt_scrollarea_viewport`) jönnek, ezért a `_widget_name` eddig azt adta, és a motor `global` kontextust oldott fel, vagyis az Effects-kontextusú kötés a fa fölött nem futott volna (a P-MG9-3 előfeltétele, a `qt-parity.md` 6.24 pedig már Effects-kontextust állít). A szűk javítás: a `_panel_widget` pontosan az `effects.tree` nevet is panelnévnek veszi (mint a Media Browser listáját), így a fa fölötti vonás az Effects kontextusban van; a kereső és a többi widget változatlan. Részletrend: a motor által elutasítandó azonosító (üres, 64 bájtnál hosszabb vagy `[A-Za-z0-9_.-]`-n kívüli) semmit nem nevez meg, hogy a press ne bukjon el.
- 2026-12-07 — F3 pusholva: `cursor/gesture-mg9-f3` @ `147a2a5f9` (alap: F2), PR #233, `mg9-f3.bundle` (verify: okay); a #228 frissítve.
- 2026-12-07 — F4 (`cursor/gesture-mg9-f4`, alap: F3): validációs jelentés (`…-MG9-VALIDACIO.md`), `deferred-physical-tests.md` P-MG9-1…6, `qt-parity.md` 6.23 frissítés és új 6.32, `hardware-parity.md` gesztussor és naplósor. Az MG9 kapuja a P-MG9-1…6 méréséig részben teljesül.

---

## 1. Cél, és miért ez a következő lépés

- **Cél:** a szülőterv 12. fejezetének („CONTEXT-AWARE DRAG”) első kiadásos objektumai közül azok, amelyek ma nem célpontjai a gesztusnak, legyenek azok — **a már érvényes V-19 és GDR-13 korlátok között**, projektet módosító új parancs nélkül.
- A szülőterv 12. fejezete nyolc első kiadásos objektumot sorol (`docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md` 463–472. sor: Media Asset, Timeline Clip, Effect, Transition, Title, Subtitle, Audio Asset, Project Object), mellé a Keyframe-et (MG8, kész a láncban) és a VFX Object-et (halasztva, MG8 [DÖNTÉS 2]). **[FORRÁS]**
- Az MG8 [DÖNTÉS 1, t155u] a hat hiányzót külön tervbe tette, és azt írta, hogy mindegyik „V-19-módosítást, AC-17 menüt és billentyűt, valamint öt panel geometriáját kérné”. **Az audit ezt pontosítja** (3. fejezet): a `playhead.*` névtér ma is köthető, ezért a „Preview” (a lejátszófej az objektumra ugrik) **új V-19-azonosító nélkül** megoldható négy objektumra; V-19-módosítás csak a Project Object-hez kellene. Ez az MG8 becslésének javítása, nem a döntés újranyitása (R0.2): a döntés (külön terv) érvényes marad.
- Ami **nem** ez a fázis: gyártói protokoll (HID++, libratbag), globális asztali gesztus (GDR-06), parancslánc (GDR-08), a VFX Object (CFA4-VFX-001 VFX-2 után), bármi, ami más projektet érint (R1.3), a CFA4-VIDEO-EXTERNAL-SOURCES-001 soha (a #2088 és a #2089 a régi tároló számai; ebben a tárolóban az F0 a #37, a Gazda-issue a #38, lásd az [előzményjegyzetet](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md)).

---

## 2. Hatókör

### 2.1 Benne van ([DÖNTÉS 1–13, t159u])

1. **Három új célpontfajta** a `surface.gesture.sample` `target` mezőjében (additív, `PROTOCOL = 1` marad): `transition` (idővonalon álló átmenet), `caption` (felirat-blokk), `effect` (az Effects fa effekt- vagy átmenet-sora). [DÖNTÉS 3, t159u]
2. **Title és Audio Asset az idővonalon: nincs új fajta**, mert mindkettő ma is `timelineClip` (3. fejezet 3.4, 3.6). [DÖNTÉS 2, t159u]
3. **Preview-művelet:** `playhead.set` időparaméter nélkül az objektum idővonal-kezdetét kapja (átmenet, felirat, klip). [DÖNTÉS 4, 5, t159u]
4. **Effect-művelet:** `effects.apply` az `effect` paramétert a célpontból kapja, ha a kötés nem adja meg. [DÖNTÉS 6, t159u]
5. **Qt:** a `target_at` bővítése az idővonal két felületére (átmenet, felirat-sor) és az Effects fára; elsőbbség a panel saját sorrendje szerint. [DÖNTÉS 10, 12, t159u]
6. **HUD-hiba** a hiányzó célpontra, két új szöveggel. [DÖNTÉS 11, t159u]
7. **Biztonság:** nincs projektet módosító új gesztusparancs; a V-19 listák nem változnak. [DÖNTÉS 9, t159u]
8. **Dokumentáció, validáció, fizikai tesztsorok** (R1.15). [DÖNTÉS 17, t159u]

### 2.2 Nincs benne

- **Project Object** (és a Project panel Audio Asset eleme): ma nincs köthető parancs, amely elemet fogad; V-19-módosítás és AC-17 menü + billentyű kellene. Külön terv (MG10) csak István kérésére. [DÖNTÉS 7, t159u]
- A klipen **már alkalmazott effekt** (Effect Controls fejléc) mint célpont. [DÖNTÉS 8, t159u]
- Új V-19-azonosító, új `CommandSpec`, új billentyű vagy menüpont; bármely törlő, módosító, mozgató, hozzáadó parancs gesztushoz (GDR-13, MG8 [DÖNTÉS 8]).
- A Text panel és a Project panel listái, új gesztus-kontextus (`Text`, `Project`). [DÖNTÉS 12, t159u]
- Kijelölés vagy panelnyitás gesztusra a célpont alapján (lánc lenne; 9. fejezet 419. sor: egy gesztus egy parancs).
- VFX Object, egui-változtatás (R5.7; az egui nem alap, a viselkedés forrása a Qt-kód), új crate, profilséma-változás (a célpont futásidejű, nem tárolódik), a Properties panel.

---

## 3. Audit — objektumonként, forrásokkal (kód olvasása, futtatás nélkül)

### 3.0 Közös alap: mit tud ma a célpont-feloldás (MG8 F1–F3)

| Tény | Forrás |
|---|---|
| A Qt `target_at` négy ágból ad célpontot: Media Browser lista/bélyegkép → `mediaAsset`; Effect Controls sáv → `keyframe`; idővonal: sávkulcs → `trackKeyframe`, klip-Volume-kulcs → `keyframe`, különben a klip → `timelineClip` | `python/cfa4_qt/gesture_hud.py` 227–255. sor; `_lane_key` 185., `_timeline_key` 203., `_AREA_VIEWS` 56. sor |
| Más panelen (Effects fa, Project, Text, felirat-sor) a `target_at` `None`-t ad: nincs célpont | ugyanott, a ciklus csak `effectControls.lane` és `timeline.canvas` nevet néz (240–254. sor) |
| A motor négy fajtát fogad (`mediaAsset`, `timelineClip`, `keyframe`, `trackKeyframe`), mást hibával elutasít | `crates/engine/src/gesture_ui.rs` 3022–3063. sor (`read_target`), 3061. sor (hibaüzenet) |
| Ellenséges bemenet (R2.4): `only_target_fields`, `target_id` (≤ 64 bájt, `[A-Za-z0-9_.-]`), `target_index` ≤ 4096, `target_time` < 2^62 | `gesture_ui.rs` 2958–2961., 3066–3092. sor |
| A motor a minta beérkezésekor feloldja az időt a projektből: `resolve_target` → `keyframe_time` / `track_keyframe_time`; más fajtánál nem csinál semmit (`_ => return target`) | `gesture_ui.rs` 554. sor (hívás), 3097–3135. sor |
| `target_params`: `playhead.set` időparaméter nélkül **csak** `keyframe`/`trackKeyframe` `at`-ját fogadja, **minden mást `Err(NO_KEYFRAME)`-mel** (nincs `surfaceAction`, HUD-hiba) — ez a `timelineClip`-re és a `mediaAsset`-re is igaz | `gesture_ui.rs` 2972–2987. sor; teszt: `a_missing_keyframe_dispatches_nothing` 5413. sor, a klip-eset 5422. sor |
| Kitöltési párok ma: `mediaAsset` → `path`/`paths`; `timelineClip`/`keyframe` → `clips`/`clip` (`effects.apply`/`remove`) és `clip` (`playhead.next/prevKeyframe`) | `gesture_ui.rs` 2988–2999. sor |
| A hiányzó célpont jelzése: `no_target` → `feedback.status = "noTarget"`, `hud_error`; a HUD-kapcsoló (`hud.error`) szerint látszik | `gesture_ui.rs` 3017–3020., 1624–1627., 1639–1641., 2578–2580. sor |
| Az evdev-út a Qt-másolat célpontját veszi át, a célpont általános `Value` | `gesture_ui.rs` 554. sor; teszt `an_evdev_press_takes_the_target_of_its_qt_copy` 5544. sor |
| Gesztusban köthető: `playback.*`, `playhead.*`, `window.*` névtér + pontos azonosítók: célzott 8 (`mediaBrowser.navigate/select/openInSource/favorite`, `view.zoomIn/zoomOut/zoomToSequence`, `audio.toggleScrubbing`), szabad 5 (`mediaBrowser.import`, `effects.apply`, `effects.remove`, `timeline.toggleMuteTargetedAudio`, `timeline.toggleSoloTargetedAudio`) | `crates/engine/src/control_surfaces.rs` 248–277. sor |
| A felkínált parancslisták már tartalmazzák, amit az MG9 használna: `TIMELINE_COMMANDS` (`playhead.set`, `playhead.nextKeyframe`, `playhead.prevKeyframe`), `EFFECTS_COMMANDS` (`effects.apply`, `effects.remove`, `window.panel.Effects`, `window.panel.EffectControls`, `playhead.set`, …) | `gesture_ui.rs` 2276–2301. sor |
| Kontextus: `module_of` csak a Timeline, MediaBrowser, Effects (`panel.Effects`, `panel.EffectControls`, `effects.*`, `effectControls.*`) és Audio widgetekhez ad kontextust; minden más nem üres widgetnév `global` | `gesture_ui.rs` 2425–2447., 2449–2463. sor |
| A profilnézet öt beépített kontextust ad (Timeline, MediaBrowser, Effects, VFX, Audio) | `gesture_ui.rs` 2518–2524. sor |
| `playhead.set` a képkockára igazít, és ha a „kijelölés követi a lejátszófejet” beállítás be van kapcsolva, a kijelölést is átállítja (ez munkamenet-állapot, nem projekt) | `crates/engine/src/lib.rs` 1266–1274. sor |
| A `CommandSpec`-ben nincs destruktív jelölő | `crates/engine/src/commands.rs` 23–36. sor |

### 3.1 Transition (átmenet)

| Kérdés | Lelet | Forrás |
|---|---|---|
| Létezik a motormodellben? | **Igen.** `Transition { id, effect, start, duration, from, to, align, reverse, … }` a sáv `transitions` listájában; az `start` idővonal-idő | `crates/project/src/lib.rs` 820–836. sor |
| A Qt GUI rajzolja? | **Igen**, az idővonalon: a sor alsó részén sraffozott sáv, `TRANSITION_TOP = 17` px a klipnév-sáv alatt | `python/cfa4_qt/panels/timeline.py` 97., 810–813., 1050. sor |
| Az adatot kapja a Qt? | **Igen**: a `sequence.inspect` sávonként `transitions` listát ad `id`, `start`, `duration`, `from`, `to` mezőkkel | `crates/engine/src/commands.rs` 5499. sor |
| Találatvizsgálat | `Timeline.transition_hit(pos)` → (sor, átmenet, szél `in`/`out`/`""`); csak a sor alsó részén (`y > top + 17`), x az átmenet-téglalapon belül; a szélzóna 7 px (rövidnél harmad) | `timeline.py` 815–831. sor, 98. sor |
| A panel saját elsőbbsége | lane-kulcs → Volume-kulcs → **átmenet** → klip (`transition_hit` a klipek előtt) | `timeline.py` 2415–2426. sor |
| Mit fed le a mai `target_at`? | Az átmenet fölött a `hit(pos)` **az alatta lévő klipet** adja → ma `timelineClip` | `gesture_hud.py` 249–253. sor, `timeline.py` 791–806. sor |
| Köthető, nem módosító művelet | `playhead.set` az átmenet kezdetével (`Transition.start`). A motor a `transitions.inspect`-et (lekérdezés) is ismeri, de ez nem a `playback/playhead/window` névtérben van és nem V-19-azonosító, így gesztushoz nem köthető | `commands.rs` 3516. sor; `control_surfaces.rs` 248–277. sor |
| Az átmenetet módosító parancsok | `sequence.setTransition`, `sequence.removeTransition`, `sequence.apply*Transition`: nem köthetők, és az MG9 sem teszi köthetővé | `commands.rs` 2481–2507., 5185. sor |
| Elsőbbség a klip/kulcs ellen | A kulcs (sáv- és Volume-kulcs) megelőzi az átmenetet, az átmenet a klipet (a panel sorrendje); a klipnév-sáv (a sor felső 17 px-e) továbbra is a klip | `timeline.py` 2415–2426. sor |
| HUD-hiba | az átmenet közben törlődött / nincs → `at = null` → nincs `surfaceAction`; új szöveg (11. fejezet) | MG8 mintája: `gesture_ui.rs` 3017–3020. sor |
| Katalógusbeli átmenet (Effects fa) | külön eset: lásd 3.4 (Effect) |  |

### 3.2 Subtitle (felirat)

| Kérdés | Lelet | Forrás |
|---|---|---|
| Létezik a motormodellben? | **Igen.** `CaptionTrack { id, name, format, …, captions }`, `Caption { id: ClipId, start, duration, text, speaker, … }`; `Sequence::find_caption(ClipId)` | `crates/project/src/caption.rs` 118–162. sor; `crates/project/src/lib.rs` 1174. sor |
| A Qt GUI rajzolja? | **Igen**: felirat-sorok a vonalzó és a videosávok között (`CAPTION_ROW_H = 28`), lila blokkok | `timeline.py` 89–95., 1468–1519., 1566. sor |
| Az adatot kapja a Qt? | **Igen**: `captionTracks` → `captions: [{id, start, end, text}]` | `crates/engine/src/commands.rs` 5562–5578. sor |
| Találatvizsgálat | `Timeline.caption_at(pos)` → (sor, sáv, felirat, `in`/`out`/`move`); csak a felirat-sorokban (`RULER_H ≤ y < tracks_top`) | `timeline.py` 1521–1538. sor, 2930–2935. sor |
| Átfedés a klipekkel? | **Nincs**: `row_at` a vonalzó és a felirat-sorok alatt `None`-t ad, így a `hit`, `lane_key_at`, `volume_key_at` (mind `row_at`-tal kezdődik) a felirat-sorokban nem talál | `timeline.py` 776–784., 791., 1955–1958., 2160–2162. sor |
| Mit fed le a mai `target_at`? | Semmit: a felirat fölött `None` (nincs célpont) | `gesture_hud.py` 249–254. sor |
| Köthető, nem módosító művelet | `playhead.set` a felirat kezdetével (`Caption.start`). A motor `captions.goTo` (lejátszófej + kijelölés), `captions.next/previous` parancsa nem a köthető névtérben van; az MG9 nem teszi köthetővé | `crates/engine/src/captions.rs` 1125–1134. sor |
| Módosító parancsok | `captions.setText/trim/move/delete/split/merge/…`: nem köthetők | `captions.rs` 966–1104. sor |
| Egyéb felület | Text panel Captions fül: `text.captions.list` (`QTableWidget`, `ID_ROLE` = felirat-azonosító); a widgetnév nem ad kontextust → `global` | `python/cfa4_qt/panels/text.py` 325., 467. sor; `gesture_ui.rs` 2425–2463. sor |
| Elsőbbség | nincs ütközés (külön sávterület); a felirat-sor a panelben dupla kattintásra `captions.goTo` + Text panel (a panel saját viselkedése, változatlan marad) | `timeline.py` 2930–2935. sor |
| HUD-hiba | a felirat közben törlődött / nincs → `at = null` → nincs `surfaceAction` | lásd 3.1 |

### 3.3 Title (cím)

| Kérdés | Lelet | Forrás |
|---|---|---|
| Létezik önálló típusként? | **Nem.** A „cím” grafikus klip: `ItemKind::Graphic` forrás, a klipen `TrackItem.graphic: Option<Box<GraphicMeta>>`; a szöveg- és alakzatrétegek a klip effektpéldányai. „Not shown in the Project panel” | `crates/project/src/lib.rs` 364–372., 677. sor; `graphic_design.rs` 392. sor |
| A Qt GUI-ban? | Az idővonalon **közönséges klip** (`clip_rect`), külön jelölő nélkül: a `sequence.inspect` klipsora nem hordoz `graphic` mezőt. A Text panel Graphics fülén lista (`text.graphics.list`, sor = (klip, réteg)) | `commands.rs` 5482–5497. sor; `text.py` 620., 663. sor |
| Mit fed le a mai `target_at`? | `timelineClip` (a klip azonosítójával) | `gesture_hud.py` 249–253. sor |
| Köthető, nem módosító, címspecifikus művelet | **Nincs.** A `graphics.*` parancsok nem a köthető körben vannak; a `window.panel.EssentialGraphics` célpont nélkül is köthető („Open”) | `control_surfaces.rs` 248–277. sor; `window_menu.py` 63. sor |
| Következtetés | A cím célpontja a `timelineClip`; külön fajta nincs. A „Preview” a [DÖNTÉS 5, t159u] szerint a klip elejére ugrik | |

### 3.4 Effect (effekt)

Két objektum fér a szó alá; az audit külön kezeli.

| Kérdés | **A) katalóg-effekt** (Effects fa) | **B) klipen alkalmazott effekt** (Effect Controls) |
|---|---|---|
| Létezik a motormodellben? | Igen: `effect_defs()` / `find_effect(id)`; az átmenetek is itt vannak (`def.kind` = `VideoTransition`/`AudioTransition`) | Igen: `TrackItem.effects: Vec<EffectInstance>` |
| Forrás | `crates/project/src/effect.rs` 1013–1020. sor; `commands.rs` 327–342., 3424–3428. sor | `crates/project/src/lib.rs` 639. sor |
| A Qt GUI-ban | `effects.tree` (`EffectTree(QTreeWidget)`); sor: `ROLE_ID` = azonosító, `ROLE_KIND` = `effect`/`transition`/`preset`/`lumetri`/`folder`; kettős kattintás = `effects.apply {"effect": id}` | `EffectHeader` (`LinedRow`) soronként: `clip`, `index`, `effect_id`; név `effectControls.<index>` |
| Forrás | `python/cfa4_qt/panels/effects.py` 40–41., 108., 187–200., 441–450. sor | `python/cfa4_qt/panels/effect_controls.py` 225–245., 2085–2110. sor |
| Találatvizsgálat | `tree.itemAt(pos)` (a Qt saját fája); a widget-láncban `effects.tree` | a widget-lánc `EffectHeader` példánya (nincs külön találati függvény) |
| Mit fed le a mai `target_at`? | Semmit (`None`) | Semmit; az Effect Controls sávon csak a kulcs (MG8) |
| Köthető művelet | `effects.apply` (V-19 szabad, 5-ből az egyik); ma az `effect` paramétert a kötésnek kell adnia, a gesztus csak a `clips`-et tölti | `effects.remove {clip, index}` — **törlés** (V-19 szabad, visszavonható); belső (intrinsic) effektet a motor elutasít |
| Forrás | `control_surfaces.rs` 260. sor; `commands.rs` 3418–3440. sor | `control_surfaces.rs` 260. sor; `commands.rs` 3478–3500. sor (a 3493. sorban az intrinsic elutasítás) |
| Nem módosító köthető művelet | **Nincs** (az `effects.apply` módosít, de V-19 szabad); `window.panel.Effects/EffectControls` célpont nélkül megy | **Nincs** — az egyetlen illő parancs a törlés |
| Megjegyzés | az `effects.apply` átmenetnél a `clip` (egyes szám) vagy a kijelölés szerint dolgozik, a `clips` listát nem olvassa: ezért a katalógus-átmenet „a kijelölt klipek szélére” kerül; ez ma is így van | |
| Megjegyzés forrás | `crates/engine/src/sequence_extras.rs` 145–170. sor; `commands.rs` 344–349., 5359–5369. sor | |
| Presetek / Lumetri / mappa sor | az `effects.tree` `preset`, `lumetri`, `folder` sorainak parancsa (`presets.apply`, `lumetri.applyPreset`) **nem köthető** (nem a névtérben, nem V-19) → nem célpont | `effects.py` 441–450. sor |

### 3.5 Project Object (projektelem)

| Kérdés | Lelet | Forrás |
|---|---|---|
| Létezik? | **Igen**: `ProjectItem { id, name, kind, … }`, `Bin`; a Project panel három nézete | `crates/project/src/lib.rs` 375., 480. sor |
| Qt GUI | lista: `ProjectTree(QTreeWidget)` (`project.tree`, `ITEM_ROLE`, `BIN_ROLE`, `TYPE_ROLE`); ikon: `IconList` (`<prefix>.icons`); szabad elrendezés: `FreeformCanvas` saját találatvizsgálattal (`card_at`); a lapozott kosarak más előtagot kapnak (`<prefix>.list`) | `python/cfa4_qt/panels/project.py` 87–90., 445., 704., 788., 1143., 1174., 1205. sor |
| Mit fed le a mai `target_at`? | Semmit; a widgetnév nem ad kontextust (`global`) | `gesture_ui.rs` 2425–2463. sor |
| Köthető, elemet fogadó parancs | **Nincs.** A `source.open {item}` (Open in Source Monitor) és a `project.select {items}` nem a köthető névtérben és nem V-19; a `source.open`-nek nincs menüpontja és billentyűje (a Qt a dupla kattintásra és helyi menüre köti) | `commands.rs` (`source.open`, `project.select`); `control_surfaces.rs` 248–277. sor; `project.py` 1600., 2557. sor |
| Következtetés | Célpont hozzáadása **művelet nélkül** értelmetlen; a művelethez V-19-módosítás (pontos azonosító) és AC-17 (menüpont **és** billentyű) kellene. A [DÖNTÉS 7, t159u] szerint nem az MG9-ben; külön terv (MG10) csak István kérésére |

### 3.6 Audio Asset az idővonalon

| Kérdés | Lelet | Forrás |
|---|---|---|
| Létezik? | **Igen**: hangklip = `TrackItem` hangsávon; a hangfájl a Project panelen `MediaKind::AudioOnly` → „Audio” | `crates/project/src/lib.rs` 456. sor, 618. sor; `Track.kind` 858. sor |
| Qt GUI | az idővonalon ugyanaz a vászon és `clip_rect`, a sor `kind == "audio"`; a hangot a Volume-vonal és -kulcsok jelzik | `timeline.py` 786–789., 1955–1958. sor |
| Mit fed le a mai `target_at`? | `timelineClip` (a Volume-kulcs fölött `keyframe`, MG8) | `gesture_hud.py` 215–253. sor |
| Köthető, hangspecifikus művelet, amely célpontot kapna | **Nincs.** `timeline.toggleMuteTargetedAudio` / `…SoloTargetedAudio` paramétertelen, a *megcélzott sávokon* dolgozik; `audio.toggleScrubbing` globális; a mixer-panelek célpont nélkül nyílnak | `crates/engine/src/keyboard.rs` 757–760. sor; `gesture_ui.rs` 2292–2301. sor |
| A sor/sáv fajtáját a motor tudja | `q.find_item(c)` → sáv → `kind` (a `apply_to_selection` is így szűr) | `crates/engine/src/sequence_extras.rs` 147. sor |
| Következtetés | A hangklip célpontja a `timelineClip`; hangspecifikus új fajta nem hozna új köthető műveletet. A „Preview” a [DÖNTÉS 5, t159u] szerint a klip elejére ugrik. A Project panel hangeleme a Project Object esete (3.5) | |

### 3.7 Összegző táblázat

| Objektum | Létezik a motorban | Qt-felület | Ma célpont | Köthető nem módosító művelet | MG9-döntés |
|---|---|---|---|---|---|
| Transition (idővonal) | ✅ `Transition` | `timeline.canvas` `transition_hit` | ❌ (alatta a klip) | `playhead.set` az átmenet kezdetére | új `transition` fajta |
| Subtitle | ✅ `Caption` | `timeline.canvas` felirat-sorok `caption_at` | ❌ | `playhead.set` a felirat kezdetére | új `caption` fajta |
| Effect (katalógus) | ✅ `EffectDef` | `effects.tree` | ❌ | (nincs; `effects.apply` V-19 szabad) | új `effect` fajta → `effects.apply` `effect` |
| Effect (alkalmazott) | ✅ `EffectInstance` | Effect Controls `EffectHeader` | ❌ | (nincs; csak `effects.remove`) | **nem az MG9-ben** ([DÖNTÉS 8, t159u]) |
| Title | ✅ grafikus klip (nem önálló típus) | idővonal klip | ✅ `timelineClip` | `playhead.set` a klip elejére | nincs új fajta |
| Audio Asset (idővonal) | ✅ hangsávi klip | idővonal klip | ✅ `timelineClip` | `playhead.set` a klip elejére | nincs új fajta |
| Project Object | ✅ `ProjectItem` | Project panel 3 nézet | ❌ | **nincs** köthető elemfogadó parancs | **nem az MG9-ben**; MG10 István kérésére ([DÖNTÉS 7, t159u]) |
| VFX Object | ❌ nincs a kódban | — | — | — | halasztva (CFA4-VFX-001 VFX-2, MG8 [DÖNTÉS 2]) |

---

## 4. Objektumonkénti műveletek (a 12. fejezet műveletlistája szerint)

| Művelet (12. fejezet) | Transition | Subtitle | Effect (katalógus) | Title / Audio klip | Parancs | V-19 helyzet |
|---|---|---|---|---|---|---|
| **Preview** | a lejátszófej az átmenet kezdetére ugrik | a felirat kezdetére | – | a klip elejére | `playhead.set {"time"}`, a `time`-ot a motor tölti | `playhead.*` névtér: **köthető ma is** |
| **Open** | célpont nélkül: `window.panel.EffectControls` | célpont nélkül: `window.panel.Text` | célpont nélkül: `window.panel.Effects` | célpont nélkül: `window.panel.EssentialGraphics` / `AudioClipMixer` | meglévő `window.panel.*` | köthető ma is; a célpont nem számít |
| **Import** | – | – | – | – | – | nem értelmezhető |
| **Favorite** | – | – | – | – | – | nem értelmezhető |
| **Details** | nincs külön művelet | nincs | nincs | nincs | – | MG8 [DÖNTÉS 6] mintájára az MG9-ben nincs Details |
| **Context-specific** | – | – | **`effects.apply`: az effekt a kijelölt klipekre** | – | meglévő `effects.apply` | V-19 szabad (módosít, visszavonható): **már ma köthető**, a gesztus csak az `effect` paramétert tölti |
| *(destruktív / módosító)* | `sequence.setTransition/removeTransition` | `captions.*` szerkesztők | – | `graphics.*`, `effects.remove` | – | **nem köthető**; az MG9 nem teszi azzá |

**Megőrzött viselkedés:** a `keyframe`/`trackKeyframe` célpont elsőbbsége és a klip-célpont az MG8-ban rögzített marad ([DÖNTÉS 5, t155u]); az átmenet a kulcs mögé, a klip elé kerül.
**Ha nincs célpont:** a motor nem küld `surfaceAction`-t, a HUD hibát jelez (5.2 és [DÖNTÉS 11, t159u]).

---

## 5. Motor-, protokoll- és Qt-változások ([DÖNTÉS 1–13, t159u])

### 5.1 Protokoll (`surface.gesture.sample` `target`, additív, `PROTOCOL = 1`)

A célpont alakjai ([DÖNTÉS 3, t159u]):
- `{"kind":"transition","transition":u64}`
- `{"kind":"caption","caption":u64}`
- `{"kind":"effect","effect":str}` (a katalógus azonosítója; csak az Effects fa `effect` és `transition` sora)
A `timelineClip` alakja nem változik. A Qt **csak azonosítót küld**; az idő a motoré (GDR-24). Ellenséges bemenet (R2.4), az MG8 mintájára: `only_target_fields` (ismeretlen mező hiba), azonosítók `as_u64`, `effect` legfeljebb 64 bájt és karakterkészlet-ellenőrzés (a katalógus-azonosítók karakterkészletét F1-ben ellenőrizni kell, lásd 12. fejezet), vezérlőkarakter hiba.

### 5.2 Motor (L4, `crates/engine`)

1. `read_target`: három új ág; a hibaüzenet felsorolja az összes fajtát.
2. `resolve_target`: új ágak, amelyek `at`-ot (idővonal-idő) számolnak a projektből:
   - `transition` → a sáv `transitions` listájából az azonosító szerint (`all_tracks().find_map`, a `commands.rs` 5191., 5314. sor mintájára) → `Transition.start`;
   - `caption` → `Sequence::find_caption` → `Caption.start`;
   - `timelineClip` → `find_item` → `TrackItem.start` ([DÖNTÉS 5, t159u]);
   - `effect` → `find_effect(id)`; ha nincs, a célpont „üres”.
   Ha az objektum nincs meg, `at = null` (MG8 [DÖNTÉS 9] mintája).
3. `target_params`: `playhead.set` időparaméter nélkül a `transition`/`caption`/`timelineClip` `at`-ját is elfogadja (ma csak a két kulcsfajtáét); `("effect", "effects.apply")` → `effect` (csak a hiányzót tölti, a kötés paramétere nyer).
4. `no_target`: két új szöveg ([DÖNTÉS 11, t159u]); az MG8 `NO_KEYFRAME` a kulcs-esetekre marad.
5. **Nem változik:** `control_surfaces.rs` (V-19 listák, `gesture_command_allowed`), a felkínált parancslisták (`TIMELINE_COMMANDS`, `EFFECTS_COMMANDS` már tartalmazza a `playhead.set`-et és az `effects.apply`-t), a parancsjegyzék (nincs új `CommandSpec`).
6. A `gesture_ui.rs` már 5580 soros; az új kód elhelyezése (ugyanabban a fájlban vagy új modulban) az F1 kivitelezői döntése, meglévő kód átmozgatása nélkül (R1.6).

### 5.3 Qt (`python/cfa4_qt`)

1. `gesture_hud.target_at` bővítése, a panel saját sorrendjét követve ([DÖNTÉS 10, t159u]):
   - `timeline.canvas`: felirat-sor → `caption_at(pos)` → `caption`; különben: sávkulcs → Volume-kulcs (MG8) → **`transition_hit(pos)` → `transition`** → klip (`timelineClip`);
   - az `effects.tree` láncban: `tree.itemAt(pos)`, `ROLE_KIND` ∈ {`effect`, `transition`} → `effect` a `ROLE_ID`-ból; `preset`, `lumetri`, `folder` → nincs célpont.
2. A találati tűrés a paneleké (átmenet-szélzóna 7 px; felirat-blokk a téglalapja; fa-sor a Qt saját sora); új küszöb nincs ([DÖNTÉS 13, t159u]). HiDPI alatt [MÉRÉSRE VÁR].
3. Új felirat csak a két HUD-hibához kell, angolul, mind a 34 `i18n/*.tsv` katalógusban saját sorral (R1.10, R5.8), a magyar ugyanabban a commitban; az en-gb/en-au részleges marad, mint az MG8-ban.
4. Nem változik: a panelek bal-gombos viselkedése (átmenet húzása/szélezése/dupla kattintás, felirat húzása/vágása/dupla kattintás, az Effects fa húzás-ejtése és dupla kattintása), a §2.10 eltérés szabályai (MG0 12.3).
5. Az `_conflicts` védett widgetei (szövegmezők, görgetősáv, menü) változatlanok; az Effects fa a védett listán nincs, ezért a vonás ott elindulhat (ahogy a Media Browser listán).

### 5.4 Dokumentumok

- `docs/control-protocol.md`: a `target` hét alakja (az implementált állapotra, F1-ben).
- `docs/qt-parity.md` 6.23 és új sor (6.32) a megvalósult állapotra; `docs/hardware-parity.md` az MG8 F4 mintájára, ha a gesztussor érintett.
- A szülőterv 12. fejezetéhez additív pontosító mondat az MG8 mintájára.
- `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md` (jóváhagyott terv, változatlanul, R1.14a), `…-MG9-VALIDACIO.md` (F4), `docs/development/deferred-physical-tests.md` P-MG9 sorok (R1.15).

---

## 6. Fázisok (F0…F4) — rakott PR-ok a `cursor/gesture-mg8-f4` tetején

A fázisok a t147u szerint folyamatosan haladnak, csak döntésnél, fizikai tesztnél vagy dobozkorlátnál állnak meg. A terv jóváhagyva (t160u). Egy PR = egy téma (R1.6). Minden teszt a dobozon szintetikus, debug profilban.

| Fázis | Ág (alap) | Tartalom | Átvételi feltétel |
|---|---|---|---|
| **F0** | `cursor/gesture-mg9-f0` (`cursor/gesture-mg8-f4` `df2280f61`, #178) | a jóváhagyott terv változatlanul a `docs/plans/…-MG9-TERV.md` helyre (R1.14a); a szülőterv 12. fejezetének pontosító mondata; `qt-parity.md` 6.23 frissítés | a [DÖNTÉS] tételek a helyükön; a terv jóváhagyva |
| **F1** | `…-mg9-f1` (F0) | **Motor:** `read_target` három új fajta; `resolve_target` (`transition`, `caption`, `timelineClip`, `effect`); `target_params` (`playhead.set` általánosítása, `effects.apply` ← `effect`); két új HUD-hibaszöveg 34 katalógusban; `control-protocol.md` | lásd 7. fejezet, F1 sor; V-19 listák változatlanok |
| **F2** | `…-mg9-f2` (F1) | **Qt, idővonal:** `target_at` felirat-sor és átmenet, elsőbbség (kulcs → átmenet → klip); új `python/tests/test_qt_gesture_mg9.py` (idővonal-esetek) | a panel saját egérviselkedése nem változik (`test_qt_gesture_mg6.py`, `_mg8.py` zöld) |
| **F3** | `…-mg9-f3` (F2) | **Qt, Effects fa:** `target_at` az `effects.tree`-ben (`effect`, `transition` sor; `preset`/`lumetri`/`folder` nem); a teszt bővítése | az Effects fa húzás-ejtése és dupla kattintása változatlan |
| **F4** | `…-mg9-f4` (F3) | validációs jelentés (`…-MG9-VALIDACIO.md`), `deferred-physical-tests.md` P-MG9 sorok, `qt-parity.md` új sor, a terv naplósora | minden állítás teszttel vagy kódhellyel; a ki nem futtatottak listája |

A Project Object nem kerül az MG9-be ([DÖNTÉS 7, t159u]). *Elvetett alternatíva:* egy hatodik, V-19-es fázis (F5) `projectItem` célponttal, `source.open` V-19-bővítéssel, menüponttal és billentyűvel, külön jóváhagyással.

---

## 7. Tesztterv (doboz, debug; a korlátok megnevezve)

**Doboz-korlátok (rögzítve):** a release build és a teljes `cargo xtask ci` memóriából kifut; nincs `/dev/input`, `udevadm`, valódi egér, KDE-ülés, HiDPI-kijelző; a teljes `python/tests/test_qt_gui.py` sorozatot nem futtatjuk (hosszú futás, memória), csak fájlonként, offscreen, `-k gesture` vagy a saját fájlban. Ismert bukások (nem gesztus-kód): `export_tests::cineform_presets_export_and_read_back`; a két Qt-alapvonal (`test_hungarian_catalog_covers_the_qt_gui`, `test_window_menu_lists_every_egui_panel_with_its_shortcut`).

| Fázis | Teszt (tervezett neve; a nevek a kivitelezéskor pontosodhatnak) | Parancs |
|---|---|---|
| F1 motor | `transition_target_fills_the_playhead_time_from_the_project` (több sávon, hang- és videoátmenet); `caption_target_fills_the_playhead_time_from_the_project`; `clip_target_playhead_set_jumps_to_the_clip_start` (Title: grafikus klip; Audio: hangsávi klip); `effect_target_fills_effects_apply_and_the_binding_wins`; `catalog_transition_row_applies_through_effects_apply`; `hostile_object_targets_are_refused` (hossz, karakterkészlet, ismeretlen mező, vezérlőkarakter, `u64`-en kívüli érték, a három új fajta); `a_missing_object_dispatches_nothing` (törölt átmenet/felirat/klip, ismeretlen effekt); `object_targets_do_not_change_the_project` (előzménylista és projekt azonos a gesztus előtt/után; V-19 listák változatlanok: a meglévő `v19_option_c_allows_the_exact_ids_and_refuses_the_rest`); a módosított `a_missing_keyframe_dispatches_nothing` (5422. sor: a klip-eset már nem hiba — **állításmódosítás, nem törlés**); evdev-út: a Qt-másolat célpontja az új fajtákra is | `cargo test -p cfa4-engine gesture` ; `cargo test -p cfa4-engine --no-fail-fast` (az ismert cineform-bukás kivételével zöld) ; `cargo test -p cfa4-cli --bin cfa4-cli -- serve_surface` ; `cargo test -p cfa4-surface` ; `cargo clippy -p cfa4-engine -p cfa4-surface -p cfa4-cli --all-targets -- -D warnings` ; `cargo xtask fmt-check` ; `cargo xtask layers` ; `cargo xtask parity --check-checklist` |
| F1 i18n | az új két sor mind a 34 katalógusban | `pytest python/tests/test_qt_translations.py` |
| F2 Qt | `test_qt_gesture_mg9.py`: felirat-blokk fölötti extra-gombos vonás `caption` célponttal ér a motorhoz; az átmenet alsó sávja `transition`, a klip névsávja `timelineClip`; a Volume-/sávkulcs megelőzi az átmenetet; zárolt/rejtett felirat-sáv; valódi motorral is (mint `test_real_engine_timeline_keys_are_named_by_their_ids`); a bal-gombos átmenet- és feliratműveletek változatlanok; `test_qt_gesture_mg8.py`, `_mg6.py`, `_mg5.py`, `_mg7.py`, `_ui.py`, `_ac17.py`, `_display_servers.py` zöld; `test_qt_control_surfaces.py` | `QT_QPA_PLATFORM=offscreen pytest python/tests/test_qt_gesture_mg9.py` és fájlonként a többi ; `ruff check python/cfa4_qt` ; `mypy` a `gesture_hud.py` és a teszt fájlon |
| F3 Qt | az `effects.tree` `effect`/`transition` sora `effect` célpont; `preset`/`lumetri`/`folder` sor nincs; a fa húzás-ejtése és dupla kattintása változatlan | mint F2 |
| F4 | összegző futás, napló a jelentésben; a ki nem futtatottak felsorolása | a fentiek; **nem fut:** release build, teljes `cargo xtask ci`, teljes `test_qt_gui.py`, valódi egér/KDE/HiDPI |

---

## 8. Fizikai tesztek István gépén (2026-12-24…27, az MG7 P0–P16 és az MG8 P-MG8-1…4 mellett)

A „Mért” oszlopot István tölti ki (R1.15, a `deferred-physical-tests.md`-be is sor kerül). Előfeltétel: demóprojekt egy videoátmenettel és egy hangátmenettel, egy feliratsávval több felirattal, egy címmel (grafikus klip), egy hangklippel, kijelölt klipekkel; a tanult oldalgomb; a Timeline kontextusban `playhead.set`, az Effects kontextusban `effects.apply` paraméter nélkül.

- **P-MG9-1 (átmenet):** KDE Plasma Waylanden, valódi egérrel, oldalgombos vonás egy átmenet alsó sávja fölött → a lejátszófej az átmenet kezdőképkockájára áll; a klipnév-sávon indított vonás a klipet célozza; rövid átmeneten is.
- **P-MG9-2 (felirat):** oldalgombos vonás egy felirat-blokk fölött → a lejátszófej a felirat kezdetére áll; zárolt sávon is; a felirat dupla kattintása a Text panelre vált (változatlan).
- **P-MG9-3 (effekt):** oldalgombos vonás az Effects fa egy effektsora (és egy átmenet-sora) fölött → a kijelölt klipekre kerül; mappa- vagy presetsor fölött HUD-hiba, nem kerül semmi; kijelölés nélkül a motor mai hibaüzenete látszik.
- **P-MG9-4 (cím és hangklip):** a cím- és a hangklip fölött `playhead.set` a klip elejére ugrik; a Volume-kulcson a kulcs (MG8) nyer.
- **P-MG9-5 (HiDPI):** 125% és 150% skálázáson az átmenet 7 px-es szélzónája, a felirat-blokk széle és az Effects fa sora kézzel eltalálható-e. [MÉRÉSRE VÁR]
- **P-MG9-6 (a panelek saját viselkedése):** átmenet húzása/szélezése, felirat húzása/vágása, a fa húzás-ejtése és dupla kattintása változatlan; a gesztus után a History panel üres marad (a `playhead.set` nem szerkesztés; az `effects.apply` egy visszavonható lépés, ha futott).

| # | Mért (István) | Dátum | Megjegyzés |
|---|---|---|---|
| P-MG9-1…6 | | | |

Az MG9 kapuja (mint az MG6/MG7/MG8-é) addig **részben teljesül**.

---

## 9. Kockázatok

| Kockázat | Kezelés |
|---|---|
| Az idővonalon az átmenet elveszi a klip-célpontot (MG5/MG8-regresszió) | a panel saját sorrendje: a klipnév-sáv (felső 17 px) és minden, ami nem az átmenet sávja, a klip marad; regressziós teszt F2-ben |
| A klip `playhead.set` viselkedése megváltozik (HUD-hiba → ugrás) | [DÖNTÉS 5, t159u]: a lejátszófej a klip elejére ugrik; az MG8 teszt állítása módosul, nem törlődik; a változás a validációs jelentésben |
| Véletlen projektmódosítás | nincs új módosító parancs; a `playhead.set` csak lejátszófejet mozgat; az `effects.apply` már ma V-19 szabad; negatív teszt (előzmény változatlan) |
| A „kijelölés követi a lejátszófejet” beállítás miatt az ugrás a kijelölést is átállítja | munkamenet-állapot, nem projekt (`lib.rs` 1266–1274.); a jelentés megnevezi |
| Az `effects.apply` célpontból kapott effekt a kijelölésre megy: a felhasználó nem a mutató alatti klipre számít | a HUD és a P-MG9-3 ezt ellenőrzi; nem a mutató alatti klipre kerül (a `timelineClip` MG5-viselkedése változatlan marad más kötéseknél) |
| Hamis vagy ellenséges `target` a vezérlőcsatornán | szigorú ellenőrzés (5.1), a motor saját időszámítása és létezés-ellenőrzése |
| Törölt/mozgatott objektum a lenyomás és végrehajtás között | a motor a lenyomáskor számol (`at`); ha nincs meg, nincs parancs (HUD-hiba); a vonás alatti projektváltozást nem követi (mint az MG8-ban) |
| i18n-ütközés: a lánc (MG7–MG8) mind a 32 teljes katalógusban sorvégi hozzáfűzéssel ütközik a mai `main`-nel (lásd 12. fejezet), az MG9 újabb sorokat tesz ugyanoda | a gazda dolga az alapváltáskor; az MG9 a saját sorait fűzi hozzá (R1.10); a jelentésben megnevezve |
| A `gesture_ui.rs` mérete (5580 sor) | az új kód elhelyezését F1-ben a kivitelező dönti, meglévő kód mozgatása nélkül (R1.6) |
| A VFX/Project/Title fogalmak ütközése más projekttel | VFX Object halasztva; más projektet nem érintünk (R1.3); átfedés esetén jelzés a PR-ban (R1.4) |
| A doboz nem futtat release buildet, teljes `cargo xtask ci`-t, nincs valódi egér | szintetikus tesztek; a hiány a jelentésben és a `deferred-physical-tests.md`-ben |
| A rakott PR-okon a `cargo-check` és a `branch-ownership` csak a `main`-re állításkor fut | a gazda dolga az alapváltáskor; a jelentésben megnevezve |

---

## 10. PR- és gazdafolyamat (docs/coordination.md, AGENTS.md R1)

- Ágak: `cursor/gesture-mg9-f0` … `-f4`, mindegyik az előzőre épül; az F0 alapja a `cursor/gesture-mg8-f4` (`df2280f61`, #178) ([DÖNTÉS 14, t159u]).
- Minden commit után azonnal git bundle a `/workspace/gesture-rebuild-bundles/` alá (`mg9-fN.bundle`); a `/tmp` nem tárhely.
- A push a bevált módon: a push URL ideiglenesen a fetch URL, utána vissza `DISABLED-no-push`-ra. Pusholt ágat nem frissítek, nem rebase-elek, a `cfa4-full-validation` címkét nem teszem fel; `--admin`/megkerülés soha.
- Minden PR: „Ready for review”, a leírásban „kész”, `Munkamenet:` sor, `tulajdonosi-commit` címke, „CodeRabbit: nem kell” (PR-onként `git diff --name-only` ellenőrzéssel a §2.9 listára).
- **Gazda-issue** ([DÖNTÉS 15, t159u]): új issue, cím: „Gazda: #… (CFA4-CONTROL-SURFACE-GESTURE-001 MG9 F0–F4, kontextusfüggő húzás átmenetre, feliratra, effektre, címre és hangklipre)”; tartalma: az öt PR sorrendben, a megjegyzés, hogy az MG8-lánc (Gazda #162: #161, #165, #171, #175, #178) után olvasztandó, az pedig az MG7-lánc (#29) után; a nyitott i18n-ütközés említése. A #162 egy hivatkozó megjegyzést kap (mint az MG8-nál a #29).
- **Beolvasztás soha** (R1.7). „Kész” csak a `main`-en.
- **R1.11 (nyitott PR-ok száma):** `gh pr list -R ubuntuokos/CFA4-editor --state open --limit 500` 2026-12-06 23:11-kor (Europe/Budapest): **86** nyitott PR (az MG8 tervben 18:50-kor 85). Ez több mint 30, ezért új téma csak a tulajdonos kifejezett kérésére indulhat. A t157u („Haladj tovább logikusan”) önmagában nem jóváhagyott terv (R1.1 „Ez NEM jelenti…”); az MG8 [DÖNTÉS 12] mintájára a t157u kérés **együtt e terv kifejezett jóváhagyásával** az R1.11 szerinti kifejezett kérés ([DÖNTÉS 16, t159u]).

---

## 11. Döntések

István a 17 pontot elfogadta (t159u, 2026-12-07 04:32, Europe/Budapest, szó szerint: „Javaslataidat elfogadom”). Az alapértelmezett opciók érvényesek (Project Object: későbbi MG10 István kérésére; Qt-felület: csak idővonal és Effects fa, Text panel nélkül). A tételek a helyükön döntések. A tervet István 2026-12-07 04:36-kor jóváhagyta (t160u).

**[DÖNTÉS 1, t159u] Az MG9 hatóköre.** Transition (idővonalon álló átmenet), Subtitle (felirat-blokk), Effect (katalógus-sor), Title és Audio Asset az idővonalon. A Project Object nem tartozik bele ([DÖNTÉS 7, t159u]); a VFX Object továbbra is halasztva (MG8 [DÖNTÉS 2]).

**[DÖNTÉS 2, t159u] Title és Audio Asset az idővonalon: nincs új célpontfajta.** Mindkettő ma is `timelineClip` (a cím grafikus klip, `TrackItem.graphic`; a hangklip hangsávi `TrackItem`). Egyikhez sincs köthető, típusspecifikus parancs (3.3, 3.6), ezért külön fajta nem hozna új műveletet; a motor szükség esetén a modellből (`graphic`, sáv `kind`) tudja a típust. A `qt-parity.md` ezt kimondja.

**[DÖNTÉS 3, t159u] Három új célpontfajta**, a 5.1 alakjával: `transition {transition}`, `caption {caption}`, `effect {effect}`; szigorú ellenőrzéssel, a motor a projektből oldja fel; `PROTOCOL = 1` marad.

**[DÖNTÉS 4, t159u] A Preview-művelet.** `playhead.set` időparaméter nélkül az objektum idővonal-kezdetét kapja (`Transition.start`, `Caption.start`, `TrackItem.start`); a `time` megadott kötési paramétere nyer, ahogy az MG8-ban. A művelet csak a lejátszófejet mozgatja (nem szerkesztés, nincs visszavonási lépés).

**[DÖNTÉS 5, t159u] A `timelineClip` + `playhead.set` a klip elejére ugrik.** Ma ez HUD-hiba („No keyframe under the pointer”; `gesture_ui.rs` 2983–2985. sor; a teszt 5422. sor). A címnek és a hangklipnek van Preview-ja; az MG8 teszt klip-esete állításmódosítást kap, nem törlődik. *Elvetett alternatíva:* a Title és az Audio Asset az MG9-ben nem kap új műveletet, és a [DÖNTÉS 2, t159u] csak dokumentálás.

**[DÖNTÉS 6, t159u] Effect (katalógus).** Az Effects fa `effect` és `transition` sora `effect` célpont; `effects.apply` az `effect` paramétert ebből kapja, ha a kötés nem adja meg; a klipeket a motor a kijelölésből veszi (a gesztus nem választ klipet). Hiányzó vagy ismeretlen effekt esetén nincs `surfaceAction`, a HUD „No effect under the pointer”-t mutat (ma a parancs elindulna és „need `effect`” hibával állna meg). A `preset`, `lumetri` és `folder` sor nem célpont (parancsuk nem köthető).

**[DÖNTÉS 7, t159u] Project Object (és a Project panel Audio Asset eleme) nem az MG9-ben.** Ma nincs köthető, elemet fogadó parancs; a `source.open {item}` felvétele a V-19 listába tulajdonosi döntés, és az AC-17 szerint menüpontot **és** billentyűt kérne. Külön terv (MG10) csak István kérésére, a V-19-döntéssel együtt. *Elvetett alternatíva:* az MG9-be kerül egy hatodik fázis (F5) `projectItem` célponttal, `source.open` V-19-bővítéssel, menüponttal és billentyűvel.

**[DÖNTÉS 8, t159u] A klipen alkalmazott effekt (Effect Controls fejléc) nem célpont az MG9-ben.** Az egyetlen illő parancs az `effects.remove` (törlés; V-19 szabad, de a GDR-13 szellemében nem erősítjük véletlen gesztushoz; a mai kötés a mutató alatti klipjét kapja és az indexet a kötésnek kell adnia). Későbbi, külön döntéssel jöhet.

**[DÖNTÉS 9, t159u] Módosító parancs.** Az MG9 megtartja az MG8 [DÖNTÉS 8, t155u]-t: nincs új V-19-azonosító, nincs új gesztushoz köthető parancs, a V-19 listák (8 + 5) változatlanok; törlés, mozgatás, átmenet- és feliratszerkesztés nem köthető. Negatív teszt őrzi.

**[DÖNTÉS 10, t159u] Elsőbbség az idővonalon.** sávkulcs → Volume-kulcs → átmenet → klip; a felirat-sorok külön területen vannak, ütközés nincs. A sorrend a panel saját sorrendje (`timeline.py` 2415–2426. sor). A klipnév-sáv (a sor felső 17 px-e) a klip marad.

**[DÖNTÉS 11, t159u] HUD-hiba.** Két új angol szöveg, mind a 34 katalógusban saját sorral: „Nothing to jump to under the pointer” (`playhead.set` időparaméter nélkül, ha nincs időt adó célpont: nincs célpont, `mediaAsset`, `effect`, vagy az objektum eltűnt) és „No effect under the pointer” ([DÖNTÉS 6, t159u]). Az MG8 „No keyframe under the pointer” a kulcs-esetekre (a kulcs eltűnt vagy kimerevített klipen van) marad. A HUD-hiba kapcsolója (`hud.error`) mindkettőre vonatkozik.

**[DÖNTÉS 12, t159u] Qt-felületek.** Csak az idővonal (átmenet, felirat-sor) és az Effects fa. Nincs Text panel lista, Project panel, és nincs új gesztus-kontextus (`Text`, `Project`). *Elvetett alternatíva:* a Text panel Captions/Graphics listája is célpont egy új `Text` kontextussal (`module_of`, profilnézet, i18n, beállítófelület).

**[DÖNTÉS 13, t159u] Találati tűrés.** A paneleké (átmenet-szélzóna 7 px, felirat-blokk téglalapja, fa-sor); új küszöb nincs; HiDPI alatt mérésre vár (P-MG9-5).

**[DÖNTÉS 14, t159u] Az ágak alapja.** Az MG9 a `cursor/gesture-mg8-f4` (`df2280f61`, #178) tetejére épül, rakott PR-okkal, ahogy az MG8 és az MG7 (coordination §2.4 megengedi a lánc előző ágának behúzását; az R1.5 szó szerinti olvasata biztos ütközést okozna a `gesture_ui.rs`-ben). Ha a `main` ütközéssel mozdul a kódfájlokban, megállok.

**[DÖNTÉS 15, t159u] Gazda-issue.** Új „Gazda: MG9 (#…)” issue az öt PR-ral, azzal a megjegyzéssel, hogy az MG8-lánc (#162) után olvasztandó; a #162 egy hivatkozó megjegyzést kap.

**[DÖNTÉS 16, t159u] R1.11 (86 nyitott PR, határ 30).** A t157u kérés együtt e terv kifejezett jóváhagyásával az R1.11 szerinti kifejezett kérés. A terv jóváhagyása megtörtént (t160u, 2026-12-07 04:36), így az R1.11 feltétele teljesül.

**[DÖNTÉS 17, t159u] Fizikai tesztek.** A P-MG9-1…6 sorok az F4-ben a `deferred-physical-tests.md`-be kerülnek, a 2026-12-24…27 közötti ablakra, az MG7 P0–P16 és az MG8 P-MG8-1…4 mellé; az MG9 kapuja addig „részben teljesül”.

## 12. Amit nem ellenőriztem / nem tudok a dobozon

- **Semmit nem futtattam.** Ez a terv csak forrást olvasott (`git show`-hoz hasonlóan: `git archive` kinyerés a `/workspace/mg9-audit-src` alá); a klón munkafája és push URL-je érintetlen. A tesztneveket a kivitelezés pontosítja.
- Valódi egér, KDE Plasma Wayland, HiDPI: a célpontok eltalálhatósága és a P-MG9 tesztek (István gépe, 2026-12-24…27).
- Hogy **minden** katalógus-effekt és -átmenet azonosítója megfelel-e a `target_id` karakterkészletének (`[A-Za-z0-9_.-]`, ≤ 64 bájt): az azonosítókat nem soroltam fel (`effect_defs()` futásidőben épül, `effect.rs` 1013. sor). F1-ben ellenőrizendő; ha kivétel van, a célpont-ellenőrzés a katalógus-keresésre cserélendő.
- Hogy az Effects fa `ROLE_ID`-ja minden `effect`/`transition` sornál megegyezik-e az `effects.apply` által elfogadott azonosítóval: a kettős kattintás ugyanezt az értéket küldi (`effects.py` 450. sor), ebből következtetek, nem futtattam.
- Hogy az átmenet-sáv `transition_hit` találata és a `hit` klip-találata minden nagyításnál/görgetésnél azonos területet ad, mint amit a felhasználó lát: a kódot olvastam, nem rajzoltam ki.
- **A lánc ütközése a mai `main`-nel:** a régi stílusú `git merge-tree` (a `df2280f61` és az `e800b425c` között; a közös ős `5502b5796`, `main` azóta 184 commit) a **32 teljes i18n-katalógusban** ütközést jelez (mind a sorvégi hozzáfűzés), kód- és dokumentumfájlban nem; a vizsgált Rust/Python fájlokat (`gesture_ui.rs`, `control_surfaces.rs`, `gesture_hud.py`, `timeline.py`, `effects.py`, `text.py`, `project.py`, `effect_controls.py`, `captions.rs`) a `main` az ős óta nem módosította (`git diff --stat` üres). Ez közelítés (nem `git merge`), az MG8 jelentés „nincs ütközés” állítása a `cc0cf1b19` fejre vonatkozott, mára elavult. A gazda dolga; az MG9 nem javítja (más PR-ja ágához nem nyúlunk, R1.8).
- A teljes `cargo xtask ci`, a release build és a teljes Qt tesztsorozat (memóriakorlát).
- A nem angol katalógusok új szövegei a bot első fordításai; anyanyelvi átnézés kell (az MG8-hoz hasonlóan).

---

## 13. Források

- Repó (`df2280f61`; `main` `e800b425c`): `VISION.md`, `AGENTS.md` (R0.1–R1.17, R2, R5), `docs/coordination.md` (§2.1–2.14), `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md` (9., 12. fejezet 461–472. sor, 17., 19., 21., 25., 27., 29. fejezet), `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md`, `…-MG8-VALIDACIO.md`, `docs/qt-parity.md` (6.20–6.31), `docs/development/deferred-physical-tests.md`, `docs/control-protocol.md`, `docs/hardware-parity.md`.
- Kód: `crates/engine/src/gesture_ui.rs`, `control_surfaces.rs`, `commands.rs`, `captions.rs`, `sequence_extras.rs`, `keyboard.rs`, `lib.rs`; `crates/project/src/lib.rs`, `caption.rs`, `effect.rs`, `graphic_design.rs`; `python/cfa4_qt/gesture_hud.py`, `panels/timeline.py`, `panels/effects.py`, `panels/effect_controls.py`, `panels/text.py`, `panels/project.py`, `window_menu.py`, `main_window.py`; `python/tests/test_qt_gesture_ac17.py`.
- Belső: `/workspace/gesture-rebuild-bundles/MG8-TERV.md`, `MG7-EVDEV-TERV.md`.
- GitHub (csak olvasás): `gh pr list -R ubuntuokos/CFA4-editor --state open --limit 500` (2026-12-06 23:11, Europe/Budapest): 86; `gh pr view` a #161, #165, #171, #175, #178 (mind OPEN, nem beolvasztott), `gh issue view` a #162 (OPEN).
