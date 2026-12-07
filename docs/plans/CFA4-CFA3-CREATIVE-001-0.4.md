# CFA4-CFA3-CREATIVE-001 – 0.4: Quick Clip, végrehajtási terv F1–F5 (3. és utolsó kiegészítés)

**Állapot:** 0.4 – JÓVÁHAGYVA (István, 2026-12-06). A szöveg a jóváhagyott md változatlan tartalma, csak ez az állapotsor változott (R1.14a).
**Indítási feltétel (István, 2026-12-06):** „a fejlesztés csak akkor kezd(ődik) meg, ha a nyitott PR-ek elérik a 60 db-ot”. Mivel a jóváhagyáskor 88 nyitott PR volt, ez azt jelenti: a fejlesztés akkor indul, amikor a `CFA4-editor` nyitott PR-jainak száma 60-ra (vagy alá) csökken. Addig az F1 sem indul.
**Tulajdonosi szabály (István, 2026-12-06):** egy alkalmazás = egy terv + legfeljebb 3 kiegészítés. A Quick Clip terve a 0.1 (#184); kiegészítései a 0.2 (#186), a 0.3 (#189) és ez a 0.4. **Több kiegészítés nem készül;** a fejlesztés ebből a négy fájlból megy, fázisonként nincs külön terv.
**Felülírja:** a 0.3 §5 „mindegyik külön terv-md és külön jóváhagyás” mondatát, és a 0.3 §6/1 kérdését (az F1 részletes terve ez a fájl). A többi 0.1–0.3 döntés (Q-1…Q-8) érvényes.
**Forrás:** `origin/main` 2026-12-06: `crates/engine/src` parancsregiszter, `python/cfa4_qt/`, `packaging/linux/`, `docs/marketing-tools.md`, `docs/gaps.md`, `docs/qt-gui.md`.

## 1. Amire építünk (már megvan, nem írjuk újra)
| Terület | Meglévő parancsok, elemek |
|---|---|
| Átirat | `transcript.generate`, `.removePauses`, `.removeFillers`, `.search`, `.select`, `.lift`, `.extract`, `.createCaptions`, `.models`, `.downloadModel` |
| Felirat | `captions.*` (add, split, merge, setText, setTimes, setStyle, export, import …) |
| Felolvasás | `tts.create`, `.preview`, `.render`, `.voices`, `.edit` (Kokoro-82M) |
| Hang | `essentialSound.generateDucking`, `speech.vadModel` |
| 9:16 | `sequence.autoReframe`, `view.socialSafeZone.*`, `export.socialDeliverables`, `sequence.checkDelivery` |
| Szöveg | `graphics.textAnimator.*` (Word by Word, Typewriter …), `markers.addBeats` |
| Export | `export.quick` (Quick Export panel, Web & Social előbeállítások) |
| Belépési minta | a Stáblista: `cfa4-qt --credits FILE` + `io.github.ubuntuokos.cfa4.credits.desktop` (saját menübejegyzés, MIME, ugyanaz a `cfa4-qt`) |

## 2. F1 – Önálló gyors mód (váz)
**Cél:** a felhasználó a teljes szerkesztő nélkül, egy ablakban készít rövid, álló videót, és a munkát egy lépésben átviheti a teljes szerkesztőbe és vissza.

**Belépés (VISION 7. alapelv, a Stáblista mintájára):**
- `cfa4-qt --quick-clip [FILE…]`: gyors mód munkaterület; FILE lehet média vagy `.fcproj`.
- Új `io.github.ubuntuokos.cfa4.quickclip.desktop` („CFA4 Gyors klip”, hu/en névvel, `Exec=cfa4-qt --quick-clip %F`, látható menübejegyzés, videó-MIME típusok „Megnyitás ezzel” listában).
- A teljes szerkesztőben: Window ▸ Workspaces ▸ Quick Clip, és „Megnyitás gyors módban” parancs.
- Külön programfájl nem készül (ugyanaz a `cfa4-qt`, mint a Stáblistánál).

**Felület (`python/cfa4_qt/quick_clip/`, új modul):**
1. Betöltés: húzd ide / Megnyitás; ha nincs projekt, új projekt jön létre 1080×1920-as sorozattal.
2. Előnézet: a meglévő monitor, alapból bekapcsolt biztonsági sávval (`view.socialSafeZone`, platformválasztóval).
3. Egysávos, egyszerűsített idővonal: vágás, törlés, sorrend; a meglévő idővonal-parancsokkal.
4. Képarány-választó: 9:16 (alap), 1:1, 4:5, 16:9, a `sequence.autoReframe` használatával.
5. Jobb oldali lépéssor: Vágás → Felirat → Hang → Export (F2–F4 tölti fel; F1-ben csak a Vágás és az Export él).
6. Export: a Quick Export panel a Web & Social előbeállításokkal, előtte automatikusan `sequence.checkDelivery`.
7. „Megnyitás a teljes szerkesztőben” gomb és parancs.

**Új parancsok (motor, `crates/engine`):** `quickClip.open`, `quickClip.newFromMedia`, `quickClip.openInEditor`, `quickClip.state` (serde, a vezérlőcsatornán olvasható). Minden UI-elem automatizálási id-t kap (`quickClip.*`).

**Projektformátum:** ugyanaz a `.fcproj`; a gyors mód a projekt metaadatában csak a „melyik sorozat a gyors klip” jelzést tárolja. Nincs saját fájlformátum.

**Átvételi feltételek (F1):**
- A1 körút-teszt: gyors mód → teljes szerkesztő → gyors mód; az idővonal (klipek, vágópontok, effektek) változatlan (pytest + Rust egységteszt).
- A2 `cfa4-qt --quick-clip --smoke --screenshot` kép Waylanden és X11-en.
- A3 a desktop-fájl a `packaging/linux/test_install.py`-ban ellenőrizve; `cfa4-doctor --strict` zöld.
- A4 minden új parancs a regiszterben, CLI-ből és vezérlőcsatornán hívható; ruff, mypy (új fájl szigorúan), pytest, `cargo xtask ci` zöld.
- A5 soha ne omoljon össze: hibás/üres médián a gyors mód hibaüzenetet ad, és fut tovább (regressziós teszt).

## 3. F2 – Felirat és 9:16 megjelenés
**Előfeltétel:** G19, a Whisper a kiadásban (modellletöltés a felhasználó jóváhagyásával, licenc rögzítve; gaps.md szerint 5–10 ó).
- Felirat lépés: `transcript.generate` → `transcript.createCaptions` egy gombbal; szerkesztés a meglévő `captions.*`-szal.
- **Karaoke felirat (G12 jelölt):** szószintű időzítés a Whisperből; új feliratstílus „szókiemelés” (a kimondott szó kiemelt színe), `captions.setStyle` új mezőjeként. Telefonra olvasható alapstílusok (nagy betű, körvonal, biztonsági sávon belül).
- **Arcalapú Auto Reframe (G12 jelölt):** YuNet (BSD-3) arcdetektálás az Auto Reframe effekt új „Arc” módjaként; a mai kiemeltség-centroid marad tartaléknak. Modell: rögzített SHA-256, licenc-sidecar, felhasználói jóváhagyással letöltve.
- Platformlista: TikTok, Instagram Reels, YouTube Shorts (ezek vannak meg ma a biztonsági sávban); a 0.2 §6/7 kérdése ezzel eldőlt, bővítés a meglévő `SafeZone`-listán át.
- **Átvétel:** szóidőzítés-teszt fixture-ön; karaoke-render pixeltesztje; arcos és arc nélküli reframe-teszt (ffmpeg-generált fixture, `target/fixtures/`); GPU-gyártófüggetlen út + CPU-tartalék (R5.3).

## 4. F3 – Klipjelöltek átiratból (helyben, Q-2)
- `quickClip.suggestClips`: az átiratból jelöltszakaszokat ad (kezdet, vég, pontszám, indoklás). Első változat **determinisztikus heurisztika**: mondathatárok, szünetek (`speech.vadModel`), hangenergia, kulcsszó-találat, célhossz (15/30/60 s). Helyi LLM csak később, a CFA4-AI_modules szabályai szerint (12 GB GPU alsó határ, VISION §5); felhő nem.
- **A pontszám bizonyíték, nem engedély:** a jelölt csak listában jelenik meg; elfogadásig nem kerül az idővonalra, és semmi nem exportálódik. Elfogadás = egy visszavonható parancs (`quickClip.applySuggestion`), előtte előnézet.
- **Átvétel:** azonos bemenetre bájtazonos jelöltlista; elfogadás egy undo-lépés; ellenséges átirat (üres, óriási, hibás időkód) nem omlasztja.

## 5. F4 – Hang: Fit-to-Clip és Quick Dub (klónozás nélkül, Q-1)
- **Fit-to-Clip** (`quickClip.fitToClip`): a `tts.create` hangját a klip hosszához illeszti. Módok: (1) korlátos beszédsebesség (pl. 0,85–1,15×), (2) rövidebb szöveg *javaslata* előnézettel és külön Alkalmazás gombbal, (3) videó nyújtása, (4) eredeti időzítés. Csendes szövegátírás tilos.
- **Quick Dub** (`quickClip.dub`): átirat → (opcionális) fordítás helyi modellel → Kokoro-hang a meglévő hangokból → igazítás a szegmensekhez → szerkeszthető hang- és feliratsáv. Hangklónozás nincs. Fordítómodell csak nyílt licenccel, felhasználói jóváhagyással letöltve; ha nincs, a lépés letiltva (fail-closed).
- Narráció alatt automatikus duckolás a meglévő `essentialSound.generateDucking`-gal.
- Látható állapotjelző a Qt6 állapotsorban, amíg beszédfeldolgozás fut (ÁTIRAT, GENERÁL, HIBA).
- **Átvétel:** Fit-to-Clip mindegyik módja tesztelve hossz-pontosságra (`Tick`-ben); dub-lánc fixture-ön végigfut; letöltött modell nélkül a gomb letiltva, magyarázattal.

## 5a. Hypit-képességek a gyors módban (István, 2026-12-06: „nézd meg, mely képességei illeszthetők be, és alkalmazd”)
**Forrás:** a `hypit-ai/hypit` README-je és LICENSE-e (2026-12-06), kódot nem olvastam. **Licenc:** módosított Apache-2.0 többletfeltételekkel: tilos a kereskedelmi újraterjesztés és a többbérlős szolgáltatás, a származékmű csak ugyanilyen licenccel adható tovább, és a név, a logó és a szerzői jogi közlés nem távolítható el. Ez **nem GPL-3-kompatibilis**, ezért kód nem kerül át (R3.2, R3.3); csak a képességeket valósítjuk meg saját Rust/Qt6-kóddal. A Hypit felhős generálása (Seedance, GPT Image, HypiHub) és a fej nélküli Chromium-render nem illeszthető be (VISION §5 helyi MI, Rust-motor).

| Hypit-képesség | Beilleszthető? | Hova | CFA4-alap |
|---|---|---|---|
| **Szóhoz horgonyzott elemek** (felirat, B-roll, effekt a szóhoz kötve, nem másodperchez; ha a szöveg változik, az időzítés újraszámolódik) | igen | **F2** | Whisper-szóidők (G19), `Tick`; új: `TextAnchor` a klip/grafika kezdetén és végén, az átirat szóazonosítójára |
| **Beszélőfüggő karaoke-felirat** (beszélőnként saját szín, színes doboz a kimondott szón) | igen | **F2** | `transcript.renameSpeaker` beszélői, karaoke-stílus (G12) |
| **Fejkövető felirat** (a felirat az arc mellett mozog) | igen | **F2** | YuNet-arcdoboz (G12), ugyanaz, mint az arcos reframe |
| **Osztott képernyős podcast/interjú-elrendezés** | igen | **F2** | Motion/Crop, `sequence.autoReframe`; új: „Osztott képernyő” elrendezés-előbeállítás |
| **Hangra szinkronizált felfedés, matricák, kommentbuborék** | igen | **F2** | `markers.addBeats`, `graphics.textAnimator.*`, Essential Graphics |
| **Egy munkafolyamat, sok változat** (horog, termék, CTA, narrátor csere; a többi változatlan) | igen | **F5** (új) | `export.batchVariants` (táblázatból), `export.socialDeliverables` |
| **Lokalizált változat** (fordítás, az időzítés újrafolyik) | igen | **F5** | szóhorgonyok (F2) + Quick Dub (F4) |
| **Cserélhető komponensek** (a házigazda cseréje a feliratok érintése nélkül) | részben | **F5** | sávok és beágyazott sorozatok; a teljes komponens/recept-rendszer a `CFA4-FINAL-PLAN` F1/F5 (recept-séma, Recipe Browser), itt nem építjük újra |
| **Referenciavideó „klónozása”** szerkeszthető munkafolyamattá | részben | **F3** (egyszerű) | jelenetvágás-felismerés + átirat + beat → sablon a gyors módban; a teljes Blueprint/recept a `CFA4-FINAL-PLAN` dolga |
| Deklaratív forrásnyelv (SVML), ügynök-skill | nem | – | a CFA4-ben a parancsréteg + MCP + a FINAL-PLAN recept-sémája ugyanezt adja; új nyelv nem kell (FINAL-PLAN H-21 G-11) |
| Felhős generálás, kódból renderelt videó Chromiummal | nem | – | felhő: VISION §5/§8; a render a saját motoré |

**Következmény a fázisokra:**
- **F2** bővül: `TextAnchor` (szóhorgony), beszélőfüggő és fejkövető karaoke-felirat, osztott képernyős elrendezés, felfedés/matrica-előbeállítások. Átvétel: a szöveg átírása után minden horgonyzott elem a szóhoz igazodik (teszt), egy undo-lépésben.
- **F3** bővül: „Sablon referenciából”, vagyis egy betöltött videóból jelenetvágások, átirat és ütemek alapján a gyors módban szerkeszthető váz készül. Nem állítjuk, hogy az eredeti projektet rekonstruáltuk.
- **F5 – Változatok és lokalizálás** (új): változattábla a gyors módban (horog, CTA, narrátor, nyelv, képarány), a meglévő `export.batchVariants` és `export.socialDeliverables` motorján; nyelvi változat Quick Dubbal (F4) és szóhorgonyokkal (F2). Átvétel: 3 változat egy forrásból, a közös részek egyszer tárolva (hivatkozással), a változatok külön exportálhatók.
- Átfedés: a recept/komponens-rendszer, a Blueprint és a közös jóváhagyási kapu a `CFA4-FINAL-PLAN`-é; a gyors mód csak használja, ha elkészül (R1.4).

## 6. Sorrend, határok
- Sorrend: F1 → F2 → F3 → F4 → F5. Az F2, az F3 és a Quick Dub a G19-re vár (átirat kell hozzájuk); az F1 és a Fit-to-Clip anélkül is elkészülhet. Az F5 az F2-re és az F4-re épül.
- Minden fázis saját PR-ban, saját task-id-vel (`QC-F1`, `QC-F2` …), Ready for review + Gazda-issue; beolvasztás csak a gazdán át.
- **Nem része:** hangklónozás, felhős szolgáltatás, publikálás/feltöltés, saját projektformátum, külön motor. (A Hypit olvasható, István 2026-12-06; kódja a licence miatt nem kerül át.)
- Átfedés: a G12 két jelöltje (karaoke, arcos reframe) itt valósul meg; ha más projekt már dolgozik rajtuk, azt a PR-ban jelzem, és ott nem dolgozom tovább (R1.4).
- Becslés: óraszámot nem adok (nincs mérési alapom); a G19 a gaps.md szerint 5–10 ó.

## 7. Jóváhagyás
Egyetlen kérdés: jóváhagyod-e a 0.4-et („jóváhagyva” / „mehet”)? Jóváhagyás után a fájl változatlan tartalommal `docs/plans/CFA4-CFA3-CREATIVE-001-0.4.md` néven PR-ba kerül, és az F1 fejlesztése indulhat.
