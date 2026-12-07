# F2h – DVD-Audio LPCM dekódolás és DSD (VÉGLEGES terv)

**Állapot:** VÉGLEGES, JÓVÁHAGYVA (István, 2026-11-29 06:27 UTC: „javaslatait elfogadom … a tervet jóváhagyom és véglegesítsd mehet a fejlesztése a végleges terv alapján”). A sorrend szerint az F2g után jön (F2b→F2c→F2n→F2m→F2d→F2g→**F2h**→F2i→F2e→F2a).
**Terv-sor:** `docs/plans/CFA4-FFMPEG-9.1-001.md`, F2h: „DVD-Audio LPCM dekódolás, DSD kódolás”.

## Mi ez, röviden
Két hiányzó hangútvonal:
1. **DVD-Audio LPCM:** a DVD-Audio lemezek `.aob` fájljaiban lévő PCM-hang. Ez nem azonos a DVD-Video LPCM-mel, amit már olvasunk: más a fejléc, két csatornacsoportja van (a két csoportban eltérő bitmélység és mintavétel lehet), és csatorna-hozzárendelési táblát használ.
2. **DSD (Direct Stream Digital):** az SACD és a hi-fi letöltések 1 bites formátuma (`.dsf`, `.dff`). Ma egyáltalán nem nyitjuk meg, és nem is írjuk.

## Mit ad az FFmpeg 9.1 (a `-codecs`, `-formats`, `-h` kimenetből)
- `pcm_dvda` dekóder („PCM signed 16|20|24-bit big-endian for DVD-Audio media”). Kódoló nincs hozzá.
- `dsf` és `iff` (DSDIFF) demuxer, `dsd_lsbf`, `dsd_msbf` és planar dekóderek, valamint `dst` dekóder (tömörített DSD).
- `dsd_msbf` kódoló, de csak kész 1 bites (`AV_SAMPLE_FMT_DSD`) jelet csomagol. PCM-ből DSD-t nem tud előállítani: a swresample „Conversion to DSD is not supported” hibát ad, és nincs `dsf` muxer. A DSD kódolásnál tehát az FFmpeg nem lehet a kódoló, csak a visszaolvasó orákulum.
- `mlp` dekóder és kódoló. DVD-Audión az LPCM mellett MLP is lehet.

## Mit csinál ma a CFA4
- **DVD-Video LPCM:** olvassuk (`crates/codecs/src/mpeg.rs`, `LpcmDvd`), és MPEG-2 PS-be írjuk is (`mpeg_out::pack_dvd_lpcm`).
- **MLP:** a `crates/truehd` ismeri az MLP (0xF8726FBB) szinkronszót.
- **DVD-Audio LPCM, `.aob`, DSD:** egyiket sem kezeljük.

## Javasolt lépések (két PR)
**F2h-1 – DVD-Audio LPCM behozatal**
1. `.aob` megnyitása MPEG-2 PS-ként, a private stream 1 DVD-Audio LPCM al-folyamának felismerése, a DVD-Audio LPCM fejléc (csoportonkénti bitmélység és mintavétel, csatorna-hozzárendelés) olvasása.
2. Saját Rust dekóder: 16/20/24 bit, 44,1–192 kHz, legfeljebb 6 csatorna. A két csoport eltérő mintavételénél a 2. csoportot a CFA4 szokásos újramintavételezőjével igazítjuk az elsőhöz.
3. Tesztminták: az FFmpeg nem tud `pcm_dvda`-t kódolni, ezért egy saját tesztíró állítja elő az `.aob` mintákat, az FFmpeg pedig dekódolja őket (orákulum: mintára pontos egyezés). Médiafájl nem kerül a repóba.
4. Dokumentáció: kodek- és formátum-paritás, terv-sor.

**F2h-2 – DSD behozatal és kivitel**
5. DSD behozatal: `.dsf` és `.dff` (tömörítetlen DSD64, DSD128, DSD256). Saját decimáló szűrő (1 bit → 32 bit float PCM, 88,2 vagy 176,4 kHz). Orákulum: az FFmpeg DSD-dekódere. Mivel más szűrőt használ, nem bitre egyezést várunk, hanem sávon belüli egyezést (20 kHz alatt, SNR- és amplitúdóküszöbbel).
6. DSD kivitel: új hangformátum a File ▸ Export ▸ Media alatt, „DSD (DSF)”, saját sigma-delta modulátorral (5. rendű, DSD64 2,8224 MHz). Az FFmpeg a `dsf` demuxerrel és a DSD-dekóderrel olvassa vissza, a visszafejtett jel és a forrás sávon belüli egyezését mérjük.
7. Menüből elérhető (Qt6 és egui), tesztekkel. Dokumentáció.

## Jóváhagyásra
- **A – kód forrása.** A1 (javasolt): saját Rust kód, az FFmpeg csak orákulum, mint az F2g-ben. A2: az FFmpeg-háttér dekódol (csak behozatalnál lehetséges).
- **B – bontás.** B1 (javasolt): két PR (F2h-1 DVD-Audio, F2h-2 DSD). A DSD behozatal és kivitel együtt megy, mert a DSD-tesztmintákat a saját modulátor állítja elő. B2: három PR (DSD behozatal és kivitel külön).
- **C – DSD kivitel köre.** C1 (javasolt): csak DSF, DSD64 és DSD128. C2: DSF és DFF, DSD256-ig.
- **D – tesztminták.** D1 (javasolt): csak saját előállítású minták (saját `.aob`-író és modulátor), letöltés nélkül, mint az F2g-ben.
- **E – DVD-Audio köre.** E1 (javasolt): közvetlenül megnyitott `.aob` fájlok, csak LPCM. Az MLP-t és az AUDIO_TS-navigációt (ATS IFO) a kodek-hátralékba írjuk. E2: az MLP-t is bekötjük a meglévő `crates/truehd`-hez. Ehhez saját AOB-író kell MLP-vel, mert az FFmpeg nem ír AOB-t.
- **F – DST (tömörített DSD a `.dff`-ben).** F1 (javasolt): a kodek-hátralékba kerül, és az ilyen fájl érthető hibaüzenettel nyílik. F2: most az FFmpeg-háttér dekódolja.

## Clean-room
Az AGENTS.md §2 szerint az FFmpeg forrását nem olvasom (sem a `pcm.c`-t, sem a `dsddec.c`-t, sem a `mpeg.c`-t), csak a nyilvános fejléceket és a `-h` kimenetet. A DVD-Audio LPCM fejléc nyilvános leírásokból jön (DVD-Audio AOB / private stream 1 közösségi dokumentáció). A DSF a Sony nyilvános „DSF File Format Specification” 1.01, a DSDIFF a Philips nyilvános 1.5-ös specifikációja. A sigma-delta modulátor és a decimáló szűrő tankönyvi (CIFB-topológia, FIR-ablakozás), saját kód.

## Ütközés
A `crates/codecs/src/mpeg.rs` és a `crates/export` (új hangformátum) érintett. Mindkettőhöz nyúltak már más szálak, ezért kezdés előtt ellenőrzöm a nyitott PR-okat, és ütközés esetén szólok a koordinátornak.

## Elfogadás
- F2h-1: a saját `.aob` minták mintára pontosan egyeznek az FFmpeg `pcm_dvda` dekódolásával (16/20/24 bit, két csoport, eltérő mintavétel).
- F2h-2: a DSD behozatal 20 kHz alatt legalább 90 dB SNR-rel egyezik az FFmpeg dekódolásával. A saját DSF kivitelt az FFmpeg megnyitja, és visszafejtve 20 kHz alatt legalább 90 dB SNR-rel egyezik a forrással.
- A kivitel elérhető a menüből, a kapuk és a teljes CI zöld.

## Becslés
F2h-1: 6–10 óra. F2h-2: 12–18 óra.

## Véglegesítés (2026-11-29)
István a javaslatokat elfogadta, és a tervet véglegesnek jóváhagyta (2026-11-29 06:27 UTC). A rögzített döntések:
- **A1:** saját Rust kód, az FFmpeg 9.1 csak orákulum (a DSD-kódolásnál csak visszaolvasó orákulum, mert PCM-ből nem tud DSD-t készíteni).
- **B1:** két PR. F2h-1: DVD-Audio LPCM behozatal (`.aob`). F2h-2: DSD behozatal (`.dsf`, `.dff`) és DSF kivitel.
- **C1:** DSD kivitel csak DSF-be, DSD64 és DSD128.
- **D1:** csak saját előállítású tesztminták (saját `.aob`-író, saját modulátor), letöltés nélkül.
- **E1:** DVD-Audio: közvetlenül megnyitott `.aob`, csak LPCM. Az MLP és az AUDIO_TS-navigáció (ATS IFO) a kodek-hátralékba kerül.
- **F1:** a DST (tömörített DSD) a kodek-hátralékba kerül, az ilyen fájl érthető hibaüzenettel nyílik.
- Clean-room: FFmpeg-forrás nem, csak nyilvános fejlécek, `-h` kimenet és nyilvános formátumleírások.

Fejlesztés sorrendje: F2h-1, majd F2h-2.

## Munkanapló
- 2026-11-29: a DVD-Audio LPCM nyilvános leírása hiányos. Az elérhető forrásokból csak a fejléc bitmélység- és mintavétel-nibble-jei derülnek ki (0 = 16, 1 = 20, 2 = 24 bit; 0 = 48, 1 = 96, 2 = 192, 8 = 44,1, 9 = 88,2, A = 176,4 kHz; F = a csoport nem használt). A 21 tételes csatorna-hozzárendelési tábla és a két csoport mintáinak csomagolása hiányzik belőlük. A dvd-audio.sourceforge.io leírása 403-at ad, a Wikipédiában nincs benne. Az FFmpeg forrását nem olvashatom (AGENTS.md: „no copied FFmpeg source”). Emiatt tervmódosítás kell, lásd a G pontot. Addig az F2h-2-n (DSD) dolgozom, amely nyilvános specifikációkra épül (Sony DSF 1.01, Philips DSDIFF 1.5).

## Módosítás: a DVD-Audio LPCM forrása (G) – JÓVÁHAGYVA: G1 (István, 2026-11-29 06:33 UTC, döntési kártya)
- **G1 (javaslat):** a csatorna-hozzárendelési táblát és a két csoport kicsomagolását a VLC `modules/codec/lpcm.c`-ből portoljuk Rustra. Licence LGPL-2.1-or-later, ami a `docs/licensing.md` §3 szerint engedett. A portot bejegyezzük az átvett kód nyilvántartásába, a VLC-szerzők copyright-sorával együtt. Ez ugyanaz az út, mint az F2g E3-as döntése. Az FFmpeg marad az orákulum.
- **G2:** fekete dobozos visszafejtés az FFmpeg `pcm_dvda` dekóderével. Saját `.aob` mintákat adunk neki, és a kimenetéből (csatornaszám, csatornaelrendezés, mintaértékek) következtetünk a táblára és a csomagolásra. Forrást nem olvasunk. Lassabb (+4–6 óra), és a ritka csatorna-hozzárendeléseknél bizonytalan.
- **G3:** a DVD-Audio LPCM kimarad az F2h-ból, és a kodek-hátralékba kerül. Az F2h csak a DSD-ből áll.
- 2026-11-29: G1 jóváhagyva, a DVD-Audio táblát és kicsomagolást a VLC `lpcm.c`-ből (LGPL-2.1-or-later) portolom, nyilvántartásba véve. Sorrend: mivel a DSD (F2h-2) már folyamatban van, előbb azt fejezem be, utána az F2h-1 jön.

## Módosítás: 20 bites és eltérő mintavételű csoportok (H) – JÓVÁHAGYÁSRA VÁR (2026-11-29)
Az F2h-1 orákulumméréseinél (saját `.aob`-író, FFmpeg 9.1 `pcm_dvda`) kiderült:
- **16 és 24 bit, azonos mintavételű csoportok:** az FFmpeg mintára pontosan visszafejti a saját fájljainkat, mind a 21 csatorna-hozzárendelésnél, vegyes bitmélységnél (1. csoport 24, 2. csoport 16 bit) is. A csomagolás és a csoportsorrend (a 2. csoport adatai jönnek előbb) egyezik a VLC `lpcm.c`-vel. Ez a rész a terv szerint megy.
- **20 bit:** az FFmpeg 9.1 nem dekódolja („Not yet implemented in FFmpeg”). A VLC kódja a 20 bites mintáknál a csoporton kívülre olvas, vagyis hibás. Nyilvános leírás nincs (a dvd-audio.sourceforge oldal 403-at ad), ezért a helyes csomagolást semmivel nem tudom ellenőrizni.
- **Eltérő mintavételű csoportok** (pl. 1. csoport 96 kHz, 2. csoport 48 kHz): sem az FFmpeg, sem a VLC nem dekódolja, és a két csoport mintáinak váltakozási rendje sehol nincs leírva. A terv 2. lépésében szereplő „a 2. csoportot újramintavételezzük” ezért nem valósítható meg ellenőrizhetően.

Javaslatok:
- **H1 (javasolt):** a 16 és 24 bites, azonos mintavételű fájlokat dekódoljuk (orákulummal ellenőrizve). A 20 bites és az eltérő mintavételű fájlokat világos hibaüzenettel elutasítjuk, és a kodek-hátralékba írjuk. Ha később lesz hiteles leírás vagy minta, ott folytatjuk.
- **H2:** mint H1, de a 20 bitet a valószínű csomagolással (a 24 bites mintájára, mintánként egy fél bájttal) be is kötjük, „orákulum nélkül, nem ellenőrzött” jelöléssel. Az eltérő mintavételt elutasítjuk.
- **H3:** az F2h-1 megvárja, amíg a tulajdonos hiteles DVD-Audio leírást vagy mintafájlt ad, és akkor mindent egyszerre csinálunk.

Amíg nincs döntés, a terv változatlan részén dolgozom: 16 és 24 bit, azonos mintavétel, `.aob` megnyitása, tesztek.

**Döntés (2026-11-29 11:17):** István a H1-et választotta. A 20 bites és az eltérő mintavételű DVD-Audio LPCM világos üzenettel elutasítva; a kodek-hátralék K3 táblájába került (#2086).
