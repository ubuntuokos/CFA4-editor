# Hogyan bizonyítsa a CFA4, hogy a kimenete lejátszható, külön lejátszógép nélkül

Állapot: **VÉGLEGES 1.0, jóváhagyva** (István, 2026-11-29 19:37; a 6. rész döntései beépítve). Terv-azonosító: CFA4-PLAYOUT-VERIFY-001 (megvalósítás: ISDCF-12 csomag). A fejlesztés István kérésére áll; a megvalósítás a fejlesztés újraindításakor indul. Md-fájl, nem PR.
Kiváltó kérdés (István): a CFA4 nem lejátszó szerver, de mivel videót állít elő, valahogy bizonyítani kell, hogy lejátszható, úgy, hogy ehhez ne kelljen külön gép.
Kapcsolódó: `plan-proposals/isdcf-dokumentumok-2026-11-29.md` (RDD 52 profil, felirat-, hang-szabályok), `docs/plans/DCP-VALIDATION-2026-10-27.md`, `docs/plans/CFA4-CINECERT-001-v2.3.md` (WP04 gate).

## 1. Tények (mi van ma)

- A CINECERT WP04 gate-je szerint a DCP-írás akkor kész, ha Clairmeta `check` és `dcpverify` hiba nélkül fut, az `asdcp-info` minden track file-t olvas, **és legalább egy valós lejátszón (szabad szoftveres lejátszó vagy partnermozi szervere) dokumentált lejátszási próba van**. Ez az utolsó feltétel kell külön gép.
- A `cfa4-j2k` teljes, clean-room JPEG 2000 Part 1 és HTJ2K **dekóder** (`decode.rs`, `t1.rs`, `t2.rs`, `dwt.rs`), és enkóder is. A `cfa4-mxf` olvassa a track file-okat, a `cfa4-dcp` a CPL/PKL/ASSETMAP-ot, az aláírásokat és a KDM-et (`open_kdm`), a `cfa4-dcp-validate` ezekre épül.
- A `dcp-validate` a J2K-t **csak szerkezetileg** nézi („nem keverhető össze a teljes dekódolással”, F07), tehát ma senki nem dekódol le minden képkockát a kiadott csomagból.
- A külső motorok (dcp_inspect, `dcpverify`, Clairmeta, `asdcp-info`) külön folyamatban futnak, kód nem kerül át; ez független vélemény, de géptípust nem helyettesít.
- A CFA4 importálni tud DCP-t (`dcp_import`), de ez az idővonalra tölt be, nem a kiadott csomagot játssza le.
- A mozi-szerverek a gyakorlatban eltérnek a szabványtól (ez az oka az ISDCF Doc 2/5/12-nek és az RDD 52-nek), ezért a szabványnak való megfelelés nem garantálja minden szerveren a lejátszást.

## 2. Következtetés

A lejátszhatóság **nem egyetlen bizonyíték**, hanem rétegek. Géptípus nélkül is bizonyítható, hogy a csomag (1) szabványos, (2) mindenestül dekódolható, két egymástól független dekóderrel azonos eredménnyel, (3) betartja a DCI dekóder terhelési határait, (4) a hang, felirat és időzítés a helyén van, és (5) a kép megegyezik azzal, amit exportáltunk. Azt viszont **nem** lehet gép nélkül bizonyítani, hogy egy adott szervermodell (egyedi hibákkal) lejátssza; erre marad az RDD 52 (Bv2.1) profil, amelyet pont a szerverek közös nevezőjére írtak, és az opcionális valódi próba.

## 3. Javaslat: „lejátszás-ellenőrzés” (playout verification) a CFA4-ben

Egy fejnélküli parancs (`cfa4-cli dcp-playout-check <csomag>`, ugyanez a GUI-ban „Ellenőrző lejátszás” néven), amely a **kiadott csomagot** olvassa vissza, nem az idővonalat. Szabály-azonosítók: `DCP.PLAY.*` (a `dcp-validate` rendszerében, ugyanazzal a jelentésmodellel).

| Réteg | Mit csinál | Mit bizonyít |
|---|---|---|
| L1 Behozatal | Úgy fedezi fel a csomagot, mint egy szerver: ASSETMAP a gyökérben vagy első szintű könyvtárakban (Doc 3), PKL hash és méret, CPL-hivatkozások, aláírások | A csomag ingestálható |
| L2 Feloldás | A teszt-KDM-mel kibontja a titkosított essence-t, ellenőrzi a MIC-et és az HMAC-et, a KDM-formát (Doc 5) | A titkosítás helyes, a kulcs a CPL-hez tartozik |
| L3 Teljes dekódolás | Minden képkockát dekódol a `cfa4-j2k`-val **és** egy független oracle-lel (OpenJPEG `opj_decompress`, külön folyamatban); képkockánként összehasonlítja az X′Y′Z′ eredményt | Két független dekóder azonosat ad, tehát nem a saját dekóderünk hibája takar el hibát |
| L4 Terhelési határ | Képkockánkénti és komponensenkénti bájtméret, kitartott bitráta (DCSS: 250 Mbit/s, komponensenként 200), tile-part és TLM, a 4K „2K-rész” határa | A media block dekódere képes feldolgozni |
| L5 Hang | PCM 24 bit, 48 kHz, csatornakiosztás és MCA az RDD 52 szerint, a reel-határon képkocka-pontos hossz, csupa nulla a kijelölt csatornákon | A hang a megfelelő kimenetre jut és szinkronban van |
| L6 Felirat | A felirat-dokumentum kirajzolása a csomagban lévő fonttal és PNG-vel, az időzítés a CPL-hez képest | A felirat ténylegesen megjelenik |
| L7 Idővonal | A reelek és sávok hossza egyenlő, az EntryPoint és Duration helyes, a markerek a helyükön | A lejátszási lista végigfut hiány nélkül |
| L8 Hűség | A visszaolvasott képet összeveti az export forrásával (ΔE vagy PSNR az X′Y′Z′ térben, a gamma 2.6 és DCI-fehérpont szerint), hangnál mintaazonosság | A csomag azt tartalmazza, amit exportáltunk |

Kimenet: **bizonyíték-jelentés** (JSON és olvasható md) a csomag hash-ével, a CFA4 és az oracle verziójával, szabályonkénti eredménnyel és szabványhivatkozással, mintakockákból kontaktlappal és a hang hullámformájával. A jelentés az átadott csomag mellé kerül.

## 4. A gate módosítása

- Mostani WP04 gate: külső validátorok **és** dokumentált valódi lejátszási próba.
- Javasolt gate: külső validátorok hibamentesek **és** a lejátszás-ellenőrzés L1–L8 `PASS` **és** a két dekóder képkockánként egyezik. A valódi lejátszási próba **opcionális, nem blokkoló** kiadási ellenőrzés marad (partnerrel vagy szabad szoftveres lejátszóval), amikor van rá lehetőség.

## 5. Határok és kockázatok

- Ez a bizonyíték „szabványos és dekódolható”, nem „minden szerveren lejátszik”. A jelentésnek ezt ki kell mondania, nem szabad lejátszási garanciaként megfogalmazni.
- A saját dekóder szerzői elfogultsága ellen van az L3 független oracle-je; ha az OpenJPEG és a `cfa4-j2k` eltér, a találat hiba a vizsgálatban, nem a csomagban, amíg kiderítjük.
- Az OpenJPEG BSD, külön folyamatban futtatva oracle; a GPL-es eszközök (`dcpverify`, dcp_inspect) a mostani szabály szerint csak futtatva, kódátvétel nélkül.
- Függőségek: az RDD 52 profil és az MCA-olvasás (ISDCF-javaslat A és C csomagja), valamint a felirat-kirajzoló (`captions`) újrahasznosítása az L6-hoz. Az L3 az első olyan szabály, amely teljes dekódolást végez, ezért külön `DCP.PLAY.*` azonosítót kap, nem a `DCP.J2K.001`-et módosítja.
- Idő: a teljes dekódolás lassabb a valós időnél 4K-ban; az L3 mintavételes (`gyors`) és teljes (`kiadási`) módot kapjon.

## 6. Döntések (István, 2026-11-29 19:36)

1. A lejátszás-ellenőrzés (L1–L8) **bekerül** a tervbe a DCP-VALIDATION és a CINECERT WP04 mellé: igen.
2. A WP04 gate-ben a valódi, külső gépen végzett lejátszási próba **opcionális, nem blokkoló**: elfogadva a 4. rész szerint.
3. A bizonyíték-jelentés **elég**, ha a csomag a saját gépen lejátszható (a CFA4 lejátszás-ellenőrzése a kiadott csomagon). Külön szerverkompatibilitási vállalás nincs; a jelentés továbbra is kimondja, hogy ez szabványosságot és dekódolhatóságot bizonyít, nem egy adott szervermodell lejátszását.

Következmény a tervben: a WP04 gate szövege így módosul: külső validátorok hibamentesek, **és** a lejátszás-ellenőrzés L1–L8 `PASS` a kiadott csomagon, **és** a két dekóder képkockánként egyezik. A „saját gépen lejátszható” feltétel a GUI-s „Ellenőrző lejátszás” és a fejnélküli parancs sikeres lefutása ugyanazon a gépen, amelyen a csomag készült.
