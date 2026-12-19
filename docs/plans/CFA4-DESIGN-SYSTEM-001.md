# CFA4-DESIGN-SYSTEM-001 – A Qt6-felület tervezési rendszerének kinyerése és új tervezési rendszer (1.3)

> **Állapot:** az **1.3** (nyelvi modulok, fordítások és terjesztési csomagok: új §10, a DS4–DS6 sorok bővítése, új döntések D-DS7 és D-DS8) **jóváhagyva** – István, 2026-12-19: „jóváhagyva, D-DS7: mind a 32, D-DS8: a javaslat szerint” (R1.2a). Az alábbi állapotjegyzet az 1.2-ig érvényes.
>
> **Korábbi állapot:** az **1.2** („Felület mérete” beállítás 7–24 pt-os tartománnyal, betűméret-egységek javítása) **jóváhagyva** – István, 2026-12-12: „jóváhagyom véglegesítsd” (R1.2a); a **D-DS6** (legkisebb felirat 13 pt-on) döntése: **10 pt** (István, 2026-12-12: „D-DS6: 10 pt”). Az 1.0 **jóváhagyva** – István, 2026-12-12: „jóváhagyom véglegesítsd mehet a fejlesztés” (R1.2a). Az új projekt
> felvétele a projektjegyzékbe ugyanezzel a jóváhagyással történt (R1.14b). Az **1.1** (közérthető összefoglaló a terv
> elején, és a D-DS1–D-DS5 döntések rögzítése) **jóváhagyva** – István, 2026-12-12: „jóváhagyva, véglegesítsd mehet”. A D-DS1–D-DS5 döntéseket István 2026-12-12-én
> meghozta: „1a, 2a, 3a, 4a, 5a” (mind a javaslat szerint, §6).
> **Dátum:** 2026-12-12 · **Kérte:** István (ubuntuokos) · **Alap:** CFA4 `main` @ `fc879c54`.
> **Olvasott források:** `VISION.md`, `docs/coordination.md`, `AGENTS.md`, `CLAUDE.md`, `docs/qt-gui.md`, `docs/ui-parity.md`,
> `docs/plans/README.md`, `docs/plans/CFA4-QT6-UI-ELEMZES-001-0.1.md`, `python/cfa4_qt/theme.py`, `crates/ui-egui/src/theme.rs`, `assets/fonts/`.

## Röviden, a tulajdonosnak

**Miről szól?** A program kinézetének értékei (színek, betűméretek, térközök, lekerekítések) ma szét vannak szórva:
kb. 40 fájlban, 321 helyen vannak beírva (DS0-leltár, §9.2). A projekt ezeket **egy helyre gyűjti**, és erre építve
egy **saját CFA4-kinézetet** ad.

**Mit látsz belőle a képernyőn?**

| Szakasz | Mi történik | Látható változás |
|---|---|---|
| DS0 | Leltár: hol vannak beírt színek, méretek | nincs |
| DS1 | A színek és méretek egy helyre kerülnek | nincs (ellenőrizve: a képernyőkép bájtra azonos) |
| DS2 | A gombok, mezők, menük stílusa is innen jön | nincs |
| DS3 | A panelek (idővonal, mixer, monitorok…) is innen veszik a színeiket | nincs, vagy alig (pl. két majdnem azonos piros eggyé válik; a PR-ban listázva) |
| DS4 | Gépi őr: új beírt szín nem kerülhet a kódba; olvashatósági (kontraszt-) teszt | nincs |
| DS5 | **Új, saját CFA4-kinézet** | **igen**, de csak ha a menüben kiválasztod (D-DS1) |
| DS6 | **„Felület mérete” beállítás**: az alapbetűméretet **7 és 24 pont között** állítod (1 pontos lépésekkel), az összes többi betű, térköz és vezérlő ehhez arányosan igazodik (50 vagy 65 colos monitorhoz) | **igen**: új beállítás a Beállítások ▸ Megjelenés alatt; alapértéke 13 pt (a mai méret), így semmi sem változik, amíg nem állítod |

**Miért jó ez?** Ma egy új téma csak részben tudná átszínezni a felületet, mert a panelek harmada saját színeket
használ. Az átrendezés után egy téma mindent egységesen átszínez, és a gép figyeli, hogy ez így is maradjon.

**Mi nem változik?** Az egui-szerkesztő, a betűtípusok (Inter, JetBrains Mono, Noto Serif), a CFA4-logó, az ikonok,
a funkciók.

**Nyelvek és csomagok (1.3).** A programnak ma 34 nyelvi katalógusa van. Minden új felirat (az új téma neve, a „Felület mérete”
beállítás neve) fordítást kér, különben a tesztek elbuknak (24 katalógusban kötelezően). A telepíthető csomagok (tar/`.deb` és
Flatpak) a Python-könyvtárat egészében másolják, ezért az új `design/` mappa magától bekerül; ezt eddig nem ellenőriztük, a terv most
beírja. Új: a téma és a méret beállítás a motort is érinti (kis Rust-rész). A két új kérdésre (D-DS7, D-DS8) válaszoltál (§6).

**A döntéseid** (2026-12-12, „1a, 2a, 3a, 4a, 5a”; részletesen: §6):

| # | Kérdés | Döntés |
|---|---|---|
| D-DS1 | Az új CFA4-kinézet csak **választható** legyen a menüben, vagy ez legyen az **alapértelmezett**? | **választható**; a mai marad az alap |
| D-DS2 | **Maradhatnak-e a mai témák színei?** Ezeket a Premiere képernyőképeiről mérték. Az R4.1 tiltja az Adobe-anyagok „ihletett” másolatát; a szín nincs a felsorolt anyagok között, de a szigorúbb olvasat szerint kérdéses. | **maradhatnak**; az új CFA4-kinézet semmit nem vesz át belőlük |
| D-DS3 | Ha egy mai színpár nehezen olvasható, **javítsuk** (a mai kinézet is változik), vagy csak az „akadálymentes kontraszt” kapcsolót tegyük jobbá? | **a kapcsolót javítjuk**, a mai témák maradnak |
| D-DS4 | Kell-e a színeket **más programnak** (pl. Figma) kiadni? | **most nem** |
| D-DS5 | Kell-e **„kényelmes”** változat (nagyobb gombok, érintőképernyő)? | ~~most nem~~ **megváltozott (2026-12-12, István, a 50 colos monitor miatt):** nem külön változat, hanem **„Felület mérete” beállítás** (DS6): alapbetűméret 7–24 pt. A „kényelmes” téma külön nem készül. |
| D-DS6 | Mekkora legyen a **legkisebb betűméret az alapértéken (13 pt)**? Ma 7–9 pt-os feliratok is vannak (mérők, idővonal). | **10 pt** (a 7–9 pt-os feliratok 10 pt-ra emelkednek; ez látható változás a mai témákban is). Az alapbetűméret csökkentésekor semmilyen felirat nem lesz 7 pt-nál kisebb. **Döntés: 10 pt** (István, 2026-12-12). |

A D-DS1–D-DS4 döntések megvannak. A D-DS5 megváltozott (DS6), a D-DS6 (legkisebb betűméret) döntése: **10 pt**; a DS2–DS5 sorrendje a beolvasztásokon múlik (§9.1).

A terv további része a fejlesztőknek szól.

## 1. Cél és hatókör

**Cél:** a Qt6-felület (`python/cfa4_qt/`) ma szétszórt kinézeti értékeit (színek, betűméretek, térközök, lekerekítések,
animációs idők) **egyetlen, dokumentált, tesztelt tervezési rendszerbe** gyűjteni, és erre építve egy **saját CFA4-kinézetet**
(új témát) adni, amely a jelenlegi témák mellett választható.

**Hatókör:**
- tokenek (alap- és szemantikus szint) egy Python-csomagban, a jelenlegi `theme.Tokens` API-val visszafelé kompatibilisen;
- a stíluslap (QSS) és a paletta generálása a tokenekből;
- a panelek kódba égetett értékeinek átállítása tokenekre;
- gépi őr, hogy új kódba égetett szín ne kerüljön be;
- kontrasztteszt (WCAG 2.1 AA) minden témára;
- egy új, saját CFA4-téma (D-DS1 szerint);
- fejlesztői leírás: `docs/design-system.md`.

**Nem hatókör:**
- az egui-szerkesztő (`crates/ui-egui/`): befagyasztva, csak hibajavítást kap (VISION 1., R5.7); a `theme.rs` nem változik;
- új betűtípus-fájl (R4.5): a meglévő Inter, JetBrains Mono, Noto Serif marad;
- a CFA4-logó és az `assets/cfa4/` (R4.4): változatlan;
- ikonkészlet-csere: külön projekt lenne;
- új panel vagy funkció.

## 2. Kiinduló állapot (felmérés a `fc879c54`-en)

| Terület | Mit találtam | Hol |
|---|---|---|
| Színtokenek | 55 nevesített szín, három téma (Darkest, Dark, Light), kiemelőszín- és akadálymentes-kontraszt-réteg (`with_appearance`) | `python/cfa4_qt/theme.py` |
| Az értékek eredete | „Premiere »Darkest« UI-jából mérve” (a docstring és `crates/ui-egui/src/theme.rs` 3. és 154. sora szerint) | ld. D-DS2 |
| Kódba égetett színek | 37 fájlban van `#rrggbb` a `theme.py`-n kívül; a legtöbb: `panels/timeline.py` (37), `panels/info.py` (11), `panels/credits_workspace.py` (8) | `python/cfa4_qt/panels/` |
| `QColor(...)` hívások | 254 db; a legtöbb: `timeline.py` (44), `project.py` (21), `mixer.py` (17), `lumetri.py` (16) | panelek |
| Szemantikus, de nevesítetlen színek | pl. `#e08a6a` (8×), `#d04040`, `#c83c3c`, `#d8503f` (hiba/figyelmeztetés változatai), `#d9a33a`, `#c8961e`, `#ffd54a` (sárga árnyalatok), `#8f6fd8` | panelek |
| Stíluslapok | 150 `setStyleSheet` hívás; a központi QSS a `theme.style_sheet()` | panelek + `theme.py` |
| Betűméret | **pontban** (`setPointSize`, 38 hely: 7–16 pt; 1 pt = 1,33 px 96 DPI-n) és **képpontban/pontban vegyesen** a QSS-ben (`font-size`, 17 hely: 10–14 px/pt); skála nélkül. A legkisebbek: 1× 7 pt, 3× 8 pt, 7× 9 pt (mérők, idővonal-feliratok). Saját méretezési beállítás nincs. | panelek |
| Térköz, lekerekítés | `padding` 1–12 px, `border-radius` 2, 3, 4, 6, 8, 13 px, skála nélkül | panelek |
| Betűtípusok | Inter (Regular, Medium, SemiBold, Bold, Italic), JetBrains Mono, Noto Serif – mind OFL, attribúcióval | `assets/fonts/` |
| Téma-hozzáférés | 48 fájl olvassa a `theme.current()`-et (ez jó alap: a migráció nem igényel architektúraváltást) | panelek |
| Tesztek | témára/kontrasztra nincs külön teszt | `python/tests/` |

**Következtetés:** a rendszer váza megvan (`Tokens` + `current()`), de csak a színekre, és csak a központi elemekre. A panelek
kb. harmada saját értékekkel dolgozik, ezért egy új téma ma nem tudná következetesen átszínezni a felületet.

## 3. Javasolt felépítés

Három szint, a Qt6-felületen belül (`python/cfa4_qt/design/`):

1. **Alaptokenek** (`primitives.py`): nyers skálák, név szerint, jelentés nélkül.
   - színskálák (szürke 0–1000, kék, piros, narancs, sárga, zöld, lila – 10-10 lépcső);
   - térköz: 2, 4, 6, 8, 12, 16, 24 px (`space.xxs` … `space.xl`);
   - lekerekítés: 0, 2, 3, 4, 8 px, `full`;
   - tipográfia **pontban** (az 1.0–1.1 tévesen „px”-et írt): 10, 11, 12, 13, 14, 16, 20 pt; az alapértéken (13 pt), a „Felület mérete” (DS6) szorzójával; súlyok: Regular, Medium, SemiBold; családok: UI (Inter), mono (JetBrains Mono), szerif (Noto Serif);
   - mozgás: 120 ms (az egui `ANIMATION_TIME` értéke), 200 ms; egy easing-görbe.
2. **Szemantikus tokenek** (`tokens.py`): mit jelent a szín. A mai 55 `Tokens`-mező ide kerül **változatlan néven**, kiegészítve a hiányzókkal:
   `status.error`, `status.warning`, `status.success`, `status.info`, `label.*` (klipcímke-színek), `text.on_accent`
   (ma beégetett `#ffffff`), `focus_ring`, `overlay.scrim`. Témánként (Darkest, Dark, Light, új CFA4-téma) egy-egy leképezés az alaptokenekre.
3. **Komponens-szint** (`qss.py`, `widgets.py`): a QSS-generátor és kis segédfüggvények (`styled_button(kind)`, `badge(status)`,
   `section_header()`), hogy a panelek ne írjanak saját stíluslapot.

**Visszafelé kompatibilitás:** a `theme.py` megmarad vékony homlokzatként (`current()`, `Tokens`, `palette()`, `style_sheet()`,
`with_appearance()`, `tokens_from_prefs()`), így a 48 hívó fájl a migráció előtt is működik.

**Egy forrás:** a tokenek Python-adatként élnek (nem külön JSON/TOML), mert csak a Qt6-felület használja őket; gépi export
(`design-tokens.json`) csak akkor készül, ha a D-DS4 kéri.

## 4. Szakaszok és átvételi feltételek

Minden szakasz külön PR, friss `main`-ből (R1.5, R1.6). Minden PR előtt: `cargo xtask ci`, `ruff`, `mypy`, `pytest`
a `.venv/bin/`-ből (R6.1, R6.6); bizonyíték a szűretlen napló (R6.3).

| Szakasz | Tartalom | Átvételi feltétel | Becslés |
|---|---|---|---|
| **DS0 – Leltár** | gépi leltár a kódba égetett értékekről (fájl, sor, érték, javasolt token); gépi adatként: `docs/plans/CFA4-DESIGN-SYSTEM-001/inventory.json` | minden `#rrggbb`, `QColor(r,g,b)`, `font-size`, `padding`, `border-radius` előfordulás szerepel; a javasolt token mezője kitöltve vagy „egyedi, indokolt” | 2–3 h |
| **DS1 – Tokencsomag** | `design/primitives.py`, `design/tokens.py`; a három mai téma **ugyanazokkal az értékekkel**; `theme.py` homlokzat | **képpont-azonos** kinézet: offscreen képernyőképek (főablak + 10 fő panel, 3 téma) eltérése 0; a meglévő tesztek zöldek | 4–6 h |
| **DS2 – QSS és tipográfia** | a `style_sheet()` a tokenekből generálva; tipográfiai és térközskála; `text.on_accent` stb. | képpont-azonos a DS1-hez; egységteszt: minden QSS-ben használt érték tokenből jön | 3–5 h |
| **DS3 – Panelmigráció** | a panelek átállítása tokenekre, kötegekben: (a) `timeline`, (b) `project`, `media_browser`, `info`, (c) `mixer`, `meters`, `lumetri`, `scopes`, `fx_editor`, (d) export/DCP/credits panelek, (e) a többi | kötegenként képpont-azonos vagy indokolt, listázott eltérés (pl. két közeli piros összevonása); `theme.py`-n és `design/`-on kívül nem marad nevesítetlen szín | 10–16 h |
| **DS4 – Őr és teszt** | `scripts/ci/check_design_tokens.py`: új `#rrggbb` / `QColor(r,g,b)` a `design/`-on kívül hiba (a DS0-leltár maradéka engedélyezőlistán, fogyó); kontrasztteszt: minden témában a szöveg/háttér párok ≥ 4.5:1, nagy szöveg és ikon ≥ 3:1 Csomag- és katalógusőr (§10): a `test_install.py` ellenőrzi, hogy a csomagban ott a `cfa4_qt/design/` (`tokens.py`, `qss.py`, `content.py`), a `package.sh` smoke-ja Qt nélkül importálja a `cfa4_qt.design`-t a kicsomagolt példányból; egy teszt kéri, hogy a `design/`-ban és a témalistában minden `N_()` felirat szerepeljen az `es.tsv`-ben és a `hu.tsv`-ben. | az őr a `cargo-check` kapuban fut; a kontrasztteszt zöld minden témára (a hibás párokat a DS4 javítja vagy D-DS3 szerint dokumentálja) A csomagteszt és a katalógusteszt zöld; a PR kockázatos (CI-kapu és csomagolás): CodeRabbit (R1.13). | 4–6 h |
| **DS6 – Felület mérete** | új beállítás `appearance.uiFontSize` (alapbetűméret pontban, 7–24, egész lépések; alap 13 = a mai méret; a szorzó = érték / 13, tehát 54 %–185 %) a motor beállításai közt (`crates/engine/src/settings.rs`, a `appearance.accessibleContrast` mellett), Qt6-os választó a Beállítások ▸ Megjelenés alatt; a token-réteg a betűméreteket, térközöket, lekerekítéseket és a vezérlőmagasságot a szorzóval méretezi, a legkisebb felirat 7 pt alá nem megy; élő váltás (a `theme.apply` újrastílusoz), újraindítás nélkül Rust-rész külön, kis PR (R1.6): `crates/engine/src/settings.rs` + `settings_tests.rs`; a kulcs hiánya (régi beállításfájl, régi motor) = 13 pt. Fordítás (§10): a beállítás neve, a leírás és a lépésenkénti feliratok az `es.tsv`-be és a további katalógusokba (D-DS7). | 13 pt-on **képpont-azonos** a DS3 utánival; 7, 18 és 24 pt-on a főablak és 10 fő panel képernyőképe szövegvágás és átfedés nélkül; teszt: a szorzó minden tokenre hat, és a beállítás a 7–24 tartományon kívül nem fogadható el; **Rust-oldali változás** (egy beállítás-kulcs) → `cargo xtask ci`, `cargo test`; az egui nem kap új felületet (csak a kulcs létezik) A beállításfájl régi tartalommal betölt (teszt); a Qt-felület régi motorral is indul (13 pt); fordítási teszt zöld; csomagteszt zöld. | 6–10 h |
| **DS5 – Új CFA4-téma** | saját kinézet a D-DS1 döntés szerint (§5); `THEMES` bővítése; `i18n/*.tsv` sorok (R5.8, R1.10); `docs/design-system.md` Rust-rész külön, kis PR (R1.6): a téma felvétele a motor `THEMES` listájába (`appearance.colorTheme`, `crates/engine/src/settings.rs`); az egui változatlan marad, ismeretlen értéknél a mai tartalék működik (teszt). Fordítás (§10): a téma neve és a `view.theme.<név>` menüsor az `es.tsv`-be és a további katalógusokba (D-DS7); `docs/localization-parity.md` és `docs/qt-gui.md` (a `design/` sor) frissítése. | kontrasztteszt zöld; képernyőképek mind a 4 témáról a PR-ban; a tulajdonos a valódi asztalon megnézte (különben sor a `deferred-physical-tests.md`-be, R1.15) A fordítási és csomagteszt zöld; a motor teszt: a régi `colorTheme` értékek változatlanul működnek. | 8–13 h |

**Összesen:** kb. 38–60 h (1.3: a csomag- és katalógusőr a DS4-ben, a Rust-rész és a fordítás a DS5-ben és DS6-ban). A DS1–DS4 viselkedéssemleges átszervezés; látható változás a DS5-ben (új téma) és a DS6-ban (Felület mérete), továbbá a D-DS6 szerinti legkisebb betűméret miatt a DS3-ban.

**A DS6 hatásköre:** a beállítás a CFA4 saját beállítása, programonként külön állítható (nem a rendszeré). A szorzó csak azt méretezi, ami a tokenekből jön. A DS3 előtt a panelek beégetett méretei nem követik; ezért a DS6 a DS3 (panelmigráció) után kerül sorra. A motor beállításainak közös helye miatt a kulcs hozzáadása Rust-változás: ezt a DS6 PR-ja külön jelzi (R1.4), és nem nyúl az egui-hoz.

**Kockázatos PR (coordination §2.9):** a DS4 a CI-kaput érinti → CodeRabbit-ellenőrzés (R1.13). A többi szakasz nem kockázatos.

## 5. Az új CFA4-téma iránya (DS5, javaslat)

- **Saját identitás, nem Premiere-utánzat:** semleges, enyhén hideg szürke skála (nem tiszta `#1d1d1d`-alapú), egyetlen
  saját kiemelőszín, amelyet a CFA4-logó színvilágából veszünk (a logót nem módosítjuk, R4.4).
- **Funkcionális színek külön a kiemeléstől:** a hiba/figyelmeztetés/siker színe soha nem esik egybe a kiemelőszínnel,
  és színvakbarát párosítást használ (a piros-zöld helyett piros-kék/sárga jelzés + ikon).
- **Vágóspecifikus elemek:** a lejátszófej, a be/ki-pont árnyék, a sávcélzás és a klipcímkék a hosszú munkához igazodva
  alacsony telítettségűek, a kijelölés viszont jól elkülönül.
- **Sűrűség:** a mai sűrűség marad az alapértéken, 13 pt-on (24 px vezérlőmagasság, egui `interact_size`); a nagyobb felület a „Felület mérete” beállítással (DS6, 7–24 pt) érhető el, külön „kényelmes” változat nincs.
- **Alapértelmezés:** az új téma választható; az alapértelmezett téma csak külön tulajdonosi döntéssel vált (D-DS1).

## 6. Döntési pontok (a tulajdonos dönt)

| # | Kérdés | Javaslat | Döntés (István, 2026-12-12) |
|---|---|---|---|
| **D-DS1** | Az új CFA4-téma (a) csak választható negyedik téma, vagy (b) az új alapértelmezés? | **(a)**: a Premiere-paritás (VISION, `docs/ui-parity.md`) miatt a mai témák maradnak; az alapértelmezés váltása később, képernyőképek alapján. | **(a)** – választható negyedik téma |
| **D-DS2** | A mai értékek Premiere-képernyőképekből mért színek. Az R4.1 az Adobe-asseteket és azok „ihletett másolatát” tiltja; a színérték nincs a felsorolt asset-fajták között, de az R0.1 szerint a szigorúbb olvasat érvényes. Megmaradhatnak-e a mért értékek a Darkest/Dark/Light témákban? | Megtartani (meglévő, beolvasztott döntés eredménye, R0.2), de a docstringekben „Premiere-paritás” megnevezéssel; az új CFA4-téma semmilyen mért értéket nem használ. | **(a)** – a mért értékek maradnak, „Premiere-paritás” megnevezéssel; az új téma nem használ mért értéket |
| **D-DS3** | Ha a kontrasztteszt a mai témákban hibás párt talál (pl. `text_faint` a `panel_bg`-n), javítsuk-e (látható változás a paritástémákban), vagy csak dokumentáljuk, és a javítást az „akadálymentes kontraszt” kapcsolóra bízzuk? | Dokumentálni + az akadálymentes kontraszt réteget javítani; a paritástémák értéke nem változik. | **(a)** – dokumentálni + az akadálymentes kontraszt réteget javítani |
| **D-DS4** | Kell-e gépi export (`design-tokens.json`) más eszközöknek (pl. Figma, dokumentáció)? | Most nem; csak ha konkrét felhasználó van. | **(a)** – most nem |
| **D-DS5** | Legyen-e „kényelmes” sűrűségű változat (nagyobb vezérlők, érintőképernyő/HiDPI)? | Most nem; a tokenrendszer lehetővé teszi később. | ~~(a) most nem~~ **módosítva (1.2, István: „a felület mérete az inkább valós”):** „Felület mérete” beállítás, alapbetűméret 7–24 pt (DS6) |
| **D-DS6** | Legkisebb betűméret az alapértéken, 13 pt-on (ma 7–9 pt-os feliratok is vannak). | 10 pt; a 7–9 pt-os feliratok emelkednek (a DS3 köteg-PR-jaiban listázva). | **(a) 10 pt** (István, 2026-12-12) |
| **D-DS7** | Mely katalógusokba kerüljenek az új feliratok (§10)? | (b) mind a 32 nyelvi katalógusba (a 24 kötelezőbe és a további nyolcba: de, fr, id, it, ja, ko, pt-br, te); az `en-gb`/`en-au` csak akkor, ha a szó írásmódja eltér. | **(b) mind a 32** (István, 2026-12-19) |
| **D-DS8** | Ki fordít és ellenőriz? | A fordítást az ügynök írja (a katalógusok „clean-room” fejléce szerint, hétköznapi szakszavakkal), natív átnézés nem kötelező (ma sem az); a magyar sorokat a tulajdonos olvassa át a PR-ban. | **a javaslat szerint** (István, 2026-12-19) |

## 7. Ütközések, függőségek

- **CFA4-QT6-FINISH-001 (Q2–Q5):** a Q2 kézi asztali ellenőrzése és a `qt-parity.md` képernyőkép-összevetései a mai kinézetre épülnek.
  A DS1–DS4 képpont-azonos, ezért nem zavarja őket; a DS5 új témája nem alapértelmezett (D-DS1), így szintén nem.
- **Közös fájlok:** `i18n/*.tsv` (csak saját sorok, R1.10); `docs/qt-parity.md`-hez nem nyúlunk; a `scripts/ci/` bővítése a DS4-ben.
- **Párhuzamos panelmunka:** a DS3 kötegei nagy paneleket érintenek (`timeline.py`, `project.py`). Ha ezekben nyitott PR van,
  az adott köteg megvárja a beolvasztást, és ezt a PR-ban jelzem (R1.4).
- **R1.11 (30-nál kevesebb nyitott PR):** a DS0 indításakor 67 nyitott PR volt; a projektet a tulajdonos
  kifejezetten kérte („mehet a fejlesztés”), ezért indult.
- **VISION:** nem mond ellent; a Qt6-felület az első prioritás (VISION 1.), új felület csak Qt6-ba kerül (R5.7).

## 8. Mi kell a jóváhagyáshoz

1. A terv jóváhagyása („jóváhagyva” vagy „mehet”, R1.2a), és válasz a D-DS1–D-DS5-re (legalább a D-DS1-re és a D-DS2-re).
2. Az új projekt felvétele a projektjegyzékbe (`docs/plans/README.md`, R1.14b) – a jóváhagyás idézetével.
3. Utána: a terv változatlan tartalommal a `docs/plans/` mappába kerül, és a DS0 indul.

## 9. Végrehajtás állapota

### 9.1 A döntések hatása

Az 1.0 jóváhagyása a D-DS1–D-DS5 kérdésekre még nem adott választ; ezért indult először csak a tőlük független DS0 és DS1. A döntések 2026-12-12-én megszülettek (§6):

| Szakasz | Függ | Állapot |
|---|---|---|
| DS0 | – | kész (§9.2), PR: #645 |
| DS1 | – (a mai értékek változatlanok, D-DS2-től függetlenül) | kész, PR: #646 |
| DS2, DS3 | DS1 beolvasztása (coordination §2.1: nyitott PR-ra nem építünk) | vár |
| DS4 | DS3 (a kontraszthibák kezelése: D-DS3 = (a)) | vár |
| DS5 | DS2 (a QSS a tokenekből); D-DS1 = (a), D-DS2 = (a) | vár |
| DS6 | DS3 (a panelek tokenekből méreteznek); D-DS6 = 10 pt | vár |

### 9.2 DS0 – a leltár eredménye

Gépi adat: [`CFA4-DESIGN-SYSTEM-001/inventory.json`](CFA4-DESIGN-SYSTEM-001/inventory.json) (alap: `fc879c54`;
hatókör: `python/cfa4_qt/**/*.py`, a `theme.py` nélkül, komment-sorok kihagyva). Minden tételnél: fájl, sor, fajta, érték,
javasolt token.

| Fajta | Darab |
|---|---|
| `#rrggbb` színkód | 157 |
| `QColor(r, g, b[, a])` | 58 |
| Qt beépített szín (`Qt.white` stb.) | 14 |
| `setPointSize` / `setPixelSize` | 38 |
| QSS `font-size` | 17 |
| QSS `padding` / `margin` | 15 / 2 |
| QSS `border-radius` | 20 |
| **Összesen** | **321** |

- A 229 színelőfordulásból **56 illeszthető** egy mai tokenre (azonos érték), **173 egyedi**: ezekhez a DS3-ban szemantikus
  token kell (`status.*`, `label.*`, `text_on_accent`, mérő- és szkópszínek), vagy indokolt, listázott kivétel.
- A legtöbb tétel: `panels/timeline.py` (66), `panels/info.py` (29), `panels/mixer.py` (15), `panels/monitor.py` (13),
  `panels/scopes.py` (12). A DS3 kötegsorrendje (§4) ehhez igazodik.
- A betűméretek 7–16 között szóródnak; a 7, 8 és 9 a javasolt tipográfiai skálán kívül esik (mérők, idővonal-feliratok):
  ezekhez a DS2-ben egy `type.micro` lépcső kell, vagy egyedi indoklás.

## 10. Nyelvi modulok és terjesztési csomagok (1.3)

**Felmérés (a `main` `71a346e0` állapotán).** Az 1.2 nyelvekről csak a DS5 sorában szólt („`i18n/*.tsv` sorok”), a DS6-ról és a
csomagokról sehol. A hiányok:

| # | Hiány | Következmény | Bekerül |
|---|---|---|---|
| 1 | A DS6 új beállításának neve (a motor regisztere adja: `f("appearance.uiFontSize", …)`) és a leírása nem szerepelt fordítandóként | a regiszternevek fordítását a tesztek kérik, az `es.tsv` hiányában elbukik | DS6 |
| 2 | Az új téma neve (`THEMES`, `view.theme.<név>`) és a motor `appearance.colorTheme` választólistája (Rust) nem szerepelt | a téma a Beállításokban nem választható, ha a motor nem ismeri | DS5 |
| 3 | Mely katalógusok kötelezők, nem volt leírva | a Rust-teszt (`complete_languages_cover_the_whole_interface`) a spanyol katalógus **minden** sorát kéri 21 „kész” nyelven; ezen felül `es`, `hu`, `zh-cn` kötelező | §10 szabály |
| 4 | A csomagok tartalmát semmi sem ellenőrizte a `design/` mappára | ma a `package.sh` és a Flatpak a `python/cfa4_qt` mappát egészében másolja (`cp -R`), a `pyproject.toml` a `cfa4_qt*`-ot csomagolja, tehát a `design/` bekerül; de ha egy későbbi változás szűkítené a másolást, senki sem venné észre | DS4 |
| 5 | A `docs/qt-gui.md` fájltáblája nem sorolja a `design/` mappát; a `docs/localization-parity.md` sorszámai nem frissülnek | elavult dokumentáció | DS5 |

**Szabályok az új feliratokra (R5.8, R1.10, `docs/rules/platform.md`, `docs/localization-parity.md`):**
- Minden új felirat angol forrásszöveggel `N_()`/`tr()` hívásban van; fordítás csak az `i18n/<kód>.tsv`-be kerül, máshol nincs fordítási könyvtár.
- **Kötelező** (tesztek): `es`, `hu`, `zh-cn` és a 21 „kész” nyelv: bg, cs, da, el, et, fi, hr, ka, kk, lt, nl, pl, ru, sl, sr, sr-latn, sv, tr, uk, vi, zh-hant (összesen 24).
- A további nyolc (de, fr, id, it, ja, ko, pt-br, te) nem kötelező, de nem tarthat olyan sort, amelynek nincs spanyol megfelelője; a D-DS7 szerint ide is írjuk.
- Csak a saját sorainkat adjuk hozzá, a fájlokat nem rendezzük át és nem formázzuk újra (R1.10); a „clean-room” fejléc szerint írjuk (nincs idegen termék-szöveg átvéve).
- A `.attribution` kísérőfájlok nem változnak (az új sor saját munka); a `cargo xtask assets` zöld kell maradjon.
- A „Felület mérete” szövegei és a témanév ne tartalmazzon brit/amerikai írásmódú szót (color/colour), hogy az `en-gb` ne kérjen külön sort.

**Csomagolás és terjesztés:**
- Tar/`.deb` (`packaging/linux/package.sh`, `nfpm.yaml`) és Flatpak: nem kell új fájllista, a `design/` a könyvtárral együtt megy; a DS4 csomagőre ezt teszi tartóssá (a `test_install.py` fájllistája, a `package.sh` smoke).
- A motor (`cfa4-cli`) a csomagban van: a DS5/DS6 Rust-változásai a szokásos kiadási útvonalon mennek, külön csomagolási lépés nincs.
- Régi motorral vagy régi beállításfájllal a Qt-felület a mai állapotban indul (13 pt, mai témák); ezt a DS5/DS6 tesztelni fogja.
- Csak Ubuntu 26.04 x86_64 (R5.1): más platformú csomag nem készül.

## Változásnapló

| Dátum | Verzió | Változás |
|---|---|---|
| 2026-12-12 | 0.1 | Első változat jóváhagyásra: felmérés a `fc879c54`-en, háromszintű tokenrendszer, DS0–DS5 szakaszok, D-DS1–D-DS5 döntési pontok. |
| 2026-12-12 | 1.0 | Tulajdonosi jóváhagyás („jóváhagyom véglegesítsd mehet a fejlesztés”); §9: végrehajtási állapot, DS0-leltár (`inventory.json`). A 0.1 többi fejezete változatlan. |
| 2026-12-12 | 1.1 | „Röviden, a tulajdonosnak” fejezet a terv elején: közérthető összefoglaló, mit és mikor látni a képernyőn, a D-DS1–D-DS5 kérdések egyszerűen. Tartalmi változás nincs. A D-DS1–D-DS5 döntések rögzítése (István: „1a, 2a, 3a, 4a, 5a”): §6 új oszlop, §9.1; §7: az R1.11 ellenőrzésének eredménye (67 nyitott PR). Jóváhagyva: „jóváhagyva, véglegesítsd mehet”. |
| 2026-12-12 | 1.2 | Betűméret-egységek javítása (a kódban jórészt pont, nem px; §2, §3); D-DS5 módosítva: „Felület mérete” beállítás (István: „a felület mérete az inkább valós”; tartomány: 7–24 pt, mert 50 és 65 colos monitorokon használják, programonként állítva) → új DS6 szakasz (§4), becslés frissítve; új D-DS6 (legkisebb betűméret, döntésre vár); §5 sűrűség, §9.1 DS6 sor. |
| 2026-12-12 | 1.2 (jóváhagyás) | Tulajdonosi jóváhagyás: „jóváhagyom véglegesítsd”. Az alapbetűméret tartománya 7–24 pt (István: 50 és 65 colos monitorokon használják, programonként állítva). A D-DS6 nyitott marad. |
| 2026-12-12 | 1.2 (D-DS6) | A D-DS6 döntés rögzítése: legkisebb felirat az alapértéken (13 pt) **10 pt** (István: „D-DS6: 10 pt”); a 7–9 pt-os feliratok 10 pt-ra emelkednek (a DS3 köteg-PR-jaiban listázva); az alapbetűméret csökkentésekor sem lesz felirat 7 pt alatt. Más változás nincs. |
| 2026-12-19 | 1.3 | Nyelvi modulok, fordítások és terjesztési csomagok: új §10 (felmérés, szabályok, csomagolás); a DS4–DS6 sorok bővítése (csomag- és katalógusőr, Rust-rész, fordítás); új döntési pontok D-DS7, D-DS8; becslés 38–60 h. Jóváhagyva (István, 2026-12-19: „jóváhagyva, D-DS7: mind a 32, D-DS8: a javaslat szerint”). |
