# OXIMEDIA-FOLLOWUP – az OxiMedia-értékelés utáni feladatok (C2PA, FFmpeg-stílusú CLI)

**Dátum:** 2026-11-15 · **Állapot:** a tulajdonos (`ubuntuokos`) jóváhagyta 2026-11-15-én („Jóváhagyom, QC
nélkül”). Döntés: [ADR 0015](../adr/ADR-0015-c2pa.md) (C2PA). ·
**Előzmény:** az OxiMedia 0.2.1 értékelése (2026-10-30; átvétel: `cfa4-metrics`, #905/#908) és a 2026-11-08-i
terv („CFA4 – OxiMedia-ötletek terve”, Claude Doc), amelyet a tulajdonos 2026-11-15-én módosítva hagyott jóvá

## 1. Cél és hatókör

Az OxiMedia (Apache-2.0, „tiszta Rust FFmpeg + OpenCV”) maga nem használható, de két ötlete olyan hiányt fed
le, amelyre a CFA4-ben nincs megoldás és más projekt sem dolgozik rajta:

1. **C2PA tartalomhitelesítés exportkor** (CFA4-C2PA-001): aláírt jegyzék a kész JPEG, PNG és MP4 fájlban.
2. **FFmpeg-stílusú parancssor** (CFA4-FF-CLI-001): `cfa4-cli ff -i be.mov … ki.mp4`, hogy az ffmpeg-hez szokott
   felhasználók és szkriptek a CFA4 saját kodekjeit és exportját ismerős kapcsolókkal érjék el.

**Nem része** (a 2026-11-08-i tervből kikerült, átfedés miatt, `docs/coordination.md` §2.8):

| Eredeti pont | Miért nem | Hol van |
|---|---|---|
| Renderelt kimenet QC-je (BT.1702 villogás, fagyás, R103 gamut, EBU/ATSC profilok) | A MEDIA-QC projekt területe; a tulajdonos „QC nélkül” hagyta jóvá | `crates/qc`, [`MEDIA-QC-2026-10-27.md`](MEDIA-QC-2026-10-27.md) |
| IMF App 2E export | Már elkészült | `crates/export/src/imf_out.rs` (#1011) |

## 2. Sorrend és becslés

| # | Feladat | Becslés | Előfeltétel |
|---|---|---|---|
| 1 | C2PA ([ADR 0015](../adr/ADR-0015-c2pa.md), C2-0 … C2-5) | 42–71 ó | ez a terv és az ADR a `main`-ben |
| 2 | FFmpeg-stílusú CLI (FF-0 … FF-3) | 15–25 ó | nincs (a C2PA után, mert a C2PA kapcsolót is kiteszi) |

Minden fázis külön PR, friss `main`-ről, egy feladatazonosítóval commitonként (`C2-1: …`, `FF-1: …`). A
beolvasztás a gazda dolga ([`docs/coordination.md`](../coordination.md)).

## 3. C2PA

A részletek és az indoklás az [ADR 0015](../adr/ADR-0015-c2pa.md)-ben. Röviden:

- **C2-1** `cfa4-c2pa` (L1): saját determinisztikus CBOR-kódoló, JUMBF-dobozok, claim v2,
  `c2pa.actions.v2`, COSE_Sign1 ES256 `x5chain`-nel; helyben létrehozott saját gyökér-CA és általa kiadott,
  nem önaláírt aláíró tanúsítvány (a C2PA tanúsítványprofilja az önaláírt aláírót tiltja);
  kulcstárolás `$XDG_DATA_HOME/cfa4/c2pa/`, `0600`. Tesztek: CBOR-ismert vektorok (RFC 8949 A. függelék),
  ECDSA-ellenőrzés a saját láncon, fuzz a CBOR/JUMBF/COSE-olvasóra, sérült és csonka bemenetek.
- **C2-2** JPEG (APP11) és PNG (`caBX`) beágyazás `c2pa.hash.data`-val, utófeldolgozásként.
- **C2-3** MP4 felső szintű `uuid` doboz `c2pa.hash.bmff`-fel, a `cfa4-isobmff` íróban lefoglalt hellyel.
- **C2-4** Export paraméter `c2pa` (alapból ki): engine parancs, `cfa4-cli export --c2pa`, MCP, Qt6
  jelölőnégyzet automation id-vel; a gyökértanúsítvány exportja (`c2pa.root.export`).
- **C2-5** Importkor a médiainformációban a jegyzék összefoglalója és az ellenőrzési állapot.

**Elfogadási feltétel (C2-2, C2-3):** a `c2patool` beolvassa a kimenetet, a kötés és az aláírás érvényes, az
egyetlen várt állapot `signingCredential.untrusted`; egy bájt módosítása a médiában kötési hibát ad.
A `c2patool` hiányában a teszt kihagyja magát. Teljesítmény: a jegyzék írása a hash-számításon felül egy 1 GB-os
MP4-nél legfeljebb 1 s legyen a referenciagépen ([`docs/development/reference-machine.md`](../development/reference-machine.md)).

## 4. FFmpeg-stílusú CLI

Nem az ffmpeg újraírása, hanem egy fordítóréteg a meglévő `cfa4-cli` parancsokhoz: a kapcsolókból
`file.import` + `file.exportMedia` paraméterek lesznek, ugyanazon az engine-en, amit a `cfa4-cli export` hív.

- **FF-0** Leképezési táblázat (`docs/cli-ff.md`): mely ffmpeg-kapcsolók támogatottak (`-i`, `-c:v`/`-c:a`,
  `-b:v`/`-b:a`, `-crf`, `-preset`, `-s`/`-vf scale`, `-r`, `-ss`/`-to`/`-t`, `-an`/`-vn`, `-f`, `-y`/`-n`,
  `-map` szűk része, `-metadata`), melyik CFA4-paraméterre képződnek, és mi a viselkedés eltérése. A nem
  támogatott kapcsoló hibát ad (nem csendes figyelmen kívül hagyás).
- **FF-1** `cfa4-cli ff`: a kapcsolók feldolgozása a meglévő `args.rs` mintájára, `--dry-run` kiírja az
  előállított engine-hívást JSON-ban; idő `Tick`-ben (`-ss 1.5` → pontos tick, f64 nélkül).
- **FF-2** Végrehajtás és kilépési kódok; `-c:v copy` csak ahol a CFA4 smart-render/átcsomagolás tudja,
  különben érthető hiba.
- **FF-3** Orákulum: ugyanaz a parancssor ffmpeg 9.0.2-vel és `cfa4-cli ff`-fel; az `ffprobe` adatai
  (kodek, méret, képkocka-szám, időtartam) egyezzenek, a képminőséget a `cfa4-metrics` SSIM/ΔE méri
  (küszöb a kodektől függően, a tesztben rögzítve). ffmpeg hiányában a teszt kihagyja magát.

A részletes CLI-tervet az FF-0 PR hozza; a tervbe nem kerülhet új funkció tulajdonosi jóváhagyás nélkül
(§2.10).

## 5. Never crash és biztonság

- Minden új olvasó (CBOR, JUMBF, COSE, X.509, ffmpeg-kapcsolók) hibát ad rossz bemenetre, nem pánikol;
  méretkorlátok a foglalás előtt.
- Kulcsanyag sosem kerül naplóba, projektfájlba, repóba vagy hibaüzenetbe.
- CodeRabbit-review: a C2-1 és C2-3 kell (biztonság, konténer), a többi nem (§2.9).

## 6. Döntések

| Dátum | Döntés |
|---|---|
| 2026-11-15 | Sorrend: C2PA, majd CLI; a QC-kiegészítés és az IMF kimarad (a tulajdonos: „Jóváhagyom, QC nélkül”) |
| 2026-11-15 | C2PA: saját szűk író, nem a `c2pa` crate |
| 2026-11-15 | C2PA: saját tanúsítvány kezdetben; az ADR 0015 ezt saját gyökér-CA + aláíró láncként valósítja meg |
| 2027 eleje | Az OxiMedia újabb kiadásainak újraértékelése a [`docs/gaps.md`](../gaps.md) szerint |

## 7. CFA4-FF-CLI-001: a `cfa4-cli ff` részletes terve (1.0)

**Állapot: JÓVÁHAGYVA** (István, 2026-12-12, „jóváhagyom és véglegesítsd, mehet”). Ez a fejezet a §4 részletezése (FF-0…FF-3); új funkciót nem vesz fel. A `CFA4-FF-CLI-001` azonosítóra az `ÁLLAPOT-ÉS-TERVPÓTLÁS-2026-12-06` is hivatkozik; önálló tervfájlja a R1.14b szerint nincs, ez a projekt tervfájljának fejezete. Szabályok: R1.1, R1.2a, R2.x, R5.2, R5.10, R6.1. Fejlesztés a 7.6 kérdéseinek (K-2, K-3) tulajdonosi eldöntéséig nem indul.

### 7.1 Cél

`cfa4-cli ff -i be.mov [kapcsolók] ki.mp4`: az ffmpeg-hez szokott felhasználó és szkript a CFA4 motorját a megszokott
parancssorral érje el. **Nem az ffmpeg újraírása**: fordítóréteg a kapcsolók és az engine `file.import` /
`file.exportMedia` paraméterei között, ugyanazon az úton, amelyet a `cfa4-cli export` is hív. Az FFmpeg háttérhívás
továbbra is csak a `cfa4-route` routeren át történhet (R5.2); a CLI maga nem hív hátteret.

### 7.2 Alapelvek

1. **Nincs csendes figyelmen kívül hagyás.** Nem támogatott kapcsoló: hiba, kilépési kód 2, a kapcsoló nevével és a javasolt CFA4-megfelelővel.
2. **Idő `Tick`-ben.** `-ss`, `-to`, `-t` szövegből (`90`, `1:30.5`, `00:01:30.500`) egész-aritmetikával `cfa4_time::Tick`; f64 másodperc nem szerepel a számításban (R5.10).
3. **Ellenséges bemenet.** Minden kapcsolóérték korlátos és ellenőrzött (`checked_*`, hosszkorlát, nincs `unwrap`/`panic`); hibás érték `Result::Err`, nem összeomlás (R2.1–R2.4).
4. **Meglévő minta.** A feldolgozó az `args.rs` `--kulcs érték` / `--kulcs=érték` mintáját bővíti egy külön `ff_args.rs`-sel, mert az ffmpeg kapcsolói egykötőjelesek és sorrendfüggők (`-i` előtt/után, kapcsolónként kimeneti fájlhoz kötve). Az `args.rs` viselkedése nem változik.
5. **`--dry-run`:** kiírja az előállított engine-hívásokat JSON-ban (`file.import`, `file.exportMedia` paraméterekkel), és nem hajt végre semmit. Ez a tesztek és a felhasználó ellenőrzési pontja.

### 7.3 Fázisok

#### FF-0 · Leképezési táblázat (`docs/cli-ff.md`), 3–5 ó
Dokumentum, kód nélkül. Soronként: ffmpeg-kapcsoló → CFA4-paraméter → eltérés → állapot (támogatott / szűken támogatott / nem támogatott, hibaüzenettel).

| ffmpeg | CFA4 | Megjegyzés |
|---|---|---|
| `-i fájl` | `file.import` `path` | több `-i` csak az első kiadásban elutasítva, ha nincs `-map` |
| `-c:v`, `-c:a` | `file.exportMedia` `format`/`settings` kodek | csak a `cfa4-cli codecs` listában szereplő kodek; más: hiba |
| `-c copy`, `-c:v copy` | smart-render / átcsomagolás | csak ahol a CFA4 tudja (FF-2), különben hiba |
| `-b:v`, `-b:a` | `settings` bitráta | `k`/`M` utótag ellenőrzötten |
| `-crf`, `-preset` | `settings` minőség / preset | a kodek saját skálája; eltérés a táblázatban |
| `-s`, `-vf scale=` | `settings` méret | az `-vf` szűk része: csak `scale`; más szűrő hiba |
| `-r` | `settings` képkockasebesség | racionális érték (`30000/1001`), nem f64 |
| `-ss`, `-to`, `-t` | tartomány (`Tick`) | pontos, képkocka-határra igazítás a táblázatban |
| `-an`, `-vn` | sáv kihagyása | |
| `-f` | `format` | konténer |
| `-y`, `-n` | felülírás / tiltás | alapérték az ffmpeg-hez hasonlóan: rákérdezés helyett hiba, ha létezik és nincs `-y` (nem interaktív) |
| `-map` (szűk) | sávválasztás | csak `0:v:N`, `0:a:N` |
| `-metadata` | `settings` metaadat | kulcs/érték, hosszkorlát |

**Átvételi feltétel:** a táblázatot István jóváhagyja; a támogatott kör tulajdonosi döntés.

#### FF-1 · `cfa4-cli ff` és `--dry-run`, 5–8 ó
`ff_args.rs` (kapcsolók feldolgozása, kimenet-központú csoportosítás), `ff_cmd.rs` (engine-hívások összeállítása), `main.rs`-ben az `ff` ág. Egységtesztek: minden kapcsoló jó és rossz értékkel, ismeretlen kapcsoló, hiányzó érték, túl hosszú érték, `-ss` pontosság `Tick`-ben. `--dry-run` golden JSON.
**Regressziós/never-crash:** fuzz jellegű teszt tetszőleges `argv`-re: soha nem pánikol.

#### FF-2 · Végrehajtás és kilépési kódok, 4–7 ó
Az előállított hívások futtatása az engine-en; folyamatjelzés stderr-re; kilépési kód: 0 siker, 1 futási hiba, 2 használati hiba (ffmpeg-konvenció). `-c copy` csak a smart-render/átcsomagolás képességén belül; egyébként érthető hiba, javaslattal. A C2PA-kapcsoló (`--c2pa`) akkor kerül ide, ha a C2PA-munka (ADR 0015) időközben elkészül; most nincs.

#### FF-3 · Orákulum-teszt, 3–5 ó
Ugyanaz a parancssor ffmpeg 9.1-gyel (a `packaging/ffmpeg-version.env` szerinti rögzített kiadás; az FFmpeg-orákulum szövegek 9.0.2→9.1 frissítése külön nyitott feladat, #85) és `cfa4-cli ff`-fel: az `ffprobe` adatai (kodek, méret, képkocka-szám, időtartam) egyezzenek; a képminőséget a `cfa4-metrics` SSIM/ΔE méri, a küszöb kodekenként a tesztben rögzítve. ffmpeg hiányában a teszt kihagyja magát; a kihagyásról sor a `docs/development/deferred-physical-tests.md`-be (R1.15), ha fizikai környezetet igényel.

**Összes becslés:** 15–25 ó (az OXIMEDIA-FOLLOWUP §2-vel egyezően).

### 7.4 Nem cél
- Teljes ffmpeg-szűrőgráf (`-filter_complex`), több bemenetes összefűzés, élő streamelés, `-f lavfi`.
- Az ffmpeg bináris szállítása vagy közvetlen hívása a routeren kívül.
- Qt6-felület: a CLI nem GUI-funkció; a parancsok az engine-ben már parancsok (minden parancs-elv).

### 7.5 Rend és kapuk
- Minden fázis külön PR, friss `main`-ről, commitonként egy azonosító (`FF-1: …`) és `Claude-Session:` sor (R1.5, R1.6, R1.9).
- Commit előtt: `cargo xtask ci` és `cargo test --workspace --exclude cfa4-ui --release` (R6.1); a kapuk szűretlen naplója a PR-ban (R6.3).
- CodeRabbit nem kell (a CLI nem kockázatos PR a §2.9 szerint, kivéve ha az `-map`/konténer-kezelés új bontót kap).
- Az OXIMEDIA-FOLLOWUP szerint a CLI a C2PA után jön; a C2PA-crate halasztva (2026-11-29, István), ezért az **FF-0 azonnal indulhat**, ha jóváhagyod; a sorrendet te döntöd el.

### 7.6 Kérdések Istvánnak
1. **K-1:** Jóváhagyod ezt a tervet (FF-0…FF-3), vagy a támogatott kapcsolók körét szűkíted/bővíted?
2. **K-2:** Indulhat az FF-0 (csak a `docs/cli-ff.md`) a C2PA előtt, mivel a C2PA halasztva van?
3. **K-3:** A nyitott PR-ok száma (>30) miatt az új téma csak kifejezett kérésedre indulhat (R1.11): kéred?

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-12-12 | §7 új fejezet: a CFA4-FF-CLI-001 részletes terve (FF-0…FF-3), jóváhagyva (István) |
