# CFA4-FF-CLI-001 – 1.0 (újraírás, jóváhagyva)

| Adat | Érték |
|---|---|
| Dátum | 2026-12-11 |
| Állapot | **JÓVÁHAGYVA** (István, 2026-12-12, „jóváhagyom és véglegesítsd, mehet”). A tartalom a 0.1 vázlat változatlanul; bevitel dokumentum-PR-ban (R1.14a). Fejlesztés a §6 kérdéseinek (K-2, K-3) tulajdonosi eldöntéséig nem indul. |
| Miért újraírás | A `CFA4-FF-CLI-001` azonosítóra az `OXIMEDIA-FOLLOWUP-2026-11-15.md` (§1, §4) és az `ÁLLAPOT-ÉS-TERVPÓTLÁS-2026-12-06` hivatkozik; önálló terv-fájlja nincs. A régi tároló megszűnt. Az alap a `main`-ben lévő §4 (FF-0…FF-3, jóváhagyva 2026-11-15), amit ez a fájl részletez; új funkciót nem vesz fel. |
| Alap | `ubuntuokos/CFA4-editor` `main`; `apps/cfa4-cli/src/args.rs`, `main.rs` (`export` ág), `crates/engine/src/commands.rs` (`file.exportMedia`) |
| Szabályok | R1.1, R1.2a, R2.x (never crash), R5.2, R5.10 (`Tick`), R6.1 |

## 1. Cél

`cfa4-cli ff -i be.mov [kapcsolók] ki.mp4`: az ffmpeg-hez szokott felhasználó és szkript a CFA4 motorját a megszokott
parancssorral érje el. **Nem az ffmpeg újraírása**: fordítóréteg a kapcsolók és az engine `file.import` /
`file.exportMedia` paraméterei között, ugyanazon az úton, amelyet a `cfa4-cli export` is hív. Az FFmpeg háttérhívás
továbbra is csak a `cfa4-route` routeren át történhet (R5.2); a CLI maga nem hív hátteret.

## 2. Alapelvek

1. **Nincs csendes figyelmen kívül hagyás.** Nem támogatott kapcsoló: hiba, kilépési kód 2, a kapcsoló nevével és a javasolt CFA4-megfelelővel.
2. **Idő `Tick`-ben.** `-ss`, `-to`, `-t` szövegből (`90`, `1:30.5`, `00:01:30.500`) egész-aritmetikával `cfa4_time::Tick`; f64 másodperc nem szerepel a számításban (R5.10).
3. **Ellenséges bemenet.** Minden kapcsolóérték korlátos és ellenőrzött (`checked_*`, hosszkorlát, nincs `unwrap`/`panic`); hibás érték `Result::Err`, nem összeomlás (R2.1–R2.4).
4. **Meglévő minta.** A feldolgozó az `args.rs` `--kulcs érték` / `--kulcs=érték` mintáját bővíti egy külön `ff_args.rs`-sel, mert az ffmpeg kapcsolói egykötőjelesek és sorrendfüggők (`-i` előtt/után, kapcsolónként kimeneti fájlhoz kötve). Az `args.rs` viselkedése nem változik.
5. **`--dry-run`:** kiírja az előállított engine-hívásokat JSON-ban (`file.import`, `file.exportMedia` paraméterekkel), és nem hajt végre semmit. Ez a tesztek és a felhasználó ellenőrzési pontja.

## 3. Fázisok

### FF-0 · Leképezési táblázat (`docs/cli-ff.md`), 3–5 ó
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

### FF-1 · `cfa4-cli ff` és `--dry-run`, 5–8 ó
`ff_args.rs` (kapcsolók feldolgozása, kimenet-központú csoportosítás), `ff_cmd.rs` (engine-hívások összeállítása), `main.rs`-ben az `ff` ág. Egységtesztek: minden kapcsoló jó és rossz értékkel, ismeretlen kapcsoló, hiányzó érték, túl hosszú érték, `-ss` pontosság `Tick`-ben. `--dry-run` golden JSON.
**Regressziós/never-crash:** fuzz jellegű teszt tetszőleges `argv`-re: soha nem pánikol.

### FF-2 · Végrehajtás és kilépési kódok, 4–7 ó
Az előállított hívások futtatása az engine-en; folyamatjelzés stderr-re; kilépési kód: 0 siker, 1 futási hiba, 2 használati hiba (ffmpeg-konvenció). `-c copy` csak a smart-render/átcsomagolás képességén belül; egyébként érthető hiba, javaslattal. A C2PA-kapcsoló (`--c2pa`) akkor kerül ide, ha a C2PA-munka (ADR 0015) időközben elkészül; most nincs.

### FF-3 · Orákulum-teszt, 3–5 ó
Ugyanaz a parancssor ffmpeg 9.1-gyel (a `packaging/ffmpeg-version.env` szerinti rögzített kiadás; az FFmpeg-orákulum szövegek 9.0.2→9.1 frissítése külön nyitott feladat, #85) és `cfa4-cli ff`-fel: az `ffprobe` adatai (kodek, méret, képkocka-szám, időtartam) egyezzenek; a képminőséget a `cfa4-metrics` SSIM/ΔE méri, a küszöb kodekenként a tesztben rögzítve. ffmpeg hiányában a teszt kihagyja magát; a kihagyásról sor a `docs/development/deferred-physical-tests.md`-be (R1.15), ha fizikai környezetet igényel.

**Összes becslés:** 15–25 ó (az OXIMEDIA-FOLLOWUP §2-vel egyezően).

## 4. Nem cél
- Teljes ffmpeg-szűrőgráf (`-filter_complex`), több bemenetes összefűzés, élő streamelés, `-f lavfi`.
- Az ffmpeg bináris szállítása vagy közvetlen hívása a routeren kívül.
- Qt6-felület: a CLI nem GUI-funkció; a parancsok az engine-ben már parancsok (minden parancs-elv).

## 5. Rend és kapuk
- Minden fázis külön PR, friss `main`-ről, commitonként egy azonosító (`FF-1: …`) és `Claude-Session:` sor (R1.5, R1.6, R1.9).
- Commit előtt: `cargo xtask ci` és `cargo test --workspace --exclude cfa4-ui --release` (R6.1); a kapuk szűretlen naplója a PR-ban (R6.3).
- CodeRabbit nem kell (a CLI nem kockázatos PR a §2.9 szerint, kivéve ha az `-map`/konténer-kezelés új bontót kap).
- Az OXIMEDIA-FOLLOWUP szerint a CLI a C2PA után jön; a C2PA-crate halasztva (2026-11-29, István), ezért az **FF-0 azonnal indulhat**, ha jóváhagyod; a sorrendet te döntöd el.

## 6. Kérdések Istvánnak
1. **K-1:** Jóváhagyod ezt a tervet (FF-0…FF-3), vagy a támogatott kapcsolók körét szűkíted/bővíted?
2. **K-2:** Indulhat az FF-0 (csak a `docs/cli-ff.md`) a C2PA előtt, mivel a C2PA halasztva van?
3. **K-3:** A nyitott PR-ok száma (>30) miatt az új téma csak kifejezett kérésedre indulhat (R1.11): kéred?
