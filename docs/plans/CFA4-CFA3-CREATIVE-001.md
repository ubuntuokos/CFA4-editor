# CFA4-CFA3-CREATIVE-001 – újraírás, 0.1 vázlat

**Állapot:** 0.1 – JÓVÁHAGYVA (István, 2026-12-06). A szöveg a jóváhagyott md változatlan tartalma, csak ez az állapotsor változott (R1.14a). A §5 nyitott kérdései a jóváhagyás után is nyitottak; fejlesztés nem indul belőle (R1.1, R1.2a).
**Miért újraírás:** az 1.2-es tervezet (2026-11-11) az `claude/cfa3-creative-studio-sources` ágon volt, amely a régi tárolóval megszűnt. Az eredeti sem volt jóváhagyott.

## 1. Forrásrend (mit használtam, mit nem)
- Használtam: a CFA4-editor tároló hivatkozásait (§2), és István 2026-12-06-i megjegyzéseit.
- **Nem olvastam** a `github.com/hypit-ai` szervezetet. István szerint ebből a linkből épült fel az eredeti terv, de a `CFA4-FINAL-PLAN` H-19/H-20 (István, 2026-12-06) a Hypit kódját korlátozó licenc miatt tiltott olvasmánynak (tiszta szoba) jelöli. István a kártyán a „nem olvasom, váz a repóból” opciót választotta.
- A CFA3 eredeti terveinek szövege a tárolóban nincs (MISSING_SOURCE, lásd `SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md` S6, AC-22). Hiányzó forrást nem pótolok kitalált követelménnyel.

## 2. Ami a tárolóból biztosan tudható
Egyetlen közvetlen forrás: `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001.md` 161. sor. Eszerint a tervezet:
- 1.2, 2026-11-11, „tulajdonosi jóváhagyásra vár”, nem fedés.
- **Videó-6** „Képességfelmérés: mit tud még két nyílt vágóprogram”. Célja rokon a Shotcut-adaptációs tervvel (egyeztetendő).
- **Hang-2** „Hangszerkesztő” (hullámforma, spektrum, sávok), 150–280 óra, Qt6-ra vár. Az SC-3/F9 (csatornánkénti hullámforma, 12–24 óra) részben átfed vele.
- A Shotcut-terv F0.3 szerint egyetlen CFA3-eredetű jelölt sem maradt az F1–F13-ból; az SC-3 és Hang-2 átfedését a tulajdonosnak/koordinátornak kell eldöntenie (coordination §2.8).

### 2.1 István pontosítása (2026-12-06)
Az eredeti terv **egy gyors klip-szerkesztő (quick clip editor) váza** volt. Ez összefér a Videó-6 és Hang-2 elemekkel: gyors, kis felületű vágás-előkészítés. Célja (István): **gyors videóvágás TikTok és hasonló platformokhoz** (rövid, álló formátumú tartalom), **főleg mobiltelefonos megjelenéshez** (a kimenet nézete telefonon: 9:16, biztonsági sávok, olvasható felirat kis kijelzőn). Hogy a váz pontosan mit tartalmazott, innen nem derül ki.

### 2.2 István pontosítása: önálló funkció (2026-12-06)
A quick clip szerkesztő **önálló funkció a CFA4-en belül**: a lényege a gyors kezelhetőség. A felhasználónak **nem kell a teljes CFA4-funkciókészletet használnia**, mégis hatékonyan, gyorsan készíthet videót (CapCut-alternatíva szemlélet). István szerint az eredeti tervben CapCut-alternatívák is szerepeltek; ezek listája a tárolóból nem állítható helyre (**NYITOTT**). Tervezési következmények (javaslat, jóváhagyásra): önálló belépési pont és egyszerűsített Qt6-felület; a motort a meglévő parancsrétegen át használja (nincs külön motor); a teljes szerkesztő és a gyors mód közös projektformátumot használ, hogy a munka átvihető legyen.

## 3. Cél (István, 2026-12-06)
Csak az az elem érdekes, amely **erősíti a CFA4-et és hiányzó képességet pótol**. Minden jelölt belépési feltétele:
1. nincs fedésben meglévő CFA4-képességgel (`docs/gaps.md`, `docs/qt-parity.md`, a Shotcut-/Kdenlive-tervek);
2. saját Rust-kóddal valósul meg, tiszta szobában; kód vagy korlátozó licencű forrás nem kerül át (R3.1–R3.2);
3. Qt6 GUI-ba kerül (R5.7), parancsként, automatizálási id-vel;
4. mért teljesítményigény (R5.4/R5.5).

## 4. Hatókör-jelöltek (a tárolóból levezetve; mind NYITOTT)
| Jelölt | Forrás | Állapot |
|---|---|---|
| Videó-6 képességfelmérés (két nyílt vágóprogram) | Shotcut-terv 161. sor | **NYITOTT: melyik két program?** |
| Hang-2 hangszerkesztő (hullámforma, spektrum, sávok) | uo. | **NYITOTT: mi hiányzik az F9/SC-3 után?** |

## 5. Nyitott kérdések (nem találtam ki választ)
0. Mi a hatókör a rövid, álló (9:16) formátumhoz: automatikus képkivágás/reframe, feliratok, gyors vágás, platformprofilok (méret, hossz, kódolás), export? Melyik platformok? Mi hiányzik ehhez a CFA4-ből (a meglévő idővonal és Source Monitor mellett)?
1. Melyik két nyílt vágóprogram a Videó-6 tárgya? (A hypit-ai szervezetet István az egyik forrásként említette; a másik ismeretlen.)
2. Mi a hypit-ai anyagból az az elem, amit István a hiányzó képességnek tart? Ha István leírja szavakban, a leírásból tiszta szobában dolgozom; a kód olvasását nem kérem.
3. Hang-2: a spektrum és a sávok felülete mennyiben ütközik a meglévő hangszerkesztéssel és az F9-cel?
4. Becslés: a 150–280 óra csak a Hang-2-re vonatkozott, a többinek nincs adata.
5. Az 1.2 szám és a 2026-11-11 dátum megőrzendő-e, vagy az új terv 0.1-ről indul? (Javaslat: 0.1.)

## 5a. Donorjelöltek (István kérése, 2026-12-06; csak README-szintű felmérés)
Módszer: webes keresés + a tárolóoldalak README-je. **Kódot nem olvastam**, a LICENSE-fájlt nem ellenőriztem. Az állítások a tároló oldalán megjelenő licenccímkén alapulnak (R4.3: bizonytalan licenc nem kerül be; a licencet F0-ban igazolni kell). Mindegyik MIT, vagyis GPL-3-kompatibilis (R3.3), de a CFA4 elve szerint ötletként, saját Rust-kóddal valósul meg; kód átvétele esetén fejléc és átvett-kód nyilvántartás (R3.1).

| Donor | Licenc (a címke szerint) | Mit adna (README szerint) | Megjegyzés |
|---|---|---|---|
| [AutoClip](https://github.com/artbyjazi/autoclip) | MIT | beszélőkövető 9:16 reframe (MediaPipe), 4 felirat-stílus (libass), kiemelés-keresés LLM-mel, 3 képarány | helyi; betűtípusai SIL OFL (nem kerülhetnek a repóba, R4.5); pyannote-modellek kapuzott licencűek; LLM-szolgáltatók felhősek (VISION §8) |
| [OpenClip](https://github.com/aionixos/openclip) | MIT | arckövetéses 9:16 reframe, elrendezés-felismerés (podcast, panel…), hangenergia-alapú beszélőkövetés, helyi futás | Python+Next.js; Whisper, MediaPipe, FFmpeg; opcionális felhős LLM |
| [FynCut](https://github.com/iyashjayesh/FynCut) | MIT | 16:9 → 9:16 dinamikus követés, szavankénti kiemelésű (TikTok-stílusú) feliratok | **felhős függőségek** (Gemini, Modal, S3, Inngest, Resend): csak a felirat- és követési ötlet érdekes; infrastruktúra nem |
| [OpenCut](https://github.com/OpenCut-app/OpenCut) (CapCut-alternatíva) | MIT (a tárolóoldal szerint, 100k csillag) | „ingyenes, nyílt videószerkesztő webre, asztalra és mobilra”; tervezett: plugin-first architektúra, szerkesztő-API, MCP-szerver, fej nélküli (headless) mód. Kezelhetőségi minta | **újraírás alatt**, Rust-maggal; a használható változat az `opencut-classic` (licencét nem igazoltam); külső közreműködést még nem fogad; origin: István jelölte meg (2026-12-06) |
| Shotcut (a repóban már tervezett, `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001`) | GPL (a meglévő terv szerint) | 9:16 videómód és Crop: Source szűrő mint viszonyítás | képességfelmérés, nem donor |

**Nem donor:** a hypit-ai (tiltott olvasmány, FINAL-PLAN H-19/H-20). Egyéb találatok (OpenShorts, OpenClipper, Vertigo, Bloom Clipper, ShortsStudio) licencét nem igazoltam; F0-ban vizsgálandók.

**Hiányképesség-hipotézisek a CFA4-hez** (mind nyitott, §6 szerint ellenőrizendő a `docs/gaps.md` ellen): automatikus 9:16 reframe beszélő-/arckövetéssel; platformprofilok (méret, hossz, kódolás); szavankénti kiemelésű feliratstílusok telefonra; biztonsági sávok az előnézetben.

## 6. Következő lépés
Jóváhagyás és a §5 válaszai után 0.2: jelöltenkénti hiányelemzés a `docs/gaps.md` és `qt-parity.md` ellen. Jóváhagyás nélkül a fájl nem kerül a `docs/plans/` alá.
