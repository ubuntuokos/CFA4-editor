# CFA4-CFA3-CREATIVE-001 – 0.2

**Állapot:** 0.2 – JÓVÁHAGYVA (István, 2026-12-06). A szöveg a jóváhagyott md változatlan tartalma, csak ez az állapotsor és a cím változott (R1.14a). A 0.1 (#184) szövegét nem módosítja; csak kiegészíti. A 6–11. nyitott kérdés a jóváhagyás után is nyitott; fejlesztés nem indul belőle (R1.1, R1.2a).
**Új forrás (István, 2026-12-06):** `ubuntuokos/Final-Architecture-v3.0` (saját repó). Csak olvastam, nem írtam bele; abból átvett szöveg nincs, csak ötletek és hivatkozások (a szöveg átvétele esetén R3.1 szerinti nyilvántartás kellene). A `hypit-ai` szervezetet nem olvastam; a repóban a „hypit" szó egyetlen fájlban sem szerepel (ellenőrizve).
**Módszer:** a repó 3159 fájljából a QuickClip-, felirat-, kreatív-munkafolyamat- és donor-dokumentumokat olvastam (`docs/shared-voice-quickclip-final-plan-2026-10-04.md`, `docs/github-video-editor-and-clip-donor-curation-2026-09-28.md`, `docs/FA3-CREATIVE-PROJECT-WORKFLOW-FLOVA-PATTERNS-2026-09-26.md`, `README.md`, `canonical/assessments/FA3-VOICE-QUICKCLIP-REUSE-ASSESSMENT-2026-10-04.json`). A forráskódot és a további ~3000 fájlt (workflow-k, szerződések, evidencia) nem néztem át.

## 1. Fő felismerés: ez a 0.1 „elveszett váza"
Az FA3-ban a **QuickClip** önálló alkalmazás (`.fa3clip`), amely „gyors, rövid formátumú szerkesztésre" való, és a teljes Video Editorba **teljes, szerkeszthető átadással** viheti a munkát (idővonal, klipek, feliratok, reframe, hang, stílus, eredet). Ez egybevág István 2.2 pontosításával (önálló funkció, közös projektformátum, átvihető munka). A 0.1 §2.1–2.2 tehát az FA3 QuickClip CFA4-es megfelelője. A pontos CFA3-eredeti szöveg továbbra sem áll rendelkezésre, ezt nem állítom róla.

## 2. Amit az FA3-ból érdemes átvenni (ötlet szinten, Rust-ban, tiszta szobában)
### 2.1 QuickClip munkafolyamat (a donor-összefoglalóból)
`betöltés → átirat → pontozott szegmensjelöltek → beszélő-/arckövető keretezés → felirat/hang/stílus → emberi előnézet → export VAGY teljes szerkeszthető átadás a teljes szerkesztőnek`.
- **A pontszám bizonyíték, nem engedély:** az automatikus jelölt-rangsor soha nem publikál és nem ír felül; mindig emberi előnézet és külön jóváhagyás kell. (Illik a CFA4 „soha ne omoljon össze / kiszámíthatóság" elvéhez.)
- **Átvitel veszteség nélkül:** gyors mód → teljes szerkesztő úgy, hogy idővonal, klipek, feliratok, reframe, hang, stílus és eredet megmarad. Erre a CFA4-ben a közös projektformátum (0.1 §2.2) a megoldás; átvételi feltétel lehet egy „körút-teszt" (gyors → teljes → vissza, bájtazonos idővonal).
- **Determinisztikus EDL / idővonal-diff:** minden gépi szerkesztési javaslat előbb próbafuttatás + vizuális különbség + kifejezett jóváhagyás + visszavonás (undo) + eredet. A CFA4-ben ez a „minden parancs" elvből (id, enabled, run) már adott; hiányzik a javaslat → előnézet → alkalmazás lépés a gyors módban.
- **Szerkesztési munkamenet története/pillanatképek** (undo, snapshot): a CFA4 parancsrétege és undo-ja megvan; csak a gyors módra kell kivezetni.

### 2.2 Hang és felirat a gyors módban
- **Fit-to-Clip** (szöveg → hang illesztése a klip hosszához): 4 mód: korlátos beszédsebesség-állítás; rövidebb szöveg *javaslata* előnézettel és kifejezett Alkalmazással; videó nyújtása; eredeti időzítés megtartása. **Csendes szövegátírás tilos.**
- **Quick Dub:** átirat → beszélő-szegmentálás → opcionális fordítás → hangprofil-leképezés → TTS → igazítás → szerkeszthető keverés. (A CFA4-ben Kokoro TTS és a `crates/speech` megvan; a dub-lánc és a beszélő-szegmentálás hiányzó darab, a hangklónozás jogi/hozzájárulási kapuk miatt külön döntés.)
- **Zenei duckolás** a narráció alatt; **szerkeszthető hang- és feliratsáv** a generált hangból (az átirat–időkód eredet megmarad).
- **Látható hangtevékenység-jelző** (HALLGAT, FELVESZ, ÁTIRAT, GENERÁL, BESZÉL, BLOKKOLT, HIBA): a háttérben futó/ügynök által indított beszéd nem lehet rejtett. A Qt6 állapotsorba illik.

### 2.3 Rövid, álló (9:16) formátum – a donorlista (FA3 §„Selective implementation")
Az FA3 ugyanazokat a donorokat nevezi meg, mint a 0.1 §5a, és újakat ad. Mindegyik csak ötlet, a licenc F0-ban igazolandó (R4.3):
| Ötlet | FA3-donor (címke) | Megjegyzés a CFA4-hez |
|---|---|---|
| beszélő-/arcalapú függőleges keretezés | OpenShorts (MIT), AutoClip két változata (MIT) | beágyazott modellek, betűtípusok, ffmpeg-build licence külön vizsgálandó |
| átirat-alapú klipjelölt + emberi átnézés | AutoClip, AI YouTube Shorts Generator (MIT) | forrásmédia jogai a felhasználóé |
| hosszú VOD → klip, folytatható átírás/javítás | HotClip (**AGPL**) | csak minta; kód tilos (R3.2) |
| átirat/csend/felirat alapú helyi vágás, determinisztikus EDL | dawn-cut (MIT) | MCP-része kísérleti, nem érdekes |
| típusos, visszavonható parancsok / ügynök-eszközkatalógus | MakeMyClip Editor (MIT; a becsomagolt FFmpeg GPL), OpenChatCut (**AGPL**) | a CFA4 parancsrétege + MCP már ezt adja; csak minta |
| kimeneti tervező/építő/ellenőrző szerepek | CaroCut (licenc NOASSERTION, **Remotion külön kereskedelmi**) | forráskód-átvétel tiltott |
| Recut, ClipTalk | licenc NOASSERTION | forráskód-átvétel tiltott |
- A FA3 szerint **az MIT forráskód-címke nem licencel beágyazott modellt, betűtípust, stock-assetet, ffmpeg-buildet** → ez ugyanaz a szabály, mint R4.2/R4.5. Átvétel előtt: SPDX a pontos SHA-n, függőségek, attribúció.
- **A tárolóban az AGPL/NOASSERTION donor nem forráskód-forrás.** (R3.2; AGPL csak különálló, opcionális, sandboxolt workerként.)

### 2.4 Kreatív projekt-munkafolyamat (Flova-minták, 2026-09-26)
Adaptálható ötletek a CFA4 szintjére: tartós projekt-specifikáció eredetjelzéssel; történet/felvétel/storyboard/média kapcsolatgráf; **függőség-tudatos, hatókörös újragenerálás** (a nem érintett csomópontok megmaradnak); emberi jóváhagyás zárolt/jóváhagyott elemhez nyúló változásnál; szerkesztői átadás OTIO-n/parancsfelületen, **nincs natív projektfájl közvetlen módosítása**. Ezek inkább a nagyobb „kreatív stúdió" irány elemei; a gyors mód MVP-jéhez nem szükségesek.

## 3. Szűrés a 0.1 §3 négy feltétele szerint (az `origin/main` `docs/gaps.md` alapján)
| Jelölt | Fedés a CFA4-ben | Erősíti/hiányt pótol? | Javasolt besorolás |
|---|---|---|---|
| Szavankénti kiemelésű (karaoke) felirat | **G12 jelölt** (`gaps.md`: „Word Highlight captions"), a szószintű időzítés a helyi Whisperből (`crates/speech`, G19) | igen, telefonra olvasható felirat | **meglévő jelöltre épül**, nem új |
| Arcalapú Auto Reframe (smart zoom) | **G12 jelölt**: ma klasszikus kiemeltség-centroid, YuNet (BSD-3) arcdetektálás tervezve | igen, a 9:16 magja | **meglévő jelöltre épül**, nem új |
| Hátterelválasztás / átlátszó háttér | G12 jelölt (RVM GPL-3 / MODNet Apache-2) | közvetett | meglévő |
| Platformprofilok (méret, hossz, kódolás, biztonsági sávok) | nem találtam `gaps.md`-ben (G13 Delivery formats külön vizsgálandó) | igen | **valószínűleg új, F0-ban ellenőrizendő** |
| **Önálló gyors mód** (egyszerűsített belépési pont, közös projekt) | nincs | igen, a 0.1 §2.2 lényege | **új: ez a CREATIVE-001 fő tárgya** |
| Klipjelölt-pontozás átiratból + emberi átnézés | nincs | igen | **új** |
| Quick Dub (beszélő-szegmentálás + fordítás + TTS) | részben (Kokoro, Whisper) | igen | **új összeállítás**, hangklónozás nélkül kezdhető |
| Fit-to-Clip (szöveg→klip hossz) | nincs | igen | **új, kicsi** |
| Javaslat → előnézet → alkalmazás a gyors módban | a parancsréteg adott | közepes | **új UI-réteg** |

Fontos: a CFA4-ben a hiány nagyobb része **már jelölt a G12-ben**; a CREATIVE-001 értéke az **önálló, gyors belépési felület és az ezeket összekötő munkafolyamat**, nem új AI-képességek.

## 4. Tervezési elvek, amelyeket az FA3-ból érdemes megtartani
1. **Nincs második hatóság:** a gyors mód ugyanazt a parancsréteget, motort, útválasztót (`cfa4-route`), projektformátumot használja (nincs külön szerkesztő, ütemező, MCP-kapu).
2. **Fail-closed kapuk:** jog, hozzájárulás, erőforrás: hiány esetén letiltás, nem csendes tartalék.
3. **CPU-only alap, 0..N gyorsító**, gyártósemleges (R5.3). A kijelző-GPU nem kerül automatikusan MI-használatra.
4. **Nincs csendes generálás, távoli feltöltés vagy közzététel;** a felhős szolgáltatók (Gemini, ElevenLabs stb.) kívül maradnak (VISION §8, helyi-első).
5. **Minden bemenet ellenséges:** videó, metaadat, felirat, URL, prompt: sandboxolt feldolgozás (R2.4).
6. **A statikus bizonyíték nem futásidejű PASS:** a CFA4-ben is külön kapu a valós gépen mért állapot (R6.3, R1.15 a kihagyott fizikai tesztekre).

## 5. Javasolt fázisolás (becslés nélkül; óraszám nincs adatom)
- **F0 – hiányelemzés és licenc:** a §3 „valószínűleg új" sorainak ellenőrzése a `gaps.md`, `qt-parity.md`, G13 és a Shotcut-/Kdenlive-tervek ellen; a donorlicencek SPDX-igazolása; a Videó-6 / Hang-2 átfedés tisztázása.
- **F1 – önálló gyors mód váza:** belépési pont, egyszerűsített Qt6-felület, közös projektformátum, gyors → teljes szerkesztő átvitel körút-teszttel.
- **F2 – 9:16 kimenet:** platformprofilok, biztonsági sávok az előnézetben, a G12 reframe és karaoke-felirat bekötése.
- **F3 – klipjelöltek:** átirat-alapú pontozás, emberi átnézés, jóváhagyás.
- **F4 – hang:** Fit-to-Clip, duckolás, Quick Dub (klónozás nélkül).

## 6. Nyitott kérdések (a 0.1 §5 megmarad; újak)
6. Elfogadod-e a §1 azonosítást (a CFA3 „quick clip szerkesztő váza" = FA3 QuickClip), vagy az eredeti terv másról szólt?
7. Melyik platformok (TikTok, Shorts, Reels…) és milyen profilok legyenek az F2-ben?
8. Quick Dub és hangklónozás: a klónozás (hozzájárulás/visszavonás kapukkal) kimarad-e az első körből? (Javaslat: igen.)
9. A klipjelölt-pontozás hol fusson: csak helyi modell/heurisztika, vagy a későbbi G-sorok szerinti helyi LLM? (Felhő: nem.)
10. A §3 „új" besorolású elemek átvihetők-e külön gaps-sorként a `docs/gaps.md`-be (az R1.10 szerint csak saját sorként)?
11. A 0.1 §4 Videó-6 „két nyílt vágóprogram": az FA3 szerint OpenCut és a donorlista programjai jöhetnek szóba; megfelelnek-e?

## 7. Következő lépés
Jóváhagyás (kifejezett „jóváhagyva" / „mehet") után: a fájl a `docs/plans/CFA4-CFA3-CREATIVE-001.md` 0.2-es változataként új PR-ban kerül be (változatlan tartalommal, R1.14a); a #184 (0.1) addig érintetlen. Jóváhagyás nélkül fejlesztés nem indul.
