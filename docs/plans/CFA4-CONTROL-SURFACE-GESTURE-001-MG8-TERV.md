# CFA4-CONTROL-SURFACE-GESTURE-001 — MG8: kontextusfüggő húzás kulcskockára (Keyframe) és a VFX Object kérdése — tervezési dokumentum (F0)

**Jóváhagyva: István, 2026-12-06 19:32 (t156u, szó szerint: „A tervet jóváhagyom véglegesítsd kezdheted a megvalósítást”).** Végleges terv. A 13 pontot István korábban elfogadta (t155u, 2026-12-06 19:28, Europe/Budapest, szó szerint: „Mind a 13 javaslatod elfogadom”); a tételek a helyükön **[DÖNTÉS n, t155u]** döntések. Az AGENTS.md R1.14a szerint a terv változatlan tartalommal a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md` helyre kerül (F0), és onnan a gazda beolvasztásával a `main`-re.
**Alap:** `origin/main` `1344e5ac6` (2026-12-06 16:25, Europe/Budapest) és az MG7-lánc feje `cursor/gesture-mg7-evdev-hianyok` `9ff6f8b0a` (#159). A sorszámok, ha külön nem jelölöm, a `9ff6f8b0a` állapotra vonatkoznak; ahol a `main` sorszáma eltér, zárójelben megadom.
**Dátum:** 2026-12-06 (Europe/Budapest). **Kérés:** István, t152u („…addig kezd el a következő fázist”), t154u („a logikusan soronkövetkezönek”).
**Formai minta:** `MG7-EVDEV-TERV.md` (doboz), repóban `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md`.

**Jelölések.** **[FORRÁS]** = repófájl vagy lekérdezés, fájl- és sorszámmal. **[DÖNTÉS n, t155u]** = István elfogadta (t155u, 2026-12-06 19:28, Europe/Budapest, szó szerint: „Mind a 13 javaslatod elfogadom”); a 9. fejezet 1–13. tétele, a helyén döntéssé cserélve (t142u, t143u). **[MÉRÉSRE VÁR]** = csak István gépén dönthető el (fizikai tesztek: 2026-12-24…27, t152u). Amit a dobozon nem tudtam ellenőrizni, azt nem állítom megoldottnak (10. fejezet).

**Változásnapló.**
- 2026-12-06 — első változat (F0). Előző változat nem volt (`MG8-TERV.md` nem létezett).
- 2026-12-06 19:28 — t155u, szó szerint: „Mind a 13 javaslatod elfogadom”. A 13 nyitott pont a helyén [DÖNTÉS n, t155u] döntés (mentve előtte: `MG8-TERV.v2-before-dontesek.md`). Technikai tartalom a döntött viselkedésre cserélve, új fejezet a dokumentum végére nem került. A terv jóváhagyása továbbra is nyitott.
- 2026-12-06 19:32 — t156u, szó szerint: „A tervet jóváhagyom véglegesítsd kezdheted a megvalósítást”. A terv jóváhagyva és véglegesítve (mentve előtte: `MG8-TERV.v3-before-jovahagyas.md`); csak az állapotsor, ez a napló és a jóváhagyásra utaló állapotszövegek (6. fejezet bevezetője, 9. fejezet bevezetője, [DÖNTÉS 12, t155u] utolsó mondata) változtak, technikai tartalom nem. Az F0 indul.
- 2026-12-06 — F0 pusholva: `cursor/gesture-mg8-f0` @ `711bd949a` (alap: `cursor/gesture-mg7-evdev-hianyok` `9ff6f8b0a`), PR #161 (Ready for review, `tulajdonosi-commit`), mentve: `mg8-f0.bundle` (verify: okay). Gazda-issue: #162 („Gazda: #161 (… MG8 F0–F4 …)”); a #29 egy hivatkozó megjegyzést kapott ([DÖNTÉS 11, t155u]). Részletrend: a `control-protocol.md` sora az F0-ban a mai `target` alakokat írja le, a kulcskocka-alakok az F1-ben kerülnek bele (nem dokumentálunk még meg nem írt viselkedést); a `qt-parity.md` 6.23 sora az F3-ban vált a megvalósított állapotra.
- 2026-12-06 — F1 pusholva: `cursor/gesture-mg8-f1` @ `6c66412a7` (alap: F0), PR #165, `mg8-f1.bundle` (verify: okay); a #162 frissítve. Részletrend, ahol a terv hallgat: (1) a kulcs idejét a motor a minta beérkezésekor számolja a `Session`-ből (`resolve_target`, `at` mező), nem a dispatchnél — a dispatch-pontok (`deliver_if_live`, `emit_combo`, `surface_runtime`) nem látják a `Session`-t; a viselkedés azonos, a vonás alatti projektváltozást nem követi; (2) az `effect` index VAGY effekt-azonosító (a Timeline Volume-kulcsa csak a `"volume"` nevet ismeri, indexet nem); (3) a `playhead.set` „explicit” pozíciója a `time`, `frame`, `seconds` vagy `timecode` bármelyike; (4) a [DÖNTÉS 9] visszajelzése `status: "noTarget"`, a HUD-hiba a `hud.error` kapcsolót követi; (5) hiánypótlás az MG7 evdev-úton: az evdev-lenyomás átveszi a Qt-másolata célpontját (nélküle evdev módban a P-MG8-1 nem teljesülhetne); (6) a HUD-hibaszöveg i18n-je az F1-be került (32 teljes katalógus; az en-gb/en-au részleges).
- 2026-12-06 — F2 pusholva: `cursor/gesture-mg8-f2` @ `85a1808ed` (alap: F1), PR #171, `mg8-f2.bundle` (verify: okay); a #162 frissítve. Részletrend, ahol a terv hallgat: csak a klipen belüli kulcsok számítanak; az összehasonlítás képkockára igazítva történik (a lejátszófej képkockáján lévő kulcs nem „következő”); kulcs nélkül a lejátszófej marad, a válasz `moved: false`; a parancs `clip` paramétere nélkül a kijelölés számít; a két menüfelirat már minden katalógusban megvolt (az Effect Controls gombjaiból), új i18n-sor nem kellett.
- 2026-12-06 — F3 pusholva: `cursor/gesture-mg8-f3` @ `70aed1563` (alap: F2), PR #175, `mg8-f3.bundle` (verify: okay); a #162 frissítve. Részletrend, ahol a terv hallgat: a használhatatlan hivatkozású kulcs nem nevezi meg a kulcs alatti klipet sem (nincs célpont); a klip Volume-kulcsa `effect: "volume"`, `param: "level"` alakban megy, az effekt azonosítóját a motor oldja fel; új i18n-sor nem kellett (a HUD-szöveg az F1-gyel jött); a találati tűrés a panelek saját értéke.

---

## 1. Miért ez a következő fázis

- A szülőterv (`docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md`, 1.1 FINAL) fázislistája az MG0–MG6 (21. fejezet, 687–800. sor); az evdev-út külön fázisként MG7 lett (MG0 12. döntés; ADR 0012 kiegészítés). Az MG7 E0–E8 és a hiánypótlás PR-ként a gazdánál van (#27…#159, Gazda #29). **[FORRÁS]**
- A szülőtervben kifejezetten „későbbi fázis” jelölésű tételek: a 12. fejezetben a **Keyframe** és a **VFX Object** (473–474. sor). **[FORRÁS]**
- Ami **nem** következő fázis:
  - a gyártói protokoll (HID++, libratbag): „az első kiadásban” kizárt (25. fejezet 933. sor, 27. fejezet 983. sor);
  - a globális asztali gesztus (GDR-06, 1010. sor) és a parancslánc (GDR-08, 1012. sor; 9. fejezet 413–422. sor): az első kiadáson kívül, illetve a közös makródöntésig tiltott.
- Így a 12. fejezet két „későbbi fázis” tétele a logikus következő lépés. Ezt a tervet ezért **MG8**-nak nevezem (a V-29 szerinti MG-előtag folytatása, 677. sor).

**Fontos lelet a kiinduláshoz (2. fejezet):** a 12. fejezet első kiadásos objektumai közül ma csak **kettő** működik célpontként (Media Asset, Timeline Clip). A többi hat hiányát a [DÖNTÉS 1, t155u] szerint külön, későbbi terv (például MG9) kezeli; az MG8 csak a Keyframe-ről szól.

---

## 2. Jelenlegi állapot, forrásokkal

### 2.1 A kontextusfüggő húzás ma (MG5)

| Tény | Forrás |
|---|---|
| A Qt-réteg a sorozat **első lenyomásakor** megnézi, mi van a mutató alatt, és `target`-ként küldi a `surface.gesture.sample`-ben | `python/cfa4_qt/gesture_hud.py` 170–190. sor (`target_at`), 395–399. sor (bal-gombos próba), 501–506. sor (extra gomb) |
| Csak két célpont létezik: Media Browser fájl (`{"kind":"mediaAsset","path"}`; mappa nem) és idővonal-klip (`{"kind":"timelineClip","clip"}`) | `gesture_hud.py` 178–179., 187–188. sor |
| A motor szigorúan ellenőrzi: más `kind` hiba („target kind is mediaAsset or timelineClip”) | `crates/engine/src/gesture_ui.rs` 2933–2949. sor (`read_target`; `main`: 2130.) |
| A célpont csak a **hiányzó** paramétert tölti ki, a kötés paramétere nyer; négy parancspár: `mediaBrowser.openInSource`/`favorite` → `path`, `mediaBrowser.select`/`import` → `paths`, `effects.apply` → `clips`, `effects.remove` → `clip` | `gesture_ui.rs` 2907–2931. sor (`target_params`; `main`: 2107.) |
| A célpont az első lenyomásé marad a sorozat végéig; a végrehajtás `target_params` után megy | `gesture_ui.rs` 1599–1618., 2536., 2575. sor |
| Teszt: `the_object_under_the_pointer_fills_the_missing_parameter_only`; ez **kifejezetten elvárja**, hogy a `{"kind":"keyframe"}` célpont hiba legyen | `gesture_ui.rs` 3847–3910. sor, a 3901. sor (`main`: 3040.) |
| A Qt oldalon `target_at`-ra nincs külön Qt-teszt (`rg target_at python/tests` → 0 találat) | lekérdezés 2026-12-06 |
| `qt-parity.md` 6.23: 🟡, „Other targets later” | `docs/qt-parity.md` 146. sor |

**A 12. fejezet nyolc első kiadásos objektuma ma:**

| Objektum | Célpont ma? | Megjegyzés |
|---|---|---|
| Media Asset | ✅ | `mediaAsset` (Media Browser lista és bélyegkép nézet) |
| Timeline Clip | ✅ | `timelineClip` (`timeline.canvas` `hit`, `python/cfa4_qt/panels/timeline.py` 791. sor) |
| Audio Asset | 🟡 | a Media Browserben a hangfájl is `mediaAsset`; a Project panel hang-eleme nem célpont |
| Effect | ❌ | `effects.tree` (`panels/effects.py` 189. sor) eleme nem célpont |
| Transition | ❌ | egyetlen parancs van: `transitions.inspect` |
| Title | ❌ | `graphics.*` parancsok; nincs célpont |
| Subtitle | ❌ | `captions.*` parancsok (15 db); nincs célpont |
| Project Object | ❌ | `project.select` stb.; a Project panel nem célpont |

### 2.2 A gesztushoz köthető parancsok (V-19)

- Köthető: a `playback.*`, `playhead.*`, `window.*` névtér, valamint pontos azonosítók: 8 „célzott” és 5 „szabad” parancs. Minden más kötést a motor elutasít. **[FORRÁS]** `crates/engine/src/control_surfaces.rs` 245–277. sor; MG0 audit 12.1 (6. döntés) és 12.2 (V-19 C irány, 2026-11-29), `docs/audit/CFA4-CONTROL-SURFACE-GESTURE-001-MG0.md` 477., 485–494. sor.
- AC-17: minden V-19 **pontos** parancsnak menüpont ÉS billentyű kell (kivétel: `mediaBrowser.select`). **[FORRÁS]** `python/tests/test_qt_gesture_ac17.py` 1–10. sor; MG6 validáció 8. fejezet.
- A `CommandSpec`-ben ma sincs destruktív jelölő. **[FORRÁS]** `crates/engine/src/commands.rs` 22–36. sor.
- A kontextusonként felkínált parancslisták: Effects/VFX: `effects.apply`, `effects.remove`, `window.panel.Effects`, `window.panel.EffectControls` (`gesture_ui.rs` 2248–2250. sor); a profilnézet sorai 2475–2481. sor.

### 2.3 Hol élnek a kulcskockák (Keyframe)

| Tény | Forrás |
|---|---|
| Adatmodell: `Param { value, keyframes: Vec<Keyframe> }`; `Keyframe { time (klipidő), value, interp, out_influence, in_influence }` | `crates/project/src/keyframe.rs` 182–193., 205–212. sor |
| A kulcskocka a projekt része, a projektmentéssel és az autosave-vel együtt mentődik; külön tár nincs | `keyframe.rs` (serde), `crates/engine/src/autosave.rs` |
| Motorparancsok: `effects.addKeyframe` („Add/Remove Keyframe”, **kapcsoló**: ha a lejátszófejen kulcs van, **törli**), `effects.deleteKeyframe`, `effects.moveKeyframe`, `effects.moveKeyframes`, `effects.setInterpolation`, `effects.setKeyframe` | `commands.rs` 3781–3828. sor; a kapcsoló: 4154–4156. sor |
| Mind visszavonható: `edit_sequence_as` címkével, húzásnál egy lépés (`merge`) | `commands.rs` 4121–4142. sor; `crates/engine/src/lib.rs` 1126. sor |
| Sávautomatizálás (keverő-sávok kulcsai) külön parancsokkal: `mixer.setKeyframe`, `mixer.moveKeyframe`, `mixer.deleteKeyframe` | `crates/engine/src/mixer.rs` 957–1018., 1453–1464. sor |
| Klipidő → idővonal-idő átváltás a motorban megvan (sebesség, fordított lejátszás, kimerevítés) | `commands.rs` 4690–4700. sor (`timeline_time_of`); `crates/engine/src/sequence_tools.rs` 293. sor |
| Több kulcs együttes mozgatása: `effects.moveKeyframes`; a kijelölés a UI dolga | `crates/engine/src/keyframe_move.rs` 1–13. sor |
| **Kulcskocka-navigációs motorparancs nincs** (előző/következő kulcs); csak Qt-gombok vannak, amelyek a panel `seek` jelével ugranak | `python/cfa4_qt/panels/effect_controls.py` 428–430., 653–663. sor; `panels/properties.py` 107–109. sor |

**A Qt GUI kulcskocka-felületei (csak Qt6; az egui nem alap):**

| Felület | Widget / találatvizsgálat | Forrás |
|---|---|---|
| Effect Controls kulcssáv | `effectControls.lane`; `key_at(pos)` → `{"ref": (clip, effect, param, mask, mediaTime), "time", "interp", …}`; találati tűrés `KEY_HIT = 7.0` px, sor `ROW_H = 24` | `effect_controls.py` 91., 101., 974–1032. (`KeyLane`), 1192–1198. sor |
| Effect Controls kulcs-helyi menü (interpoláció, Clear = törlés) | `key_menu` | `effect_controls.py` 1419–1445. sor |
| Idővonal: klip Volume-kulcsai (hangsáv) | `volume_key_at(pos)` → (row, clip, rect, index, mediaTime) | `timeline.py` 1914–1960. sor |
| Idővonal: sávautomatizálás kulcsai | `lane_key_at(pos)` → (row, lane, time, pont) | `timeline.py` 2160–2169. sor |
| Properties panel | csak előző/következő gomb, kulcs-gyémánt nincs | `properties.py` 107–109. sor |

A kulcsok elsődleges (bal) gombos húzása, kijelölése és törlése a panelek **saját** funkciója; a gesztus ezt nem veheti át (szülőterv 2.10, V-12; MG0 audit 12.3: a bal lenyomás csak „próba”).

### 2.4 Létezik-e „VFX Object”? — **Nem.**

- A motorban és a Qt GUI-ban nincs „VFX Object” típus. A „VFX” a kódban a **videóeffekt-katalógust** jelenti: `crates/project/src/effect/vfx.rs` (1–7. sor: a Premiere 26 effektkatalógus definíciói) és `crates/render/src/vfx/` (pixel-megvalósítások). Ezek az effektek a 12. fejezet „Effect” objektumai. **[FORRÁS]**
- A gesztusmotor maga rögzíti: „The Qt GUI has no separate VFX panel, so `VFX` is a context the user names; no widget resolves to it.” **[FORRÁS]** `gesture_ui.rs` 2391–2392. sor. A VFX-kontextus profilsora `"panel": ""` (2479. sor).
- Ellentmondás a dokumentációban: a `qt-parity.md` 6.24 („the resolver names the Effects, VFX and Audio panels”, 147. sor) többet állít, mint a kód. Ezt F0-ban pontosítani kell (saját sor, R1.10).
- A VFX szerkesztési objektum (`VfxGraph`) a **CFA4-VFX-001** projekt VFX-2 csomagja, amely **még nem készült el**: „those need the `VfxGraph` edit model, which does not exist yet” (`crates/expr/README.md` 19. sor); VFX-2 sor: `docs/plans/CFA4-VFX-001.md` 88. sor; a VFX-2…6 a render-terv függőségeire vár (5. sor). **[FORRÁS]**
- Következmény: egy „VFX Object” definiálása vagy a meglévő „Effect” átnevezése lenne, vagy egy másik projekt (CFA4-VFX-001) adatmodelljébe nyúlna. Az utóbbit az R1.3 és a coordination §2.8 tiltja. A [DÖNTÉS 2, t155u] szerint a VFX Object a CFA4-VFX-001 VFX-2 csomagjáig halasztva; az MG8 nem hoz létre VFX-adatmodellt.

### 2.5 Szabályok, amelyek erre a fázisra vonatkoznak

- V-19 / GDR-13: destruktív művelet nem köthető véletlen gesztushoz; a köthető parancsok köre rögzített (1.1 terv 485–487., 1017. sor).
- 17. fejezet: „A gesztusok nem módosíthatnak automatikusan clipet, **keyframe-et**, tracket vagy projektadatot explicit mapping nélkül.” (625. sor). Új parancs csak akkor, ha egy képességhez nincs parancs, és ezt az audit kimutatja (629. sor).
- 9. fejezet: egy gesztus pontosan egy parancsot indít (419. sor). Lánc (pl. „panel megnyitása + ugrás”) tilos.
- GDR-24: a Qt-ban nincs felismerési vagy leképezési logika (1028. sor). A célpont felismerése (mi van a mutató alatt) a panel geometriája miatt Qt-feladat, ahogy az MG5-ben is; a paraméterkitöltés a motorban marad.
- GDR-25: gesztus soha nem az egyetlen út egy parancshoz (1029. sor).
- Rétegek (R5.9, ADR 0012): a változás az L4 motorban (`crates/engine`) és a Qt-ban (`python/cfa4_qt`) van. Új crate, `unsafe` vagy modellbővítés (`cfa4-surface-model`) **nem kell**: a `target` ma is `serde_json::Value`.
- R5.7: csak Qt6. Az egui (`crates/ui-egui/src/panels/effect_controls.rs`) legfeljebb paritás-hivatkozás, nem alap.

---

## 3. Hatókör

### 3.1 Benne van ([DÖNTÉS 1–9, t155u])

1. **Új célpontok a `surface.gesture.sample` `target` mezőjében** (additív, `PROTOCOL = 1` marad):
   - `keyframe`: effekt- vagy maszkparaméter kulcsa (Effect Controls sáv; idővonalon a klip Volume-kulcsa);
   - `trackKeyframe`: sávautomatizálás kulcsa (idővonal).
2. **Paraméterkitöltés a motorban:** a célpont csak a hiányzó paramétert tölti ki, ahogy ma (`target_params`). A kulcskocka idővonal-idejét a **motor** számolja a projektből, nem a Qt küldi ([DÖNTÉS 4, t155u]).
3. **Műveletek (12. fejezet):** Preview = a lejátszófej a kulcsra ugrik (`playhead.set`). Előző/következő kulcs navigáció ([DÖNTÉS 7, t155u]).
4. **Qt:** `target_at` bővítése a három kulcs-felületre, az idővonalon kulcs-elsőbbséggel ([DÖNTÉS 5, t155u]).
5. **Biztonság:** nincs projektet módosító kulcskocka-parancs a gesztusokhoz ([DÖNTÉS 8, t155u]); a törlés soha nem köthető.
6. **Dokumentáció:** `qt-parity.md` 6.23 és 6.24 pontosítása, `docs/control-protocol.md` (`target` alakok), validációs jelentés, `deferred-physical-tests.md` sorok.

### 3.2 Nincs benne

- **VFX Object** célpont ([DÖNTÉS 2, t155u]: halasztás a CFA4-VFX-001 VFX-2 utánra).
- A 12. fejezet hiányzó hat első kiadásos objektuma (Effect, Transition, Title, Subtitle, Project Object, Audio Asset a Project panelen) ([DÖNTÉS 1, t155u]).
- Kulcskocka törlése, hozzáadása (`effects.addKeyframe` kapcsoló!), mozgatása, értékének vagy interpolációjának állítása gesztussal.
- A kulcs kijelölése a panelben gesztusra (új Qt-akciót kérne, és a „Megnyitás + kijelölés” lánc lenne).
- Parancslánc, új makró (GDR-08), HID++ (V-08), globális gesztus (GDR-06).
- egui-változtatás; új crate; profilséma-változás (a célpont futásidejű, nem tárolódik).
- A Properties panel (ott nincs kulcs-gyémánt, 2.3).

---

## 4. Objektumonkénti műveletek (Keyframe; a 12. fejezet műveletlistája szerint)

| Művelet (12. fejezet) | Keyframe (`keyframe`, `trackKeyframe`) | Parancs | V-19 helyzet |
|---|---|---|---|
| **Preview** | a lejátszófej a mutató alatti kulcsra ugrik (Program monitor a kulcs képkockáját mutatja) | `playhead.set` `{"time"}`, a `time`-ot a célpontból a motor tölti | `playhead.*` névtér: **köthető ma is**, listamódosítás és AC-17-teher nélkül |
| **Open** | az Effect Controls panel megnyitása; a célpont nem számít | `window.panel.EffectControls` (meglévő) | köthető ma is |
| **Import** | nem értelmezhető | – | – |
| **Favorite** | nem értelmezhető | – | – |
| **Details** | nincs külön művelet; az Effect Controls megmutatja | – | [DÖNTÉS 6, t155u]: az MG8-ban nincs Details-művelet |
| **Context-specific** | előző/következő kulcs (navigáció) | új `playhead.nextKeyframe` / `playhead.prevKeyframe` | [DÖNTÉS 7, t155u] |
| *(destruktív / módosító)* | törlés, hozzáadás-kapcsoló, mozgatás, érték, interpoláció | `effects.deleteKeyframe`, `effects.addKeyframe`, `effects.moveKeyframe(s)`, `effects.setKeyframe`, `effects.setInterpolation`, `mixer.*Keyframe` | **nem köthető** (a motor ma is elutasítja: nincs a listán); [DÖNTÉS 8, t155u] |

**Meglévő viselkedés megőrzése:** ha a kulcs egy klipen van, és a kötés klipparancs (`effects.apply`, `effects.remove`), a kulcs-célpont a klipjét adja tovább, így az MG5-ös idővonal-viselkedés nem romlik ([DÖNTÉS 5, t155u]).

**Ha nincs célpont** (a kötés `playhead.set` paraméter nélkül, és a mutató alatt nincs kulcs): a motor nem küld `surfaceAction`-t, a HUD hibát jelez ([DÖNTÉS 9, t155u]).

### 4.1 Kulcskocka-felületek

**[DÖNTÉS 3, t155u] Kulcs-felületek.** Célpont az Effect Controls sáv, az idővonal klip Volume-kulcsa és a sávautomatizálás kulcsa. Mindháromhoz van kész találatvizsgálat (`key_at`, `volume_key_at`, `lane_key_at`, 2.3), és a Preview mindháromnál ugyanaz a `playhead.set`. A Properties panel kimarad (nincs kulcs-gyémánt).

---

## 5. Motor-, protokoll- és Qt-változások

### 5.1 Protokoll (`surface.gesture.sample` `target`, additív)

**[DÖNTÉS 4, t155u] A célpont alakja és ellenőrzése.**
- `{"kind":"keyframe","clip":u64,"effect":usize,"param":str,"mask":usize?,"mediaTime":i64}`
- `{"kind":"trackKeyframe","strip":str,"lane":str,"time":i64}`
- A `keyframe` **nem** hoz idővonal-időt. A motor a projektből számolja (`timeline_time_of`, `commands.rs` 4690. sor), így sebesség, fordított lejátszás és kimerevítés mellett is helyes, és a Qt nem adhat be hamis időt. Ha a kulcs nem létezik, vagy kimerevített klipen van (`None`), a célpont „üres”, és a [DÖNTÉS 9, t155u] szerint jár el.
- A `trackKeyframe` `time`-ja sorozatidő (a sáv ezt rajzolja, `timeline.py` 2160–2169. sor). A motor ellenőrzi, hogy a sávon azon az időn kulcs van.
- Ellenséges bemenet (R2.4), a `read_target` mintájára: `param`, `strip`, `lane` legfeljebb 64 bájt, csak `[A-Za-z0-9_.-]`; `effect`, `mask` ≤ 4096; idők `|t| < 2^62`; ismeretlen mező hiba (`deny_unknown_fields`-szerű ellenőrzés); vezérlőkarakter hiba.
- A mai `{"kind":"keyframe"}` hiányos célpont továbbra is hiba (a 3901. sori teszt állítása ezzel „hiányos kulcs-célpont hiba” alakra módosul, nem törlődik).

### 5.2 Motor (L4, `crates/engine`)

1. `read_target`: két új ág (`keyframe`, `trackKeyframe`); a hibaüzenet felsorolja a négy fajtát.
2. `target_params`: új párok:
   - (`keyframe` | `trackKeyframe`, `playhead.set`) → `time` (a motor számolja / ellenőrzi);
   - (`keyframe`, `effects.apply`) → `clips: [clip]`; (`keyframe`, `effects.remove`) → `clip`;
   - (`keyframe` | `timelineClip`, `playhead.nextKeyframe`/`prevKeyframe`) → `clip` ([DÖNTÉS 7, t155u]).
   A `target_params` ma tiszta függvény (`command, params, target`). A kulcs idejének kiszámításához projekt-hozzáférés kell, ezért a kitöltés a dispatch helyén (`gesture_ui.rs` 1599–1618., 2536. sor) a `Session`-ből olvasva történik. A tiszta rész tesztelhető marad.
3. Felkínált parancslista (`EFFECTS_COMMANDS`, 2250. sor) és a Timeline/Audio lista: a `playhead.set` és a [DÖNTÉS 7, t155u] két parancsa (`playhead.nextKeyframe`, `playhead.prevKeyframe`) **additívan** hozzáadva, hogy a szerkesztő felkínálja. A V-19 listák (`control_surfaces.rs` 248–261. sor) **nem** változnak.
4. Két új motorparancs a `playhead.*` névtérben ([DÖNTÉS 7, t155u]), visszavonási bejegyzés nélkül (nem szerkesztés), menüponttal (Sequence ▸ „Go to Next Keyframe” / „Go to Previous Keyframe”), alapbillentyű nélkül. A billentyűt a Keyboard Shortcuts-ban lehet kiosztani. A GDR-25-öt a menü teljesíti; mivel nem pontos V-19 azonosítók, az AC-17 menü- ÉS billentyű-kötelme nem vonatkozik rájuk.
5. Nincs változás: `cfa4-surface-model`, `cfa4-surface` (L5), profilséma, `gesture-ui.json`, MIDI/HID út.

### 5.3 Qt (`python/cfa4_qt`)

1. `gesture_hud.target_at` (170–190. sor) bővítése, sorrendben:
   - `effectControls.lane` → `lane.key_at(pos)` → `keyframe` (a `ref`-ből; `mask` csak ha nem `None`);
   - `timeline.canvas` → előbb `lane_key_at` (→ `trackKeyframe`), majd `volume_key_at` (→ `keyframe`, `effect: "volume"` indexként feloldva), csak ezután a klip `hit` ([DÖNTÉS 5, t155u]).
   A Qt csak azonosítót küld; felismerés vagy leképezés nincs (GDR-24).
2. A találati tűrés a panelek saját értéke (7 px, illetve 5,5 px). Új küszöb nem kell; HiDPI alatt [MÉRÉSRE VÁR] (P-MG8-3).
3. Új felirat a [DÖNTÉS 7, t155u] menüpontjaihoz és a [DÖNTÉS 9, t155u] HUD-hibaszövegéhez kell, angolul, mind a 34 `i18n/*.tsv` katalógusban saját sorral (R1.10, R5.8). A magyar fordítás ugyanabban a commitban.
4. Nem változik: a panelek bal-gombos kulcshúzása, -kijelölése, helyi menüje; a §2.10 eltérés szabályai (MG0 12.3).

### 5.4 Dokumentumok

- `docs/control-protocol.md`: a `target` négy alakja.
- `docs/qt-parity.md` 6.23: Keyframe-célpontok; 6.24: a VFX-kontextus pontosítása (nincs VFX panel, a felhasználó nevezi meg).
- A szülőterv 12. fejezetéhez additív pontosító mondat (az MG7 D13 mintájára): „Keyframe – MG8 (`…-MG8-TERV.md`); VFX Object – a CFA4-VFX-001 VFX-2 után; addig a VFX-effektek az »Effect« objektumhoz tartoznak.” ([DÖNTÉS 2, t155u]).
- `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-VALIDACIO.md` (F4).
- `docs/development/deferred-physical-tests.md`: P-MG8 sorok (R1.15).

---

## 6. Fázisok (F0…F4) — mindegyik után push, egymásra épülő PR, „Ready for review”, Gazda-issue frissítés

A fázisok a t147u szerint folyamatosan haladnak, és csak döntésnél, fizikai tesztnél vagy dobozkorlátnál állnak meg. A terv jóváhagyva (t156u). Minden teszt a dobozon szintetikus és csak debug buildben fut (a release build itt elfogy a memóriából).

| Fázis | Tartalom | Tesztek (doboz, debug) | Átvételi feltétel | Fizikai teszt (István gépe, 2026-12-24…27) |
|---|---|---|---|---|
| **F0** | A jóváhagyott terv változatlanul a `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md` helyre (R1.14a); a szülőterv 12. fejezetének pontosító mondata; `qt-parity.md` 6.23/6.24; `control-protocol.md` | dokumentum-ellenőrzés; `cargo xtask` doksi-ellenőrzések, ha vannak | a [DÖNTÉS] tételek a helyükön; a terv jóváhagyva | – |
| **F1** | Motor: `read_target` két új fajta; kitöltés a dispatchnél (`playhead.set` → `time`, kulcs → klip a klipparancsoknak); felkínált listák; a [DÖNTÉS 9, t155u] viselkedése | `cargo test -p cfa4-engine gesture` (új: `keyframe_target_fills_the_playhead_time_from_the_project`, `track_keyframe_target_is_checked_against_the_lane`, `keyframe_target_gives_its_clip_to_clip_commands`, `hostile_keyframe_targets_are_refused`, `a_missing_keyframe_dispatches_nothing`, fordított/gyorsított/kimerevített klip esetei); a meglévő `the_object_under_the_pointer_fills_the_missing_parameter_only` a módosított 3901. sori állítással zöld; MIDI/HID/surface tesztek változatlanul; clippy `-D warnings`, `cargo xtask fmt-check`, `cargo xtask layers` | a V-19 listák változatlanok (`control_surfaces.rs` tesztje: 8 + 5); `effects.deleteKeyframe`, `effects.addKeyframe`, `effects.setInterpolation`, `mixer.deleteKeyframe` kötése elutasítva (új negatív teszt) | – |
| **F2** | `playhead.nextKeyframe` / `playhead.prevKeyframe` a motorban ([DÖNTÉS 7, t155u]), Sequence-menüpont, i18n (34 katalógus, saját sor), gesztus-célpont kitöltés (`clip`) | motor: a célklip / kijelölés összes animált paraméterén és maszkján, sebesség/fordítás mellett; a lejátszófej nem változik, ha nincs kulcs; nincs undo-bejegyzés; `command.list` tartalmazza a menüt; Qt offscreen: a menüpont a parancsot futtatja | GDR-25: menüből elérhető; `gesture_command_allowed` igaz (névtér) | – |
| **F3** | Qt: `target_at` a három felületre, kulcs-elsőbbség; szerkesztőpad parancslistái | új `python/tests/test_qt_gesture_mg8.py` (offscreen): egy kulcs fölötti extra-gombos vonás `keyframe` célponttal ér a motorhoz; a klip fölötti vonás továbbra is `timelineClip`; a Volume- és a sávkulcs elsőbbsége; a bal-gombos kulcshúzás változatlanul a panelé; a mai gesztus-Qt tesztek (56) zöldek; `ruff`, `mypy` | a panel saját egérviselkedése nem változik (a `test_qt_gesture_mg6.py` ütközéstesztjei zöldek) | P-MG8-1…P-MG8-4 (lent) |
| **F4** | Validációs jelentés (`…-MG8-VALIDACIO.md`), `deferred-physical-tests.md` P-MG8 sorok, a terv naplósora | a fázisok tesztjeinek összegző futása; amit a doboz nem tud (teljes `cargo xtask ci`, release, teljes Qt-sorozat), megnevezve | minden állítás teszttel vagy kódhellyel; a ki nem futtatottak listája | – |

**Fizikai tesztek (D15 mintájára; 2026-12-24…27, István gépén; a „Mért” oszlopot István tölti ki):**
- **P-MG8-1:** KDE Plasma Waylanden valódi egérrel, oldalgombos vonás az Effect Controls kulcs-gyémántja fölött → a lejátszófej pontosan a kulcs képkockájára áll (Program monitor), sebességmódosított és fordított klipen is.
- **P-MG8-2:** ugyanez az idővonal Volume-kulcsán és egy sávautomatizálási kulcson; a kulcs melletti klipterületen indított vonás továbbra is a klipet célozza.
- **P-MG8-3:** HiDPI / tört skálázás (pl. 125%, 150%): a 7 px / 5,5 px tűrés kézzel eltalálható-e. [MÉRÉSRE VÁR]
- **P-MG8-4:** a kulcsok bal-gombos húzása, a jobb-gombos helyi menü és a bal+extra gombos próba-kombináció a kulcssáv fölött nem változik (V-12, MG0 12.3); nincs véletlen módosítás (undo-történet üres a gesztus után).

---

## 7. Kockázatok

| Kockázat | Kezelés |
|---|---|
| A kulcs a lenyomás és a végrehajtás között elmozdul vagy törlődik (aszinkron Qt ↔ motor) | a motor a végrehajtáskor a projektből oldja fel; ha nincs meg, nem fut parancs (HUD-hiba), [DÖNTÉS 9, t155u] |
| Az idővonalon a kulcs-elsőbbség elveszi a klip-célpontot (MG5-regresszió) | a kulcs-célpont a klipjét is átadja a klipparancsoknak; regressziós teszt (F1, F3) |
| Véletlen projektmódosítás | módosító kulcsparancs nem köthető (V-19 listák változatlanok, negatív tesztek); a Preview csak a lejátszófejet mozgatja, ami nem szerkesztés |
| A kis találati terület miatt téves vagy elmaradt célpont | a panelek saját tűrése; HiDPI mérés (P-MG8-3); ha célpont nincs, nem fut semmi |
| Hamis vagy ellenséges `target` a vezérlőcsatornán | szigorú ellenőrzés (5.1), a motor saját időszámítása |
| A VFX fogalom ütközése a CFA4-VFX-001 projekttel | VFX Object halasztva ([DÖNTÉS 2, t155u]); átfedés esetén jelzés a PR-ban, R1.4 |
| Ütközés az MG7-lánccal (`gesture_ui.rs` +1481 sor a `main`-hez képest) | a lánc tetejére épül ([DÖNTÉS 10, t155u]); ha a `main` ütközéssel mozdul, megállok |
| A doboz nem futtat release buildet, teljes `cargo xtask ci`-t, és nincs valódi egér/Wayland | szintetikus tesztek; a hiány a validációs jelentésben és a `deferred-physical-tests.md`-ben |
| A rakott PR-okon a `cargo-check` és a `branch-ownership` csak a `main`-re állításkor fut | a gazda dolga az alapváltáskor; a jelentésben megnevezve |

---

## 8. PR- és gazdafolyamat (docs/coordination.md, AGENTS.md R1)

- Ágak: `cursor/gesture-mg8-f0` … `cursor/gesture-mg8-f4`, mindegyik az előzőre épül; az F0 alapja a `cursor/gesture-mg7-evdev-hianyok` (`9ff6f8b0a`, #159) ([DÖNTÉS 10, t155u]).
- Minden commit után azonnal git bundle a `/workspace/gesture-rebuild-bundles/` alá (`mg8-fN.bundle`); a `/tmp` nem tárhely.
- A push a már bevált módon történik: a push URL ideiglenesen a fetch URL, utána vissza `DISABLED-no-push`-ra. Pusholt ágat nem frissítek, nem rebase-elek, és nem teszem rá a `cfa4-full-validation` címkét.
- Minden PR: „Ready for review”, a leírásban „kész”, `Munkamenet:` sor, `tulajdonosi-commit` címke (a commitok `Cursor-Session` trailert hordoznak), „CodeRabbit: nem kell” (a változás nem érint §2.9-es kockázatos útvonalat; ezt PR-onként ellenőrzöm a `git diff --name-only` listával).
- Gazda-issue: új „Gazda: MG8 (#…)” issue az MG8 PR-okkal, azzal a megjegyzéssel, hogy a #29 lánca után olvasztandó; a #29 csak egy hivatkozó megjegyzést kap ([DÖNTÉS 11, t155u]).
- **Beolvasztás soha** (R1.7). „Kész” csak a `main`-en.
- Egy PR = egy téma (R1.6): F1 motor, F2 navigációs parancsok, F3 Qt, F4 dokumentáció; F0 a terv.

---

## 9. Döntések

István a 13 pontot elfogadta (t155u, 2026-12-06 19:28, Europe/Budapest, szó szerint: „Mind a 13 javaslatod elfogadom”). A tételek a helyükön döntések. A tervet István 2026-12-06 19:32-kor jóváhagyta (t156u).

**[DÖNTÉS 1, t155u] A 12. fejezet hiányzó hat első kiadásos objektuma.** Ma csak a Media Asset és a Timeline Clip célpont (2.1). Az Effect, Transition, Title, Subtitle és Project Object egyáltalán nem, az Audio Asset csak a Media Browserben. Az MG8 csak a Keyframe-ről szól; a hat objektum külön, későbbi terv (például MG9). A hat objektum objektumonként V-19-módosítást (új pontos azonosítók), AC-17 menüt és billentyűt, valamint öt panel geometriáját kérné; ez önálló téma (R1.6), és István a „későbbi fázis” tételeket kérte. A hiány a `qt-parity.md` 6.23-ban 🟡-ként marad, a validációs jelentés megnevezi.

**[DÖNTÉS 2, t155u] VFX Object.** A CFA4-ben nincs ilyen objektum; a „VFX” ma az effektkatalógus, amely a 12. fejezet „Effect” objektuma (2.4). A VFX Object addig halasztva, amíg a CFA4-VFX-001 VFX-2 csomagja (`VfxGraph` L1-adatmodell) el nem készül, és a projekt meg nem határozza a csomópont-azonosítót. Az MG8 nem hoz létre VFX-adatmodellt (R1.3). A szülőterv 12. fejezetébe additív mondat kerül: „VFX Object – a CFA4-VFX-001 VFX-2 után; addig a VFX-effektek az »Effect« objektumhoz tartoznak.”

**[DÖNTÉS 3, t155u] Kulcs-felületek.** Célpont az Effect Controls sáv, az idővonal Volume-kulcsa és a sávautomatizálás-kulcs (4.1).

**[DÖNTÉS 4, t155u] A célpont alakja.** A `keyframe` alakja (`clip`, `effect`, `param`, `mask?`, `mediaTime`) és a `trackKeyframe` alakja (`strip`, `lane`, `time`), szigorú ellenőrzéssel. A `keyframe` idővonal-idejét a motor számolja a projektből (5.1).

**[DÖNTÉS 5, t155u] Elsőbbség az idővonalon.** A kulcs (sávkulcs, majd Volume-kulcs) megelőzi a klipet; a `keyframe` célpont a klipparancsoknak (`effects.apply`, `effects.remove`) a klipjét adja, így az MG5-ös viselkedés megmarad.

**[DÖNTÉS 6, t155u] „Details” kulcsra.** Az MG8-ban nincs. Az Effect Controls már mutatja a kulcs értékét és interpolációját; egy HUD-os adatlap új felületet és fordításokat kérne, a GDR-25 miatt pedig nem lehet az egyetlen út.

**[DÖNTÉS 7, t155u] Előző/következő kulcs navigáció.** Motorparancs ma nincs, csak a panelek Qt-gombjai (2.3). Ez a 17. fejezet 629. sora szerinti „nincs parancs a képességhez” eset. Két új motorparancs készül (`playhead.nextKeyframe`, `playhead.prevKeyframe`):
- hatókör: a célklip, ha van, különben a kijelölt klipek összes animált effekt- és maszkparamétere (a Volume-mal együtt);
- menü: Sequence ▸ Go to Next Keyframe / Go to Previous Keyframe;
- nincs alapbillentyű; nincs undo-bejegyzés;
- a `playhead.*` névtér miatt a V-19 listák változatlanok.
Az F2 ez a két parancs.

**[DÖNTÉS 8, t155u] Projektet módosító kulcsparancs gesztushoz.** Az MG8-ban egyik sem köthető.
- A `effects.setInterpolation` a V-19 C irány bővítését és AC-17 menüt+billentyűt kérne egy ma menü nélküli parancshoz.
- A `effects.addKeyframe` kapcsoló, és meglévő kulcsnál **töröl** (`commands.rs` 4154–4156. sor). A `effects.deleteKeyframe`, a `mixer.deleteKeyframe` és a mozgatás a GDR-13 szerint nem rendelhető véletlen gesztushoz.
Később csak külön V-19-döntéssel jöhet.

**[DÖNTÉS 9, t155u] Kulcs-célpontot igénylő kötés, de nincs (érvényes) kulcs a mutató alatt.**
- a motor nem küld `surfaceAction`-t, és a meglévő HUD-hibajelzés (`hud.error`) mutatja: „No keyframe under the pointer” (i18n, 34 katalógus);
- ugyanígy jár el, ha a kulcs időközben eltűnt, vagy kimerevített klipen van;
- `playhead.set` kötött `time` paraméterrel változatlanul fut.

**[DÖNTÉS 10, t155u] Az ágak alapja.** Az MG7-lánc (#27…#159) nincs a `main`-en, és a `gesture_ui.rs`-t erősen módosítja (+1481 sor). Az MG8 a `cursor/gesture-mg7-evdev-hianyok` (`9ff6f8b0a`, #159) tetejére épül, rakott PR-okkal, ahogy az MG7. A coordination §2.4 megengedi a lánc előző ágának behúzását. A friss `main`-ből indítás (az R1.5 szó szerinti olvasata) biztos ütközést okozna a gazdának, ezért nem ebből indul.

**[DÖNTÉS 11, t155u] Gazda-issue.** Új issue „Gazda: MG8 (#…)” az MG8 PR-okkal, azzal a megjegyzéssel, hogy a #29 lánca után olvasztandó. A #29 csak egy hivatkozó megjegyzést kap. A #29 az MG7-é, így a két fázis átvétele külön követhető.

**[DÖNTÉS 12, t155u] R1.11 (nyitott PR-ok száma).** 2026-12-06 18:50-kor (Europe/Budapest) 85 nyitott PR van a `ubuntuokos/CFA4-editor`-ban (`gh pr list --state open`). Ez több mint 30, ezért új téma csak a tulajdonos kifejezett kérésére indulhat. A t152u és a t154u kérés, együtt e terv kifejezett jóváhagyásával, az R1.11 szerinti kifejezett kérés. A terv jóváhagyása megtörtént (t156u, 2026-12-06 19:32), így az R1.11 feltétele teljesül.

**[DÖNTÉS 13, t155u] Fizikai tesztek.** A P-MG8-1…4 sorok az F4-ben a `deferred-physical-tests.md`-be kerülnek, a 2026-12-24…27 közötti ablakra, az MG7 P0–P16 mellé. Az MG8 kapuja (mint az MG6/MG7-é) addig „részben teljesül” állapotú.

---

## 10. Amit nem ellenőriztem / nem tudok a dobozon

- Valódi egér, KDE Plasma Wayland, HiDPI: a kulcs-gyémántok kézi eltalálhatósága és a P-MG8 tesztek (István gépe, 2026-12-24…27).
- Az, hogy az Effect Controls sáv `points()` által adott `time` minden esetben azonos-e a motor `timeline_time_of` értékével. A terv ezért a motor számítására épít; a kódot nem futtattam.
- A teljes `cargo xtask ci`, a release build és a teljes Qt tesztsorozat (memóriakorlát). Ez a tervírás egyetlen tesztet sem futtatott, csak forrást olvasott.
- A `qt-parity.md` 6.24 állítását („names the … VFX … panels”) csak a kóddal vetettem össze (`gesture_ui.rs` 2391–2392. sor), a hozzá hivatkozott Qt-tesztet nem futtattam.

---

## 11. Források

- Repó (`9ff6f8b0a`; `main` `1344e5ac6`): `VISION.md`, `AGENTS.md` (R0.1–R1.17, R2, R5), `docs/coordination.md` (§2.1–2.14), `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1.md` (9., 12., 17., 19., 21., 25., 27., 29. fejezet), `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-1.1-VALTOZASOK.md`, `docs/adr/ADR-0012-control-surface.md`, `docs/audit/CFA4-CONTROL-SURFACE-GESTURE-001-MG0.md` (12.1–12.5), `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG6-VALIDACIO.md`, `docs/plans/CFA4-CONTROL-SURFACE-GESTURE-001-MG7-EVDEV-TERV.md`, `docs/qt-parity.md` (6.20–6.29), `docs/plans/CFA4-VFX-001.md`, `docs/plans/CFA4-VFX-CATALOG-001-0.1.md`, `crates/expr/README.md`.
- Kód: `crates/engine/src/gesture_ui.rs`, `crates/engine/src/control_surfaces.rs`, `crates/engine/src/commands.rs`, `crates/engine/src/keyframe_move.rs`, `crates/engine/src/mixer.rs`, `crates/engine/src/sequence_tools.rs`, `crates/engine/src/lib.rs`, `crates/project/src/keyframe.rs`, `crates/project/src/effect/vfx.rs`, `python/cfa4_qt/gesture_hud.py`, `python/cfa4_qt/panels/effect_controls.py`, `python/cfa4_qt/panels/timeline.py`, `python/cfa4_qt/panels/properties.py`, `python/cfa4_qt/panels/effects.py`, `python/tests/test_qt_gesture_ac17.py`, `python/tests/test_qt_gesture_mg5.py`.
- GitHub: `gh pr list -R ubuntuokos/CFA4-editor --state open` (2026-12-06 18:50, Europe/Budapest): 85.
