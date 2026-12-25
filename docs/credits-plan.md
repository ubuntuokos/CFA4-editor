# CFA4 stáblista és feliratkészítő – módosított terv (javaslat)

**Állapot:** JÓVÁHAGYVA (2026-10-25) – mind a négy döntés meghozva; C1, C2, C3 kész  
**Dátum:** 2026-10-24  
**Forrás:** az „FA3 Credits & Titles Composer – végleges materializációs és végrehajtási terv”,
átdolgozva a CFA4 valós állapotára, a [`VISION.md`](../VISION.md) prioritásaira és a
[GPL-3.0-or-later licencre](licensing.md).  
**Kapcsolódó:** [ADR F10](adr/ADR-F10-CREDITS-SPREADSHEET-2026-10-23.md), [credits.md](credits.md), [ADR 0003](adr/ADR-0003-aswf-and-conversion-sources.md) (GPL-3 források)  
**Folytatás (jóváhagyva 2026-11-14):** [CFA4-TITLE-CREDITS-001 1.1](plans/CFA4-TITLE-CREDITS-001-1.1.md) (az 1.0 a döntésekkel; [1.0](plans/CFA4-TITLE-CREDITS-001-1.0.md)), a C1–C15-tel való megfeleltetés és a döntések (Q1–Q18) a [CFA4-illesztési mellékletben](plans/CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md)

## 1. Miért kell módosítani

Az eredeti terv az FA3 (`Final-Architecture-v3.0`) környezetére készült. Olyan rendszerekre
épít, amelyek a CFA4-ben nincsenek meg: Story/Screenplay alkalmazás, Live Studio, Show/Rundown,
HRB, Model Router, Canonical Gate, Evidence Registry. A CFA4 egyetlen Qt6-os vágóprogram
Ubuntura, amely a felsorolt programok *képességeit* egyesíti, és saját Rust médiamotort
használ.

A módosítás elve:

- **ami a CFA4-ben értelmes, az megmarad**, a meglévő motorra építve, nem párhuzamosan;
- **ami külön alkalmazást vagy nem létező rendszert feltételez, az halasztott**, és csak a
  tulajdonos döntése után kerül elő (lásd 8. pont);
- a „kész” fogalma a CFA4 szabálya szerint értendő: automata teszt, renderelt képkocka és
  valódi gépes mérés. Csak dokumentáció vagy makett nem elég (`VISION.md` 2.4).

## 2. Kiinduló állapot (2026-10-24)

Elkészült és a `main`-en van (#36), illetve a `cfa4/credits-2` ágon:

| Terület | Állapot |
|---|---|
| Bemenet: CSV, TSV, `.xlsx`, `.ods`, munkalap-választás | kész |
| Blokkok (szerep / nevek / láb), térközök, tartalom- és oldalstílusok, magyar oszlopnevek | kész |
| Gördülő oldal, álló kártya, kártyasor, vegyes; rács, szerep–név, középre zárt, felsorolás, bekezdés | kész |
| Képek és logók a stáblistában, a gördüléssel pontosan együtt mozogva | kész |
| Futásidő elérése a térközök nyújtásával, állandó sebességgel | kész (`cfa4/credits-2`) |
| Eredmény: szerkeszthető grafikus klipek az idővonalon, egy visszavonási lépés | kész |
| Gépi vezérlés: `graphics.credits.import` / `.preview` / `.styles` | kész |
| Renderelés: a szerkesztő normál exportjával | kész |

## 3. Alapdöntések a módosított tervben

1. **Egy közös mag, ahogy az eredeti terv is kéri:** a `crates/credits` crate a mag (adat,
   elrendezés, ellenőrzés), az `engine` a parancsok rétege. Minden felület (Qt6, CLI, MCP)
   ugyanazokat a parancsokat hívja. Nincs külön stáblista-motor.
2. **Csak Qt6 (tulajdonosi döntés, 2026-10-25: „már csak qt6 legyen”).** Nincs önálló
   stáblista-alkalmazás: a „Credits & Titles Composer” a CFA4 Qt6-felületén belüli ablak és
   munkaterület. Az egui-ba nem kerül több stáblista-funkció (az egui be van fagyasztva, és a
   Qt6-paritás után törlődik; a meglévő egui-menüpont addig marad). Így nincs második
   telepítendő, frissítendő és együttélési szempontból vizsgálandó bináris.
3. **Nincs saját hangrendszer.** A zene a CFA4 normál idővonalán és keverőjén van. Az eredeti
   terv §11-e itt duplikáció lenne; a §12 (igazítás a zenéhez) viszont megmarad.
4. **A „projektformátum” a CFA4-projekt része.** Külön `.fa3credits` helyett a stáblista
   *forrása* (táblázat elérési útja, munkalap, stílus, ujjlenyomat) a projektfájlban tárolódik a
   létrehozott klipekkel. Külön exportálható fájl (`.cfa4credits`) csak akkor kell, ha a
   tulajdonos önálló alkalmazást is kér (8. pont).
5. **Licenc:** a Cinecred (GPL-3.0-or-later) kódja a GPL-3-váltás óta felhasználható,
   fejléc-megőrzéssel és a [licensing.md §5](licensing.md) nyilvántartásba vétellel. Ahol
   egyszerűbb, saját megvalósítás készül (ahogy eddig).
   *Megjegyzés (a tulajdonos döntése, 2026-11-14, [CFA4-TITLE-CREDITS-001 Q2](plans/CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md)):*
   a stáblista további munkája tisztaszobás: forrás csak a Cinecred nyilvános útmutatója
   (cinecred.com/guide), a Cinecred forráskódja nem. A C7 korábbi nyilvántartási sora a
   `licensing.md` §5-ben történeti adatként marad.

## 4. Fázisok

Méret: **K** = kicsi (1–2 nap), **K+** = közepes, **N** = nagy.
Minden fázis saját PR, saját tesztekkel és – ahol látható eredmény van – renderelt képkockával.

### C1 – Kapcsolt stáblista, stáblista-fájl és frissítés (K+) – **KÉSZ (2026-10-25)**

Az eredeti terv §3 („nincs csendes felülírás”) elve a táblázatra alkalmazva, a tulajdonos 3.
döntésével (külön stáblista-fájl kell) együtt.

- **`.cfa4credits` stáblista-fájl:** verziózott JSON: forrás (útvonal, fájlnév, munkalap),
  képmappa, stílus és **a táblázat sorai beágyazva**, így más gépen a táblázat nélkül is
  megnyílik. Mentés: a Stáblista ablak *Mentés stáblista-fájlként…* gombja vagy
  `graphics.credits.save`; megnyitás ugyanúgy, mint egy táblázaté.
- **Kapcsolat:** minden elhelyezett oldal megjegyzi a stáblista-dokumentumot (a legutóbb
  elfogadott sorokkal), a hozzá tartozó képklipeket és minden általa készített réteg
  ujjlenyomatát.
- **Eltérés soronként:** `graphics.credits.diff` – új, törölt és módosult sorok (előtte / utána),
  és a kézzel módosított rétegek; jelzi, melyik kézi módosítás veszne el, ha minden változást
  elfogadnál.
- **Frissítés:** *Grafika és címek ▸ Stáblista frissítése a táblázatból…*
  (`graphics.credits.refresh`): soronkénti pipa, *a saját módosításaim maradjanak meg*. A ki nem
  pipált változás marad a régi, és a következő összevetésnél újra felkínálódik. Az oldalak a
  helyükön cserélődnek, **egy visszavonási lépésben**. Ha a táblázat elköltözött, a *Táblázat
  megkeresése…* gombbal megadható az új helye.
- **Igazolva:** crate-tesztek (soronkénti diff, szelektív összefésülés, ellenséges táblák,
  dokumentum be/ki, stabil rétegkulcsok), engine-tesztek (kézi módosítás megtartása, egy
  visszavonás, táblázat nélküli megnyitás, elköltözött forrás), Qt-teszt valódi motorral
  (mentés → elhelyezés → táblázat módosítása → frissítés részleges elfogadással).

### C2 – Ellenőrzések (K) – **KÉSZ (2026-10-26)**

Az eredeti terv §20-ából a CFA4-ben értelmesek, géppel olvasható eredménnyel
(`graphics.credits.validate`; stabil kód, súlyosság, oldal/sor, értékek):

- kétszer szereplő név egy blokkban; **ugyanaz a személy kétféle írásmóddal** (ékezet,
  kis-nagybetű, szóköz, írásjel);
- **nem telepített betűtípus** (hiba) és **betűtípusból hiányzó karakterek** (pl. ő, ű) – a
  valódi szövegmotor dönti el;
- szöveg a **címbiztos területen** kívül (5 % a széleken; gördülésnél csak oldalt);
- **kontraszt** fekete alapon 4,5:1 alatt (WCAG 2.1); 24 px alatti szöveg;
- **vibráló gördülés** (nem egész px/képkocka) és **túl gyors gördülés** (egy sor 6 mp alatt fut
  át);
- 2 mp-nél rövidebb kártya az áttűnések után; átfedő oldalak;
- a képpontjainál nagyobban mutatott kép (elmosódott).

A Qt6 Stáblista ablak súlyosság szerinti ikonnal, magyarul, sorszámmal mutatja; a mintatáblázat
hamis riasztás nélkül átmegy. A kontraszt a C4 óta a valódi háttérszínhez mér.

### C3 – Igazítás a zenéhez (K → K+) – **KÉSZ (2026-10-26)**

Az eredeti terv §12-e.

- **Grafika és címek ▸ Stáblista igazítása a zenéhez…**: a zene a kijelölt hangklip, vagy ami a
  stáblistával a legjobban átfed. Az ablak megmutatja a zene hosszát, hogy hol ér véget a hang,
  a tempót és a stáblista igazítás nélküli hosszát, és **csak javasol**: a teljes zene,
  ameddig a hang tart, az utolsó ütemhatárig (a Remix ütemfelismerésével), vagy kézzel megadott
  hossz. Jóváhagyás (*Igazítás erre a hosszra*) nélkül semmi nem változik.
- Igazításkor a kártyák, az oldalközök és a saját játékidejű oldalak hossza marad; a gördülő
  oldalak a természetes hosszuk arányában osztoznak a maradékon, a blokkok közti térközök
  nyújtásával (állandó sebességgel). Az eredmény képkockára pontos.
- *A kártyák egész ütemig tartanak* (vágás ütemre); *a stáblista a zene kezdetén induljon*.
- Az igazítás a stáblista-dokumentumban tárolódik (`fit`), így a táblázatból frissítés
  megtartja; *Igazítás megszüntetése* visszavonja. Egy visszavonási lépés, a kézi módosítások
  megmaradnak.

### C4 – Háttér, átmenet, futószöveg, segédvonalak (K+) – **KÉSZ (2026-10-26)**

Az eredeti terv §6, §7, §10 pontjaiból:

- oldalstílusonként **háttér**: nincs (átlátszik), szín, színátmenet, kép, videó
  (kitöltés/illesztés, átlátszóság, elmosás). Saját klip közvetlenül az oldal alatt, az oldallal
  azonos hosszal; nem gördül, a beállításai a klipen szerkeszthetők; frissítéskor az oldallal
  együtt cserélődik;
- oldalak közti **átmenet** (áttűnés, eltolás, csúsztatás, törlés, áttűnés feketén át, vagy
  bármely átmenet azonosítója) a meglévő átmenet-rendszerrel, a vágásra középre; a hátterek is
  megkapják; kártyán a vágásnál az áttűnés helyére lép. Csak egymáshoz érő oldalak közt;
- **vízszintes futószöveg** (`Crawl`) oldaltípus: a blokkok egy sorban, jobbról balra, a képek
  vele futnak;
- **segédvonalak** az előnézetben: akcióbiztos és címbiztos terület, középvonalak, gerincek,
  alapvonal-rács (az oldallal mozog);
- a kontraszt-ellenőrzés a valódi háttérszínhez mér; kép vagy videó mögött tájékoztat, hogy
  szemmel kell ellenőrizni.

### C5 – Gazdagabb elrendezés (N, részekre bontva) – **KÉSZ (2026-10-27)**

- ✅ pontsor a szerep és a név között, egyforma szélességű szerep-oszlop (`Leaders` stílus,
  `leader`, `harmonizeHeads`, `headAlign`);
- ✅ betűstílus soron belül (`{{Stílus Félkövér}}…{{Stílus}}`; beépített és saját
  `inlineStyles`);
- ✅ párhuzamos oszlopok (gerinc `450 párhuzamos`);
- ✅ **portré + név rács** (`{{Kép anna.jpg}} Kiss Anna`; a fotó a név fölött vagy mellett;
  `Portraits` stílus);
- ✅ **videó** a stáblistában (`{{Videó intro.mp4}}`; saját klip, a gördüléssel / kártyával
  együtt mozog);
- ✅ mozgás-előbeállítások kártyákra: beúszás oldalról / alulról / felülről, lépcsőzetes
  (stagger) megjelenés.

### C6 – Stáblista-sablonok (K+) – **KÉSZ (2026-10-27)**

Az eredeti terv §13-a, a meglévő `.fcgt` sablonrendszer mintájára.

- Egy sablon: stílusok + oldalszerkezet + hátterek + időzítés. Kategóriák: beépített,
  felhasználói, projekt.
- Verziózott, azonosított, a forrását és a licencét tárolja.
- A beépített sablonok saját tervezésűek, és a tulajdonos döntése szerint MIT/Apache licencűek maradnak.
- Megvalósítva: `.cfa4credtpl` (stílus + mintatáblázat + időzítés), négy beépített sablon,
  saját és projekt-sablonok; a Stáblista ablakban sablonválasztó, „Új táblázat a sablonból…”,
  „Mentés sablonként…”; Grafika és címek ▸ Stáblista-sablon alkalmazása… (egy visszavonási lépés).

### C7 – Cinecred-import (K+) – **KÉSZ (2026-10-27)**

Az eredeti terv §4-éből („Cinecred-kompatibilis import”).

- Egy Cinecred-projektmappa (táblázat + stílusfájl) beolvasása CFA4-stílusokká.
- A Cinecred fájlformátumának leírását és szükség esetén kódját a licensing.md §5 szerint
  nyilvántartásba vesszük.
- Export Cinecred-formátumba csak akkor, ha igény van rá.
- Megvalósítva: a Stáblista ablak „Cinecred-projekt…” gombja (vagy `path` = a mappa / a
  `Styling.toml`); oldal-, tartalom- és betűstílusok átvétele 1080 sorra skálázva, a nem átvihető
  részek figyelmeztetésként; Cinecred oszlop- és címkenevei minden nyelvén; a táblázatból
  frissítés ugyanúgy működik. A formátum forrása a `licensing.md` §5-ben nyilvántartva.

### C8 – Qt6 stáblista-munkaterület (N) – **KÉSZ (2026-11-09)**

Az eredeti terv §14–16-a. A Qt6-felület (#48 → #50 → #54) már a motor összes parancsát eléri,
ezért a C8 **első része elkészült** (`cfa4/qt6-credits`):

- **Stáblista ablak** (Grafika és címek ▸ Stáblista importálása táblázatból…): táblázat,
  munkalap, képmappa és stílusfájl választása; az oldalak listája típussal és hosszal,
  összidő, figyelmeztetések soronként; az oldal **előnézeti képe** egy csúszkával választott
  időpontban (`graphics.credits.thumbnail`); elhelyezés a lejátszófejnél egy visszavonási
  lépésben. Nem modális, magyarul.

A második rész (2026-11-09, `cfa4/credits-c8`; a tulajdonos döntése 2026-11-09: a Qt6 a
végéhez közeledik, a hátralévő fázisok mehetnek):

- **Elrendezés** az eredeti terv szerint: bal oldalon az oldalak és a kiválasztott oldal
  blokkjai, középen az előnézet, jobbra a tulajdonságok (stílus, sorok, nevek, lábak, képek,
  gerinc, a blokk szövege), alul az oldalak az időben (kattintásra kiválaszt), alatta az
  ellenőrzések. Egy gördülő oldal blokkját választva az előnézet oda ugrik, ahol a blokk a kép
  közepére ér (`graphics.credits.preview` → `blocks[].at`).
- **Kontextusfüggő felület** (§16): a vágóprogramból megnyitva kompakt (táblázat, oldalak, kép,
  elhelyezés); a **Teljes nézet** gomb mutat mindent.
- A C1–C6 képességei innen is elérhetők: *Elhelyezett stáblista frissítése…*, *Igazítás a
  zenéhez…*, *Sablon alkalmazása…* (a szerkesztő parancsai a kijelölt stáblistán), a sablonok,
  hátterek, átmenetek és ellenőrzések pedig a munkaterületen. Dokkolható panel helyett nem modális
  ablak: a munkaterület a vágás mellett nyitva maradhat.

### C10 – Élő grafika – **KÉSZ (2026-11-09)**

A tulajdonos döntése (2026-10-25): **az élő adás kell, de egyelőre tervezet** (`VISION.md` 4. és
8. pont, #60). Az eredeti terv §17–19-éből ez a fázis vázlata; ütemezése és mélysége külön döntés.

- **Élő grafikai futtató:** ugyanaz a stáblista- és grafikamag (`crates/credits`, grafikus
  klipek), élő kimenetre renderelve; nincs külön grafikai motor.
- **Vezérlés:** előre felkészített elemek (cue-k) betöltése, előnézet (PREVIEW), indítás (TAKE),
  léptetés (NEXT / PREVIOUS), megállítás (HOLD / CONTINUE), adatfrissítés (UPDATE), levétel
  (OUT); mind motorparancs, így Qt6-ból, CLI-ből és gépi vezérléssel is elérhető.
- **OBS-kapcsolat:** külső adáskezelőként, első lépésben Browser Source-on át (helyi kiszolgáló,
  csak a gépen elérhető), vezérlés obs-websocketen. Az OBS nem irányítja a CFA4-et.
- **Hang:** három mód: beágyazott hang használata, külön hangforrásként kiadva, figyelmen kívül
  hagyva.
- **Műsorterv (rundown)** csak akkor, ha a tulajdonos a mélységről így dönt (`VISION.md` 8. pont).
- **Együttélés:** saját port és beállításmappa, OBS-szel egyszerre futtatva tesztelve (C9).

Elkészült (2026-11-09, `cfa4/credits-c10`; a tulajdonos döntése 2026-11-09: a hátralévő
fázisok mehetnek):

- **Futtató** (`crates/engine/src/live.rs`, `live.*` parancsok): elemek (cue-k) stáblistából
  (táblázat, stáblista-fájl, sablon) vagy a szekvencia grafikus klipjéből (cím, alsó harmad);
  PREVIEW, TAKE, NEXT / PREVIOUS, HOLD / CONTINUE, UPDATE (a táblázat vagy a klip újraolvasva,
  adásban azonnal), OUT. A kártya a NEXT-ig a kiúsztatás előtti utolsó teljes pillanaton áll; a
  gördülő és futó oldal végigfut a következő oldalba. Ugyanaz az elrendezés és grafikus
  renderelő, mint a szerkesztőben (képek és képhátterek is; a stáblistában lévő videók adásban
  kimaradnak). Munkamenet-állapot: semmi nem kerül a projektbe, nem vonható vissza.
- **Élő oldal** (`crates/live`, új L1 crate): HTTP csak a 127.0.0.1-en (más hosztnév,
  módszer elutasítva), az OBS böngészőforrásának; átlátszó PNG, állapot, a hang bájttartományokkal.
- **Hang:** a három mód (az oldalban / külön médiaforrásként / nincs).
- **OBS-kapcsolat:** obs-websocket 5 (jelszóval), a „CFA4 Live” böngészőforrás (és külön
  módban a „CFA4 Live Audio” médiaforrás) létrehozása vagy átirányítása; csak a saját gépen.
  Az OBS nem irányítja a CFA4-et.
- **Qt6:** Grafika és címek ▸ Élő grafika… ablak: elemlista, ELŐNÉZET / PROGRAM monitor, a
  vezérlőgombok, élő oldal, hangmód, OBS-kapcsolat; magyarul és a többi kész nyelven.
- **Folytatás:** a műsorterv (rundown) és az OBS-képességek beépítése a [CFA4-LIVE-STUDIO-001](plans/CFA4-LIVE-STUDIO-001.md)
  terv része (S4a; a tulajdonos döntése 2026-11-09); ott az Élő grafika ablaka az önálló „Élő”
  munkaterületbe olvad.
- **Próba valódi OBS-szel** (2026-11-09, felhőben, Xvfb, Ubuntu OBS 30.0.2, obs-websocket
  5.3.4): rossz vagy hiányzó jelszó érthető hibát ad; jó jelszóval kapcsolódik; külön hangmódban
  a „CFA4 Live Audio” médiaforrás létrejön a program-jelenetben, újabb beállításkor frissül. Az
  Ubuntu saját OBS-csomagjából hiányzik a böngészőforrás (obs-browser), ezt a CFA4 érthetően
  jelzi (telepítés az OBS PPA-ból vagy Flatpakból, vagy kézzel felvett böngészőforrás). A
  böngészőforrásos ágat a referenciagépen, a hivatalos OBS-sel érdemes egyszer kipróbálni.

### C9 – Csomagolás és együttélés (K) – **KÉSZ (2026-11-09)**

Az eredeti terv §23–24-e, a CFA4 csomagolására szabva.

- A stáblista-modul nem hoz létre saját binárist, szolgáltatást vagy portot, ezért ütközést
  sem okozhat; ezt a csomag-ellenőrzés rögzíti.
- A `.cfa4credits` saját fájltípus CFA4-névtérben (`application/x-cfa4-credits`,
  `io.github.ubuntuokos.cfa4`) – Cinecred fájltársítását nem veszi át; a MIME-bejegyzés a
  csomagolásba kerül.
- Ellenőrzés: Cinecred és CFA4 ugyanazon a gépen, egyszerre futtatva, külön beállításokkal;
  eltávolítás után a másik működik.

Elkészült (2026-11-09, `cfa4/credits-c9`):

- MIME: `application/x-cfa4-credits` (`*.cfa4credits`) és `application/x-cfa4-credits-template`
  (`*.cfa4credtpl`) a csomag MIME-fájljában; Cinecred fájljait (táblázatok, `Styling.toml`) nem
  veszi át.
- Rejtett asztali bejegyzés (`io.github.ubuntuokos.cfa4.credits.desktop`): a fájlkezelőből
  megnyitott stáblista-fájl vagy -sablon a Qt6 felület teljes stáblista-munkaterületén nyílik
  (`cfa4-qt FÁJL`, `cfa4-qt --credits FÁJL`). A .deb és a tarball telepíti (az AppImage csak a saját
  fő bejegyzését használja). A fő bejegyzés (egui) nem kapja meg ezeket a típusokat.
- Csomag-ellenőrzés (`scripts/ci/test_cfa4_xdg.py`): a típusok, a bejegyzés, és hogy a
  stáblista-modulnak nincs saját programja, szolgáltatása, hálózati portja.
- Együttélési próba (2026-11-09, felhős Ubuntu-konténer, Xvfb): a Cinecred 1.9.1 hivatalos
  `.deb` csomagja és a CFA4 típusai, bejegyzése együtt telepítve, fájlütközés nélkül (a Cinecred
  nem regisztrál MIME-típust). A Cinecred futott, közben a `cfa4-qt --credits` rendben elindult
  és leállt, saját beállításmappával. A Cinecred eltávolítása után a CFA4 típusai és bejegyzése
  maradtak (`gio`: `application/x-cfa4-credits`, a `Styling.toml` továbbra is
  `application/toml`), a `cfa4-qt` ugyanúgy működött. A referenciagépen (Kubuntu 26.04)
  asztali munkamenetben érdemes egyszer megismételni.

### C11 – Animált vonalrajz-háttér, első lépcső (ebben a kiadásban) – **KÉSZ (2026-11-11)**

A tulajdonos döntése (2026-11-11): a
[`jdhruv14/line-art-animation`](https://github.com/jdhruv14/line-art-animation) (MIT,
TypeScript/SVG, a videóhoz fej nélküli Chrome és ffmpeg) vonalrajzos animációi két lépcsőben
kerülnek a stáblistába. Az első lépcső kódátvétel nélkül, külső eszközként használja: a projekt
nem kerül a CFA4-be, a Chrome nem lesz függőség.

- **Ismétlődő videóháttér:** az oldalstílus videó-hátterének új `loop` mezője (`true`): a
  videó újraindul, amíg az oldal tart. Minden futás saját klip egymás után, képkockahatáron, a
  háttérsávon (legfeljebb 1000); egyik sem hosszabb a videónál. A következő oldalba vezető átmenet
  az utolsó futásból indul; frissítéskor minden futás cserélődik. Az import válasza a
  `backgroundClips` listában adja őket (a `background` továbbra is az első).
- **Munkamenet a dokumentációban** ([`docs/credits.md`](credits.md), „Animated line-art
  backgrounds”): az animáció MP4-be renderelése a külső eszközzel, hurokhosszra vágva, majd
  ismétlődő háttérként vagy videócímkeként a stáblistába.
- **Qt6:** a háttér a lapok listájában „Ismétlődő videó: …”, minden nyelven.

### C13 – Ismétlődő videó egy cellában – **KÉSZ (2026-11-13)**

A „Not yet” lista első pontja, a C11 folytatása (a tulajdonos 2026-11-13-i kérésére: „foglalkozzunk
olyannal, ami nincs kész”): a cellában lévő videó (`{{Video walk.mp4 loop}}`; `loop`, `ismétlés`,
`ismételve`, a magasság előtt vagy után) újraindul, amíg az oldal tart, így egy vonalrajz-figura a
nevekkel együtt halad végig az oldalon. Minden futás saját klip egy sávon, egymás után,
képkockahatáron (legfeljebb 1000); a mozgásuk és az áttetszőségük az egész oldalra számolt görbe
megfelelő szelete, tehát gördülő oldalon és kártyán is úgy mozognak és tűnnek el, ahogy egyetlen
klip tenné. A háttérvideó (C11) ugyanazt a futásbeosztást használja.

### C14 – Horgas gerincek – **KÉSZ (2026-11-13)**

A „Not yet” lista következő pontja (Cinecred-hűség), a Cinecred nyilvános útmutatója szerint
(tisztaszobás: a forráskódját nem néztük): a `Spine Position` cellában `Hook N From-To dx dy`
(`Horog …`) a következő blokkokat egy N gerinccel korábbi gerincre akasztja; a pontok `Top`,
`Middle`, `Bottom` (`teteje`, `közepe`, `alja`), alapból `Bottom-Top`, a távolságok képpontban.
A horgas gerinc blokkjai 0-tól rakódnak, majd a horog helyére tolódnak; ami utánuk jön, minden
korábbi alá kerül; ha egy gerinc a lap teteje fölé kerül, a lap felfelé nő. A túl messzire mutató
horog figyelmeztetés; a segédvonalak és a tulajdonságok a horog szerinti helyet mutatják, a Qt6
minden nyelven.

Ami még hátra van a listából: az egységes törzsszélesség (C15b), az online táblázatok (a `cfa4-fetch`-re
vár), a Cinecred-projekt írása (csak kérésre).

### C15 – A kártya gerincének pontja – **KÉSZ (2026-11-14)**

A „Not yet” lista következő pontja (Cinecred-hűség), a Cinecred nyilvános útmutatója szerint
(cinecred.com/guide/credits-spreadsheet, „Spine Position”; tisztaszobás: a forráskódját nem
néztük): kártyaoldalon a `Spine Position` cella vízszintes és opcionálisan függőleges eltolást ad
a képközéptől (`150 -50`, képpontban, negatív: balra, fel); a gerinc alapból függőlegesen a pont
körül középre kerül, `Below` (`alatta`) esetén a pontból indul lefelé, `Above` (`fölötte`) esetén
ott ér véget. Minden gerinc (a párhuzamos oszlopaival együtt, mint egy egység) a saját pontjára
kerül, nem az előző alá: ez a korábbi viselkedést változtatja meg azokon a kártyákon, ahol több
vízszintes gerincpozíció volt (eddig egymás alá rakódtak, most egymás mellett állnak, mint a
Cinecredben). Gerincpozíció nélküli kártya ugyanúgy középre kerül, mint eddig. Gördülő és úszó
oldalon a függőleges rész figyelmeztetés, és nem hat. A segédvonalas bélyegkép a pontokat kis
rombusszal jelöli (a képközépen nem), az előnézet `cardPoint` és `spinePoints` mezőt ad, a Qt6
blokk-tulajdonságai minden nyelven mutatják a pontot. Kártyán a horgas gerinc (C14) a gyökérgerincével együtt mozog.

### C15b – Egységes törzsszélesség – **KÉSZ (2026-11-14)**

A „Not yet” lista pontja, a Cinecred nyilvános útmutatója szerint (cinecred.com/guide/content-style/
grid-layout, „Harmonize Column Widths”; tisztaszobás: a forráskódját nem néztük): a tartalomstílus
új `harmonizeBody` mezője a rácsos törzs minden oszlopát a stílus legszélesebb oszlopának
szélességére hozza. A CFA4 rácsában egy blokk oszlopai eddig is egyforma szélesek voltak, így az
egységesítés az oldal azonos stílusú blokkjai között hat: a többoszlopos rácsok ugyanazokra az
oszlopokra kerülnek, vízszintes elrendezésben a lábak egy oszlopba állnak. Hatóköre az oldal, mint
a `harmonizeHeads`-é. Ami nem készült el (az útmutató többi beállítása): más stílusokra kiterjesztés,
bal/jobb igazítás eltérő oszlopszámnál, szellemcellák, a `@Break Harmonization` oszlop, a folyó
elrendezés cellaszélessége (a CFA4 folyó törzse egyetlen bekezdés, nincsenek cellái) és a
Cinecred-import megfelelő kulcsa. Új felületi szöveg és figyelmeztetés nincs.

### C12 – Animált vonalrajz-réteg Rustban, második lépcső (a jövő évi kiadásban) – **JÓVÁHAGYOTT TERV (2026-11-14)**

A tulajdonos döntése (2026-11-11): a vonalrajzos animáció saját grafikai elemmé válik a CFA4
renderelőjében, Chrome nélkül, a stáblistában, a címekben és az élő grafikában is.

- **Átvétel:** a projekt függőség nélküli mozgásmatematikája (lépésmegoldó, rugók és ingák, szél,
  napszak szerinti színpaletta) Rustra átírva. Az MIT a `docs/licensing.md` §3 szerint
  engedélyezett; az átvétel a reused-code registerbe kerül, a szerzői megjegyzéssel
  (`docs/rules/assets.md` §2).
- **Elem:** új grafikus réteg (vonalrajzos figura vagy jelenet paraméterekkel), a grafikus klipek
  közös renderelőjével; a stáblista oldalstílusa háttérként vagy rétegként használhatja.
- **Vezérlés:** motorparancsok és Qt6-felület, mint minden grafikánál.
- **Ütemezés:** a jövő évi kiadás; az L0–L2 a tulajdonos döntésére előrehozva, 2026 decemberétől (a terv v1.3, D7).
- **Részletes terv:** [`CFA4-LINEART-001`](plans/CFA4-LINEART-001.md) (D1–D7 eldöntve, a
  tulajdonos jóváhagyásával).

### C16 – Címjelenetek a stáblista-dokumentumban (CFA4-TITLE-CREDITS-001, 0.3–0.4) – **KÉSZ (2026-11-14)**

A CFA4-TITLE-CREDITS-001 terv illesztési melléklete szerint (0.3, 0.4, Q13–Q15, Q18).

- **C16a – oldaltípusok (kész):** új `Behaviour`: `title`, `opening`, `chapter`, `lowerThird`
  (`crates/credits/src/scene.rs`). Az ilyen oldal minden névsora egy `.fcgt` grafikasablont tölt ki
  (`template`: azonosító, név vagy fájl; `fields`: vezérlő → fej / törzs / láb), és önálló
  kártyaként kerül le; a fej a blokk első sorával megy. Beépített oldalstílusok `Title`, `Opening`,
  `Chapter`, `LowerThird` (magyarul is: `Cím`, `Nyitó`, `Fejezetcím`, `Alsó sáv`), beépített
  stáblista-sablon *Documentary*. A lánc többi része változatlanul működik: frissítés a
  táblázatból a kézi módosítások megtartásával (a kulcs a blokkból és a sablonréteg azonosítójából),
  ellenőrzés (kártyahossz, címbiztos terület), igazítás a zenéhez (kártyaként), élő cue (C10).
  Qt6: az oldalak listájában és az idővonal-sávon az új fajták, minden nyelven (34 katalógus), az
  engine új figyelmeztetései a `credits_messages.py` NOTES-ában. egui-felület nem készül (Q14).
- **C16b – szinkronhangok (Q18, 0.7, kész):** `Voice` / `Hang` / `Szinkronhang` oszlop (a CFA4
  minden nyelvén felismert oszlopnévvel), a hang saját oszlopban a nevek mellett (vízszintes
  elrendezés) vagy alattuk (függőleges); beépített `Voices` tartalomstílus (*szereplő – színész –
  hang*), `voice` betűstílus, `voiceLabel` címke (pl. „hangja: ”), `voiceGap`. Ellenőrzés: ugyanaz
  a név a szereplő- és a hanglistában eltérő írásmóddal `name-spelling` jelzést kap. Alsó sávban
  `voice` vezérlő, különben a szerep mellé kerül („Detective, hangja: …”). Beépített
  stáblista-sablon *Dubbed Version* szinkronstáb-blokkal. Qt6: a blokk tulajdonságai között
  „Hangok”, minden nyelven.

### C17 – Sablonkezelő (CFA4-TITLE-CREDITS-001 3.2, TC-F3; Q7, Q16, Q17) – **KÉSZ (2026-12-07)**

A melléklet 0.3 és 0.6 pontja szerint, friss main-ből (a 2026-11-15-i első indításból nem maradt kód).

- **Tartalmi fajták (Q7):** a terv 10 kategóriája (`Kind`: filmnyitók, filmzárók, hagyományos és
  görgetett stáblisták, szereplőbemutatók, dokumentumfilmes címek, alsó sávok, fejezetcímek,
  animált szöveg, műsor- és közvetítési grafikák) a forrás szerinti hármas (beépített / saját /
  projekt) mellett; a sablon `kinds` mezője, vagy ha nincs, az oldalstílusaiból kikövetkeztetve.
- **Mentés sablonként (Q16):** a kész stáblistából mentett sablon a szerkezetet viszi, a tartalmat
  nem: a nevek, szerepek, megjegyzések és hangok helyén mintaszöveg (`sample_from_table`), a
  stílus-, oldal-, térköz- és gerincoszlopok maradnak. A címoldalak, fejezetcímek és alsó sávok
  `.fcgt` grafikái a sablonba kerülnek (`graphics`), és ahol hiányoznak, a használatkor
  települnek. `basedOn`: beépített sablon új néven menthető, a beépített változatlan marad.
- **Műfajok (Q17):** 21 beépített műfaj, mindegyikhez legalább egy beépített sablon
  (`cfa4-genre-*`, saját tervezés, MIT/Apache, csak a beépített betűkkel), a műfaj nevével
  minden nyelven. Saját műfaj felvehető, átnevezhető, törölhető (a beállításokban, és a sablonnal
  együtt utazik), a beépített csak elrejthető.
- **Import/export:** `.cfa4credtpl` fájlba bármely sablon (a beépített másolata `user-` azonosítót
  kap); import a saját vagy a projekt sablonjai közé.
- **Qt6:** *Sablonok…* a Stáblista ablakban: egy böngésző a stáblista- és a grafikai sablonoknak,
  fajta-, műfaj-, hely- és szövegszűrővel, előnézeti képpel, *Használat*, *Mentés másként…*,
  *Importálás…*, *Exportálás…*, *Törlés*, *Műfajok…*; minden kész nyelven (32 katalógus).
  egui-felület nem készül (Q14).
- Nyitott, a későbbi fázisokhoz kötve: a C18–C22 elemei (tipográfia, mozgás, átmenetek, narráció,
  a kézi módosításokból a stílus) a megvalósulásukkal kerülnek a sablonba.

### C18 – Tipográfia (CFA4-TITLE-CREDITS-001 2.1 B, TC-F2) – **KÉSZ (2026-12-08)**

A melléklet 0.3 pontja szerint, négy egymás utáni PR-ban (C18a–C18d), friss main-ből.

- **C18a – körív, perspektíva, ragyogás – KÉSZ (2026-12-07):** a szövegréteg *Text Warp*
  csoportja: `arc` (a szöveg szélessége ennyi fokos körívre hajlik; pozitív felfelé ível),
  `persp_tilt` / `persp_turn` (döntés a vízszintes, fordítás a függőleges tengely körül),
  `persp_distance` (nézőtávolság); mind kulcsképkockázható. A torzítás a kész elrendezés
  körvonalain fut (`cfa4_text::warp`), így a tördelés, a karakterstílusok és a színátmenet
  megmarad; a kijelölődoboz és a háttérdoboz a torzított szöveget követi. Függőleges szöveg nem
  torzul. A Megjelenés csoportban *Glow* (ragyogás: szín, átlátszatlanság, méret, elmosás) minden
  rétegen, az árnyék fölött, a kitöltés és a körvonalak alatt. Qt6: *Text Warp* szakasz és
  *Glow* sor az Essential Graphics szerkesztőjében, 32 nyelven.
- **C18b – maszkolás réteggel, felfedés – KÉSZ (2026-12-08):** a *Mask and Reveal* csoport
  minden rétegen. `mask` (*Mask with Layer*): a réteg nem rajzolódik ki, hanem ahol tintája van,
  ott megtartja (`mask_invert`: kivágja) az alatta lévő rétegeket a grafikán belül; a klip alatti
  képhez nem nyúl. `reveal` (balról jobbra, jobbról balra, fentről le, lentről fel, középről) és a
  kulcsképkockázható `reveal_progress` (0 % rejtett, 100 % látszik) és `reveal_softness` (lágy
  él, px): szövegfelfedés törlő átmenettel. A GPU-terv szűk képe ugyanígy maszkol. Qt6: *Mask
  and Reveal* szakasz az Essential Graphics szerkesztőjében, 32 nyelven.
- **C18c – betűnkénti animáció – KÉSZ (2026-12-08):** a szövegréteg *Character Animation*
  csoportja: `char_anim` (betűk, szavak vagy sorok), `char_order` (előre, visszafelé, középről,
  véletlen, de mindig ugyanabban a sorrendben), a kulcsképkockázható `char_progress` (0 % minden
  egység a kezdőállapotában, 100 % a beírt szöveg) és `char_overlap` (0 % egymás után, 100 %
  egyszerre), valamint a kezdőállapot: `char_offset`, `char_scale`, `char_rotation`,
  `char_opacity`. Minden egység a saját közepe körül, lágyított görbével áll a helyére
  (`cfa4_text::charfx`); a C18a torzítással együtt is működik, az aláhúzás nem animálódik. Qt6:
  *Character Animation* szakasz az Essential Graphics szerkesztőjében, 32 nyelven.
- **C18d – a stáblista-stílusok is elérik – KÉSZ (2026-12-08):** minden betűstílus (`body`,
  `head`, `tail`, `voice`, így minden tartalomstílus) új, elhagyható mezői: `arc`,
  `perspectiveTilt` / `perspectiveTurn` / `perspectiveDistance`, `glow`, `animate` (betűnkénti
  animáció: egység, sorrend, átfedés, kezdőállapot, `frames`) és `reveal` (irány, lágy él,
  `frames`); a szövegréteg C18a–C18c paramétereire képeződnek le, a képpontértékek a képmérettel
  skálázódnak. Kártyán a blokk belépésekor (a lépcsőzéssel együtt), gördülő és futó oldalon
  akkor indul, amikor a szöveg beér a képbe; közönséges kulcsképkockák, utólag szerkeszthetők.
  A használatlan mezők nem kerülnek a mentett stílusba, így a régi fájlok változatlanok. A
  stílusok JSON-ban élnek (külön Qt-szerkesztőjük nincs), új felületi szöveg nem kellett. A
  *Mask with Layer* nem kapott stílusmezőt: egy stáblistaoldalon a szöveg maszkként a többi
  blokkot takarná el.

### C19 – Mozgás és kompozíció (CFA4-TITLE-CREDITS-001 2.1 C, D, TC-F2) – **KÉSZ (2026-12-13)**

A C18 mintájára egymás utáni PR-okban, friss main-ből: C19a keverési módok, C19b médiaréteg,
C19c rétegcsoportok közös animációja, C19d 2.5D kamera.

- **C19a – rétegenkénti keverési módok – KÉSZ (2026-12-08):** a grafika minden rétegén *Blend
  Mode* (a klip Opacity-jének 27 módja, Normaltól Luminosityig) a Transform csoportban. A réteg
  az alatta lévő rétegekkel keveredik a grafikán belül; a grafika ilyenkor külön képben áll össze
  (mint a C18b maszkjánál), így a CPU- és a GPU-út ugyanazt adja, a klip alatti képhez pedig a klip
  saját Opacity › Blend Mode-ja ér. Ismeretlen mód (ellenséges fájl) = Normal. Qt6: *Blend Mode*
  sor az *Align and Transform* szakaszban; a módok nevei már mind a 32 katalógusban megvannak.
- **C19b – médiaréteg – KÉSZ (2026-12-11):** új rétegtípus (`graphic_media`): a projekt egy kép-
  vagy videoeleme a grafikán belül, dobozban (*Fit* / *Fill* / *Stretch*, saroklekerekítés,
  *Media Start*, *Loop*); árnyék, ragyogás, körvonal, maszk, felfedés és keverési mód a többi
  rétegéhez hasonlóan. A réteg projektelemre hivatkozik, nem fájlútvonalra:
  a *Remove Unused* és az *Export Selection as Project* megtartja; szekvencia és grafika nem
  tehető bele (önmagát tartalmazhatná). Hiányzó elem, sablon-előnézet vagy más projektbe vitt
  sablon esetén a réteg üres. Lejátszás, export és a GPU-út ugyanazt a képet kapja. Parancs:
  `graphics.newMedia` (alapból a Project panelen kijelölt elem). Qt6: *Media* szakasz és
  *New Media Layer* gomb az Essential Graphics panelen; az új szöveg mind a 32 katalógusban.
- **C19c – rétegcsoportok közös animációja és szinkronja – KÉSZ (2026-12-12):** új rétegtípus
  (`graphic_group`), amely maga nem rajzol: a tagjai (`layer.group` = a csoport uid-ja) vele
  együtt mozognak, fordulnak, méreteződnek, halványulnak és rejtőznek. Szinkron: *Stagger*
  (másodperc tagonként) és *Order* (Forward / Backward / From Center / Random): a `k`-adik tag
  `k` × Stagger késéssel kapja a saját kulcsképkockáit és szövegeffektjét. Csoport nem kerül
  csoportba; elveszett csoport tagja változatlanul látszik. A tagok saját sorrendje, maszkja és
  keverési módja megmarad; gördülésnél a csoport a tagokkal együtt halad. Parancsok:
  `graphics.group`, `graphics.ungroup` (egy-egy visszavonási lépés). Qt6: *Group* / *Ungroup*
  gomb, behúzott tagok a rétegek listájában, *Group* szakasz (Stagger, Order); az új „Stagger”
  szöveg mind a 32 katalógusban.
- **C19d – 2.5D kamera – KÉSZ (2026-12-13):** minden rétegnek *Depth* tulajdonsága van, és a
  grafikának lehet egy kameraréteg (`graphic_camera`, maga nem rajzol): *Position* (amit néz, a
  kép közepén), *Rotation* (dőlés), *Z Position* (közelítés), *Perspective Distance*; mind
  kulcsképkockázható, így kamerapálya rajzolható. A `z` mélységű réteg `Perspective Distance + z −
  Z Position` távolságra van, és ezzel arányosan kicsinyedik vagy nő, ezért pásztázáskor a közeli
  rétegek többet mozdulnak (parallaxis); a kamera mögötti réteg nem látszik. A rétegek sorrendje,
  maszkja és keverési módja marad (nincs mélység szerinti rendezés); a csoport mélysége a tagokra
  hat. A teljes 3D jelenet továbbra is a `VISION.md` 8. pontjának nyitott döntése. Parancs:
  `graphics.newCamera`. Qt6: *Camera* gomb és szakasz, *Depth* sor; új szöveg nem kellett. **A C19
  ezzel kész.**

### C20 – Átmenetek (CFA4-TITLE-CREDITS-001 2.1 F, TC-F2) – kész

A közös átmenet-rendszerben (az idővonalon külön szerkeszthető objektum) a fény- (*Flash*,
*Flare*, *Light Leak*, *Glow*…), elmosásos (*Blur Dissolve*, *Zoom Blur*, *Directional Blur*…) és
kameramozgásos (*Motion Camera*, *Cross Zoom*) átmenet már megvan; a C20 a hiányzókat adja hozzá,
egymás utáni PR-okban, friss main-ből: C20a maszkos átmenet, C20b tipográfiai átmenet (begépelt
szöveg), C20c az átmenetek a stáblista-oldalstílusból.

- **C20a – maszkos átmenet:** új átmenet (*Mask Reveal*, `mask_reveal`, a *Wipe* mappában): az
  átmenetnek saját maszkja van (ellipszis, téglalap vagy a Program monitoron szerkesztett útvonal,
  sorozatpixelben), a B kép ebben jelenik meg, és a maszk a középpontja körül nő, amíg a képet be
  nem fedi. *Start Size* > 0: a rajzolt méret adott részéről indul (B előbb abban tűnik fel);
  fordított maszk: a kép széleitől zár a maszk felé; a maszk *Feather* és *Expansion* értéke, a
  szegély és az élsimítás hat. A maszk nem animált (az átmenet animálja), nem követhető, objektumból
  nem vágható. Parancsok: `masks.*` `transition` címzéssel (`add`, `select`, `set`, `remove`,
  `list`, a csúcs- és mozgatóparancsok), `transitions.inspect` `takesMasks` / `masks`. Qt6: az
  átmenet Effect Controls nézetében *Mask* sor (ellipszis / téglalap), maszkonként kijelölés a
  Program monitorhoz, *Inverted*, *Feather*, *Expansion*, törlés; új szöveg: *Mask Reveal*, *Start
  Size*, *Expansion* (32 katalógus).
- **C20b – tipográfiai átmenet:** új átmenet (*Text Reveal*, `text_reveal`, a *Text* mappában):
  a begépelt szöveg (*Text*, *Font*, *Bold*, *Size* a képmagasság százalékában, *Center*) előbb az A
  képen jelenik meg, a betűiben a B képpel, aztán a nézet berepül a szöveg közepéhez legközelebbi
  legvastagabb betűszárba, amíg a B be nem tölti a képet. A szöveg egyszer rajzolódik, a nagyítás az
  előjeles távolságmezőjét mintavételezi, így az élek nagyításkor is élesek; a képnél szélesebb sor
  kisebb lesz, üres szöveg sima áttűnés, a túl hosszú szöveg 64 karakternél véget ér. Qt6: az
  átmenet Effect Controls nézetében szövegmező a *Text* paraméterhez; új szöveg: *Text Reveal*,
  *Bold* (32 katalógus).
- **C20c – átmenetek a stáblista-oldalstílusból:** az oldalstílus `transition` mezője a fény-,
  elmosásos, kamera-, maszkos és tipográfiai átmenetet magyar és rövid névvel is elfogadja
  (`villanás`, `fényszivárgás`, `ragyogás`, `elmosás`, `kamera`, `kameramozgás`, `maszkos
  feltárás`, `szöveges feltárás`…), az új `transitionParams` mező az átmenet saját paramétereit
  állítja azonosító vagy név szerint (számot a tartományán belül, igaz/hamis, szöveg, `#rrggbb`,
  `[x, y]`, opció neve vagy sorszáma; ismeretlen paraméter vagy rossz típusú érték figyelmeztetés
  és alapérték). A *Text Reveal* saját szöveg nélkül a következő oldal első sorát gépeli. Az
  átmenet a paramétereivel kerül a vágásra (és a hátterek közé), a stáblista-előnézet JSON-ja
  `params` mezőt kap; a Qt6 Credits munkaterület az átmenet nevét (az új típusokét is,
  fordítva) és a Text Reveal szövegét mutatja. **A C20 ezzel kész.**

### C22 – Kétirányú kapcsolat (CFA4-TITLE-CREDITS-001 19.3)

A 2026-12-24-i sorrendmódosítás (C22 → C23 → C21) szerint, egymás utáni PR-okban, friss main-ből.

- **C22a – kézi módosítások a dokumentumban:** a `.cfa4credits` 2. változata `edits` mezőben
  rétegkulcsonként tárolja a kézzel módosított réteget és az alapállapot (a generált réteg)
  ujjlenyomatát. A `graphics.credits.save` elhelyezett stáblistából (`clip` vagy kijelölés)
  beleírja (`edits` a válaszban); az `import` visszarakja (azonos elrendezésnél csak a módosított
  beállításokat, különben a teljes réteget; `keptEdits` / `lostEdits`), a frissítés pedig a
  szokott módon megtartja, mert a módosítás az idővonalon él (az oldalak a dokumentumot a
  módosítások nélkül tárolják). Módosítás nélkül a fájl 1. változatú marad, így a régebbi CFA4 is
  megnyitja. Ellenséges bemenet: legfeljebb 4096 módosítás, `MAX_DOC_BYTES`; ismeretlen kulcs vagy
  más fajta réteg kimarad, sérült módosítás hiba, semmi sem kerül az idővonalra.
- **C22b – a stáblista egy objektumként:** a `graphics.credits.select` a csoport minden oldalát,
  hátterét és képét kijelöli, így együtt mozgatható, másolható és törölhető (egy-egy visszavonás);
  a Qt6 idővonalon a stáblista-oldal helyi menüjében *A teljes stáblista kijelölése*. A Credits
  munkaterület a kijelölt stáblistát mutatja (a `graphics.credits.preview` és `.thumbnail`
  `clip`-et is elfogad).

## 5. Sorrend és függőségek

```text
C1 kapcsolt stáblista ─┬─> C2 ellenőrzések ─> C3 zene
                       └─> C6 sablonok ─> C7 Cinecred-import
C4 háttér / átmenet ───> C5 gazdagabb elrendezés
Qt6 felület (F8, #48–#54) ─> C8 Qt6 munkaterület
C8 ─> C9 csomagolás és együttélés ─> C10 élő grafika ─> CFA4-LIVE-STUDIO-001 (élő stúdió, műsorterv)
C4 háttér ─> C11 ismétlődő videóháttér (vonalrajz, 1. lépcső) ─> C13 ismétlődő videó cellában ─> C12 vonalrajz-réteg Rustban (jövő év)
```

Sorrend: **C1 → C2 → C3 → C4 → C5 → C6 → C7 → C8 → C9 → C10** (mind kész, 2026-11-09). Minden fázis a motorral együtt a Qt6-os
felületét is megkapja (C8 folyamatosan), egui-felületet nem.

## 6. Kész-feltételek (az eredeti §32 helyett)

Egy fázis akkor kész, ha:

- a `cfa4-credits` és az engine tesztjei lefedik (beleértve az ellenséges bemenetet:
  sérült táblázat, hiányzó fájl, abszurd számok – soha nem omlik össze);
- a látható eredményről renderelt képkocka készült, és ellenőrizve lett;
- a dokumentáció ([credits.md](credits.md), ADR F10) frissült;
- a kapuk zöldek: `fmt`, `clippy -D warnings`, tesztek, `xtask layers`, `xtask assets`,
  `cargo deny check licenses`.

A teljes stáblista-képesség akkor kész, ha C1–C7 és C8 kész, és egy valódi Ubuntu 26.04
gépen (Kubuntu referenciagép) végigvitt munkamenet igazolja: táblázat → stáblista → módosítás
→ újratöltés → zenéhez igazítás → export.

## 7. Az eredeti tervből kihagyott vagy halasztott részek

| Eredeti pont | Döntés | Indok |
|---|---|---|
| §3 Story/Screenplay híd | halasztva | a CFA4-ben nincs forgatókönyv-alkalmazás; a táblázat tölti be ezt a szerepet |
| §11 saját hangrendszer | kihagyva | a CFA4 idővonala és keverője ezt már tudja |
| §14 önálló alkalmazás | halasztva | munkaterület a CFA4-en belül (C8); lásd 8. pont |
| §17–19 OBS, élő adás, Show/Rundown | **C10 kész; a folytatás a CFA4-LIVE-STUDIO-001** | a tulajdonos döntései: 2026-10-25 tervezet, 2026-11-09 megvalósítás (C10); az OBS-képességek és a műsorterv a [CFA4-LIVE-STUDIO-001](plans/CFA4-LIVE-STUDIO-001.md) tervben |
| §21, §25, §32 HRB, Model Router, Canonical Gate, Evidence Registry, visszamenőleges audit | kihagyva | FA3-intézmények; a CFA4-ben a tesztek, ADR-ek és a kiadási kapuk (F9) felelnek meg nekik |
| §2 teljes `.fa3credits` séma (személyek, cégek, jogi adatok, revíziók) | szűkítve | a `.cfa4credits` (C1) a forrást, a stílust és a sorokat tárolja; a teljes produkciós adatmodell csak Story-híddal lenne értelmes |

## 8. Döntések a tulajdonosnak

1. ~~Kell-e önálló stáblista-alkalmazás?~~ **Eldöntve (2026-10-25): csak Qt6**, a CFA4-en belül.
2. ~~Kerüljön-e be az élő adás?~~ **Eldöntve (2026-10-25): igen, egyelőre tervezetként** (C10,
   `VISION.md` #60).
3. ~~Külön `.cfa4credits` fájl?~~ **Eldöntve (2026-10-25): igen** – C1 része, kész.
4. ~~A C1 → C7 sorrend?~~ **Eldöntve (2026-10-25): igen.**
5. ~~A C8–C10 indítása?~~ **Eldöntve (2026-11-09): mehet**, mert a Qt6 a végéhez közeledik; ütközésnél
   a Qt6 megy előre, a lánc utólag igazodik.
6. ~~Az OBS funkcióinak beépítése és a műsorterv?~~ **Eldöntve (2026-11-09):** külön terv,
   [CFA4-LIVE-STUDIO-001](plans/CFA4-LIVE-STUDIO-001.md) (jóváhagyva), külön munkamenetben.
7. ~~A `line-art-animation` használata a stáblistában?~~ **Eldöntve (2026-11-11): két lépcsőben** –
   ebben a kiadásban külső eszközként, ismétlődő videóháttérrel (C11), a jövő éviben saját
   Rust-rétegként (C12).
