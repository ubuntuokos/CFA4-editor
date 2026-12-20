# CFA4-RUST-MIGRATION-VALIDATION-001 – Rust-migráció és teljesítményvalidáció (CFA4-kompatibilis átdolgozás)

**Állapot:** FINAL 1.3 – a tulajdonos jóváhagyta (István, 2026-12-15: „jóváhagyom véglegesítsd mehet”; 2026-12-18: „a javaslataid elfogadom rögzítsd a tervben”). A jóváhagyás **nem indít fejlesztést**: F1 és a további fázisok külön jóváhagyást igényelnek (R1.1, R1.2); az első engedélyezett lépés az F0 lezárása (lásd 9. fejezet: a még nyitott kérdések).
**Verzió:** 1.3 (1.2 + a nyitott kérdések lezárása) · **Dátum:** 2026-12-19 · **Tulajdonos:** ubuntuokos
**Alap:** CFA4-editor `main` @ `5d1e9936`, CFA4-AI_modules `main` @ `fbd336c`, CFA4-sdk `main` @ `4bbee8b` (mind 2026-12-13, csak olvasás)
**Elolvasva:** `VISION.md`, `docs/coordination.md`, `AGENTS.md` (mind a három tárolóban), `docs/rules/platform.md`, `docs/rules/never-crash.md`, `docs/testing.md`, `docs/performance.md`, `CFA4-RULE-PERF-GATE-001`, `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES`, ADR 0004, `docs/plans/README.md`, `docs/development/reference-machine.md`, `docs/excluded-technologies.md`, CI-workflow-k, `xtask`, `fuzz/`.
**Nyelv:** magyar. Ami a tárolókból nem derül ki, azt **nyitott kérdésként** jelölöm (9. fejezet), nem találom ki.

---

## 0. Röviden

Az eredeti terv (1.0) jó váza (baseline → differenciális validáció → benchmark → fuzz → kapuk → fokozatos bevezetés → visszaállítás) megmarad. Az F0-ellenőrzés három dolgot talált, amelyek miatt át kellett dolgozni:

1. **A CFA4 már ma is túlnyomórészt Rust.** A motor, a kodekek, a render, a `cfa4-mi`, a feladatkezelő mind Rust (több mint 190 crate az `crates/` alatt). Nem-Rust rész: a Qt6-felület és az eszközök (Python), az AI- és USD/VDB-workerek (`workers/`), a külső FFmpeg/GStreamer/libobs, valamint az MLT és az SPDK tároló. A „migrációs célterületek” (6. fejezet) nagy része tehát **nem migrációs jelölt**, hanem már kész. A valódi jelölthalmaz szűk, és csak mérésből derül ki.
2. **A toolchain-ütközés nem áll fenn a leírt formában.** A CFA4 rögzített toolchainje **Rust 1.97.1** (`rust-toolchain.toml`, `rust-version = "1.97"`), nem 1.95. A rust-anything-et viszont egyik tárolóban sem találom, és a nyílt webes keresés sem találta meg, így a követelményét **nem tudom ellenőrizni** (9. fejezet, 1. kérdés). A terv ezért eszközfüggetlen: rust-anything nélkül is végrehajtható.
3. **Az eredeti tervben a 10 logikai komponens párhuzamos rendszert hozott volna létre**, a CFA4 szabályai (R1.3, R1.14b, F0 „ne hozz létre redundáns rendszert”) ellenére. A 2. fejezet minden komponenst egy **már létező** CFA4-eszközre képez le.

Az eredeti terv 8 ismert gyengeségét a 4. fejezet javítja (táblázat a végén: 4.9).

**Mit nem csinál ez a terv:** nem jelöl ki migrálandó komponenst, nem hoz létre új crate-et, könyvtárat vagy workflow-t, nem nyúl a toolchainhez, és nem indít F1-et. Az egyetlen engedélyezhető első lépés az F0 lezárása (7. fejezet).

---

## 1. F0-leletek: a CFA4 tényleges állapota

Minden sor ellenőrzött fájlra hivatkozik.

| Terület | Lelet | Forrás |
|---|---|---|
| Toolchain | Rust **1.97.1** rögzítve (`profile = minimal`, `rustfmt`, `clippy`); workspace `rust-version = "1.97"` | `CFA4-editor/rust-toolchain.toml`, `Cargo.toml:21` |
| Második toolchain már van | A fuzz-workflow **nightly**-t telepít (`rustup toolchain install nightly`, `cargo +nightly fuzz`), a rögzített toolchain módosítása nélkül | `.github/workflows/cfa4-fuzz.yml` (60., 99–101. sor) |
| Platform | Egyetlen cél: Ubuntu 26.04, Linux x86_64. Más platformra kód, `cfg(target_os)`, csomagolás tilos | R5.1, `docs/rules/platform.md` |
| Rust-arány | Motor, kodekek, render, `cfa4-mi`, `cfa4-tasks`, `cfa4-route`, `cfa4-platform` stb. mind Rust; `unsafe` csak a `crates/platform`-ban | `crates/`, R2.3 |
| Nem-Rust | Python: `python/cfa4_qt` (Qt6 GUI), `cfa4_audit`, `cfa4_backlothub`, `cfa4_devtools`. Workerek: `workers/usd-import`, `usd-probe`, `vdb`. Külső: FFmpeg, GStreamer, libobs (külön folyamatban). Külön tárolók: `mlt` (C, LGPL), `spdk` | `python/`, `workers/`, `docs/rules/platform.md` |
| Python szándékosan Python | A BacklotHub és a közös könyvtárai (`cfa4_audit`, `cfa4_files`) Pythonban készülnek, szerkesztőfolyamaton kívül, soha a médiaútban | R5.4a, `platform.md` (2026-11-02) |
| Port vagy marad | Az átvett kód alapból Rustra portolandó; eredeti nyelven csak akkor marad, ha a portolás aránytalanul hosszú, **és** szerkesztőfolyamaton kívül, Rust-interfész mögött fut. Az okot tervben/ADR-ben rögzíteni kell | R5.4, `platform.md` (2026-11-03, 2026-11-07) |
| Teljesítménykapu | „Nem lassíthatja a CFA4-et”, mérés a referenciagépen, mérés nélkül csak „előzetes javaslat”, a kapu nem old fel licenc-, biztonsági, gyártófüggetlenségi tilalmat | R5.5, `CFA4-RULE-PERF-GATE-001` |
| Referenciagép | 2 × Xeon E5-2696 v4 (Broadwell-EP, 88 szál, 2 NUMA), 512 GiB RAM, RTX A1000 (kijelző) + RTX A4000 (számítás), Ubuntu Studio 26.04, Wayland. Minimumgép-mérés csak cgroup-korláttal (`run-minspec.sh`: 32 GB / 8 CPU / egy GPU, és 16 GB-os profil) | `docs/development/reference-machine.md`, `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES` |
| Meglévő mérés | `cargo xtask bench` (decode, scrub, export, projekt mentés/nyitás, csúcsmemória → `target/bench/bench-<label>.{json,md}`), `cargo xtask bench-playback`, `perf.stats` számlálók, `#[ignore]`-os `*/tests/perf.rs`; a mérési szabály: a terhelés (load average) rögzítése, váltakozó base/after futás | `xtask/src/main.rs`, `docs/performance.md`, `docs/testing.md` §5 |
| Meglévő differenciális/oracle teszt | `cfa4-testkit` (`require_ffmpeg!`, `CFA4_REQUIRE_ORACLES=1`), `crates/golden` (CPU vs GPU, committed PNG), proptest, szintetikus folyamok | `docs/testing.md` §1–2 |
| Meglévő fuzz | `fuzz/` (libFuzzer, minden L0 parser + projekt/interchange/caption/credits olvasó), `cargo xtask fuzz-targets`, éjszakai futás (minden 4. éjjel, 6 shard); a találat regressziós teszt lesz | `fuzz/README.md`, CFA4-SECURITY-001 B2 |
| Meglévő útválasztás/tartalék | `cfa4-route` (ADR 0004): minden családnak van CPU-tartaléka, a kihagyott út oka rögzül (`Declined`), `perf.stats route.<feladat>`; sorrendváltozáshoz teszt és mérés kell | ADR 0004, `crates/route/routing.toml` |
| Meglévő adaptív rendszer | CFA4-ADAPTIVE-CAPABILITY-001 (ACS): erőforrás-figyelés, szakaszolás, nincs néma minőségcsökkentés, **eltérő eredményhez jóváhagyás**, `Tolerance::admits` (`cfa4-tasks`), SDK-manifest `validated.golden` | `CFA4-AI_modules/crates/tasks/src/plan.rs`, ADR 0008 |
| CI | Automatikusan csak a `cargo-check` kapu fordít; a teljes validáció `cfa4-full-validation` címkére vagy kézi indításra fut; `strict` main-szabály, egyszerre egy PR validálódik | R6.2, `docs/coordination.md` §3b, `ci-linux.yml` |
| PR-folyamat | Egy PR = egy téma; 30 nyitott PR fölött új téma csak kérésre; PR csak jóváhagyott terv alapján; a main-be csak a gazda olvaszt | R1.1, R1.6, R1.7, R1.11 |
| Terv bevitele | A terv jóváhagyásig csak Markdown-fájl; jóváhagyás után változatlanul a `docs/plans/` alá; **egy projekt = egy tervfájl**; gépi adat a `docs/plans/<PROJEKT-ID>/` mappába; új projektsor tulajdonosi jóváhagyással | R1.14a, R1.14b, `docs/plans/README.md` |
| rust-anything | **Nincs** a három tárolóban (szövegkeresés: 0 találat), és a nyílt web sem azonosít ilyen eszközt | lásd 9/1 |

**Szerepek a tárolók között.** A terv keretrendszere az **editor** tárolóban él (itt van az `xtask`, a `golden`, a `testkit`, a `fuzz/`). Az AI-workerek az **AI_modules** tárolóhoz tartoznak (saját gazda), az SDK-hoz (MIT OR Apache-2.0, külön gazda) ebből a projektből **nem nyúlunk** (R1.7, `coordination.md` §3c). Az SDK-protokoll csak **szerződés**, amelyhez a rögzítés igazodik.

---

## 2. Illesztés: a 10 logikai komponens → meglévő CFA4-eszköz

Elv (R1.3, F0): **először a meglévő eszközt bővítjük, új párhuzamos rendszer nem készül.** A nevek logikai szerepek, nem új crate-ek.

| Eredeti logikai komponens | Meglévő CFA4-megfelelő | Mi kell hozzá (csak jóváhagyott komponensterv után) |
|---|---|---|
| Migration Registry | `docs/plans/<PROJEKT-ID>/` géppel olvasható nyilvántartás (JSON/TOML, **szöveges terv nélkül**, R1.14b) + a tervfájl egy fejezete | A nyilvántartás sémája; semmi új tároló |
| Component Profiler | `cargo xtask bench`, `perf.stats`, `perf.rs` tesztek, `perf`/flamegraph kézi használat | Új `--sections` a jelölt komponensre; szükség esetén `xtask`-alparancs |
| Baseline Recorder | `crates/testkit` + `crates/golden` mintája; oracle-szkriptek (`scripts/dev/*oracle*`, `gen-audit-vectors.py`) | Rögzítési formátum (5. fejezet), fixture-ök a `target/fixtures/`-be, **nagy fájl nem a repóba** (R6.4: rögzített commit + sha256) |
| Rust Candidate Registry | A Cargo workspace maga + a `cfa4-route` tábla (aktív/tartalék út) | Komponensenként egy sor a nyilvántartásban; nincs külön registry-crate |
| Behavioral Comparator | `testkit` + proptest + `golden`; AI-workernél a SDK `validated.golden` és `Tolerance::admits` | Összehasonlító segédfüggvények a komponens tesztjeiben |
| Benchmark Engine | `cargo xtask bench` | Új szekció; a referenciagépes futás **kézi** (4.3, 4.6) |
| Fuzzing Integration | `fuzz/` + `cargo xtask fuzz-targets` + `cfa4-fuzz.yml` | Új target a `fuzz/src/lib.rs` `TARGETS` tábláján át |
| Validation Gate | `cargo xtask ci` + `full-validation-gate` + a komponensjelentés „kapuérték” fejezete | Új kapu csak xtask-ellenőrzésként, ha a tulajdonos kéri (9/8) |
| Rollback Controller | `cfa4-route` (aktív út + CPU/eredeti tartalék, `Declined`) vagy a komponens fejlesztői konfigurációja | Döntés: router vagy beállítás (9/6) |
| Migration Report Generator | Komponensjelentés = a tervfájl új fejezete (R1.14b) + gépi adat a projektmappában | Sablon (8. fejezet) |

**Ami új kód lenne:** csak a komponensspecifikus rögzítő/összehasonlító teszt és a nyilvántartás sémája. Új crate, workflow vagy könyvtár **csak** külön tulajdonosi jóváhagyással és a hely előzetes ellenőrzésével készül (a felhasználó eredeti kikötése és R1.14b szerint).

---

## 3. A rust-anything szerepe: fogalmi ellentmondás feloldása

Az 1.0 két dolgot kevert: (a) a rust-anything `record/bridge/diff/fuzz/bench/gate` képességeit külső eszközként, és (b) ugyanezeknek a képességeknek a **saját** CFA4-komponensekként való felépítését. Ez ugyanannak a funkciónak kettős megvalósítása.

**Döntési javaslat (D1):**

1. A **CFA4 saját eszközei (2. fejezet) a normatív megvalósítás.** Ezeken fut minden kapu, és ezek eredménye számít bizonyítéknak.
2. A rust-anything **opcionális fejlesztői segédeszköz**: legfeljebb forrást ad (jelölt-vázlat, rögzítési ötlet), de **egyetlen kaput sem dönthet el**, és a terv nélküle is teljesíthető.
3. A kimenete csak javaslat; a CFA4-be kerülő kódot ugyanúgy át kell vizsgálni és át kell vinni a normál PR-folyamaton (R1.6, R1.7).
4. Futásidejű, csomagolt vagy `Cargo.lock`-beli függőség **nem** lehet (AC-03, R3.3, `cargo deny`). Külön folyamatként, a repón kívüli telepítésből fut.
5. Ha a rust-anything-ből kód kerülne a CFA4-be, az R3.1 szerint: fejléc megtartása és sor az átvett-kód nyilvántartásban (`docs/licensing.md` §5), ugyanabban a commitban. Az MIT GPL-3-kompatibilis, de ezt a konkrét verzióra és függőségeire ellenőrizni kell (9/1).
6. Az eszköz csak akkor kerül használatba, ha a (9/1) kérdés tisztázódott: forrás, verzió, licenc, tényleges képességek és minimális Rust-verzió. Addig ez a terv „nem használja”.

---

## 4. A nyolc kijavított gyengeség

### 4.1 Toolchain-ütközés kezelése izolációval

- **Tény:** a rögzített toolchain 1.97.1; az 1.0-ban szereplő „1.95” elavult. Ha a rust-anything minimuma ≤ 1.97.1, **nincs ütközés**, és a CFA4 toolchainjét változatlanul használhatja.
- **Ha a minimuma magasabb (például 1.98+):** az eszköz a CFA4-tárolón **kívül**, külön könyvtárba települ (`cargo +<verzió> install --root <külön-mappa>`), külön `RUSTUP_TOOLCHAIN`-nel fut. A CFA4 `rust-toolchain.toml`, `Cargo.toml`, `Cargo.lock`, `deny.toml` **nem változik**. A precedens megvan: a fuzz-workflow a nightly-t is így használja.
- **Tilos:** `rustup default` módosítás, `rust-toolchain.toml` átírása, automatikus verziófrissítés, a workspace `rust-version` emelése (a CFA4 Rust-verziója külön tulajdonosi/gazdai döntés, R6.5).
- **Ellenőrzés:** `rustup show` + `git diff --stat -- rust-toolchain.toml Cargo.toml Cargo.lock` a futtatás előtt és után ugyanaz (a jegyzőkönyv része).
- Az izolált környezet létrehozása is a CFA4 szabályai szerint történik: csak a `.venv/bin/` Python (R6.6), Conda soha (R5.6).

### 4.2 Komponensenkénti, számszerű kapuküszöbök

Az 1.0 kapui („elfogadhatatlan regresszió”, „mérhető javulás”) mérhetetlenek voltak. **Szabály (D2):** a küszöböket a komponens **jóváhagyott tervfejezete** rögzíti **a baseline mérése előtt**, és a mérés után nem módosíthatók (különben a mérésből alakul a mérce). Az alábbi osztályok **javasolt kiinduló értékek**; a jóváhagyás komponensenként kell, és a tulajdonos ettől eltérhet. Ahol a repó már rögzít számot, hivatkozom rá, a többi **javaslat, nem tény**.

| Osztály | Mikor | Gate C (teljesítmény) – javaslat | Gate D (robusztusság) – javaslat |
|---|---|---|---|
| **T1 Kötegelt, offline átbocsátás** (index, batch, metaadat, utómunka) | nem interaktív, nagy adat | median gyorsulás ≥ 1,15× a „nagy” és „extrém” osztályon, a 95%-os konfidenciaintervallum alsó széle > 1,0×; p95 nem romlik > 5%-nál többet; csúcs-RSS ≤ baseline + 10%; CPU-idő ≤ baseline + 10% | 0 összeomlás, 0 timeout, 0 OOM a fuzz-futásban; 0 nyitott fuzz-találat; 8 órás soak: RSS-drift nincs |
| **T2 Interaktív** (képidő, keresés, előnézet) | a felhasználó vár rá | p95 késleltetés ≤ baseline (a mérési bizonytalanságon belül); **nincs új UI-szál-blokkolás**; ahol van repóbeli cél, az irányadó (pl. MG6: HUD-képkocka ≤ 16 ms, felengedés→művelet p95 ≤ 10 ms) | mint T1 + 0 holtpont |
| **T3 Valós idejű/késleltetésérzékeny** (MIDI, hang, jitter) | határidő-érzékeny | p99, p99,9 és maximum késleltetés ≤ baseline; jitter ≤ baseline; **eseményvesztés = 0**; sorrendiség = 100%; hangnál xrun = 0 a soak alatt (a speciális validáció a 4.6-ban) | mint T2 + a 4.6 szerinti hosszú futás |
| **T4 Háttér/orchestráció** (AI-előfeldolgozás, queue) | GPU/modell mellett fut | a teljes folyamat átbocsátása ≥ baseline; a **GPU-kihasználtság nem romlik** (a Rust-előfeldolgozás nem válhat szűk keresztmetszetté); RAM ≤ baseline + 10% | mint T1 |

Közös szabályok minden osztályra:
- **Statisztika:** legalább 10 mért ismétlés (a bemelegítés külön), váltakozó base/after sorrend (a `docs/performance.md` gyakorlata), a futás előtti és utáni load average és `lscpu` a jegyzőkönyvben; a „javulás” csak akkor állítható, ha a konfidenciaintervallumok nem fedik egymást (R5.5, AC-17).
- **Pontosság-kapu:** a Gate B tolerancia (4.4) nélkül a Gate C nem értékelhető.
- **Nem teljesítmény-alapú elutasítás:** a javulás önmagában nem elég, ha a stabilitás, a hardvertámogatás (4.7) vagy a licenc romlik.
- A kapuk **értékét** az 1.0 AC-17 szerint csak a 4.6 és 6. fejezetben leírt méréssel lehet igazolni; mérés hiányában „előzetes javaslat” (R5.5).

### 4.3 A mérések helye és hitelessége

- A **Gate C csak a referenciagépen** (vagy a tulajdonos által megnevezett géppel) mért eredménnyel nyitható (R5.5, `CFA4-RULE-PERF-GATE-001`). A GitHub-hosztolt futó zajos és más hardver, ezért teljesítménykapu **nem lehet automatikus CI-kapu**; a CI csak a determinisztikus részt futtatja (4.8).
- A referenciagép sajátosságai, amelyeket a jegyzőkönyvnek rögzítenie kell: 88 szál / 2 NUMA (rögzített magok egy NUMA-csomóponton), 512 GiB RAM **elfedi a memórianyomást** (ezért kötelező a `run-minspec.sh` 32 GB-os és 16 GB-os profilja is), Broadwell-magok (a mai CPU-knál gyengébbek; SIMD-állítás csak az ott elérhető utasításkészletre igaz), CPU-only méréshez mindkét NVIDIA-kártyát el kell rejteni és `--hw off`.
- Ha a referenciagépes mérés elmarad, a `docs/development/deferred-physical-tests.md`-be sor kerül (R1.15, `coordination.md` §2.14), és az eredmény „előzetes javaslat” marad.
- A nyers mérés gépi adat: `docs/plans/<PROJEKT-ID>/` mappa; Markdown nem.

### 4.4 A tolerancia jóváhagyója

- Az 1.0 szerint „a tolerancia nem a tesztrendszeré”; **ki** dönt, nem volt megadva. **Szabály (D3):** a toleranciát (típus: exact / numerikus / szemantikus / kimeneti; érték; indok) a komponens tervfejezetében **a tulajdonos hagyja jóvá**, a kifejezett „jóváhagyva”/„mehet” formában (R1.2a). A migráló munkamenet javaslatot tehet, **maga nem hagyhatja jóvá**, és a mérési eredményből utólag nem húzhat toleranciát (a küszöbök rögzítése a baseline előtt, 4.2).
- **Meglévő mechanizmus újrahasználata:** AI-workereknél az SDK-manifest `validated.golden` + a `cfa4-tasks` `Tolerance::admits`; az ACS „eltérő eredményhez jóváhagyás” elve (ADR 0008) már ezt írja elő. Nem készül második toleranciamodell.
- **A jóváhagyás ember-döntés.** Az R5.12 szellemében (emberi döntést kikényszerítő művelet) a migrációs ACCEPT/ACCEPT WITH RESTRICTIONS/REJECT/ROLLBACK döntést a tulajdonos hozza; a fejlesztő munkamenet csak előterjeszt. Hogy ez gépileg is kikényszerített `human_only` parancs legyen-e, nyitott kérdés (9/8): a keretrendszer fejlesztőeszköz, nem terméküzem.

### 4.5 Nyelvfüggetlen record/replay (Python, C++, Rust)

A rögzítést **a komponens határán** végezzük, nem a nyelvén belül. Három határtípus:

| Határ | Példa | Rögzítés | Visszajátszás |
|---|---|---|---|
| **Folyamat- vagy protokollhatár** | AI-worker (SDK-protokoll), USD/VDB-worker, libobs, FFmpeg CLI | az üzenetfolyam: `examples/messages/*.jsonl` formátumú, séma szerint érvényes JSONL + a hivatkozott fájlok sha256-tal | ugyanaz az üzenetsor mindkét implementációra (Python/C++ eredeti vs Rust), a válaszok összevetése. **Az SDK-t nem módosítjuk**; csak a szerződéséhez igazodunk, és ha protokollváltozás kellene, az az SDK gazdájának dolga (§3c) |
| **Parancs-/CLI-határ** | `cfa4-cli serve`, vezérlőcsatorna (`docs/control-protocol.md`) | parancs-azonosító + paraméter + eredmény JSON | a parancs újrafuttatása izolált projektmásolaton |
| **Függvény-/adathatár (Rust-on belül)** | `cfa4-mi` hash, élőszal-algoritmus | bemenet-kimenet vektor (bináris + sha256, kis fájl a repóban, nagy rögzített commit+sha256 alatt, R6.4) | a Rust-oldali teszt a vektort olvassa; a Python/C++ eredetit az **oracle-minta** szerint külső folyamatként futtatjuk (mint az FFmpeg-oracle) |

Szabályok:
- **Nincs process-on belüli FFI Python/C++ és Rust között**: `unsafe` csak a `crates/platform`-ban lehet (R2.3). A két implementáció összehasonlítása mindig folyamat- vagy adatszinten történik.
- **A rögzített formátum nyelvfüggetlen:** JSONL (szöveg), bináris tartalom fájlként + sha256, **IEEE-754 lebegőpontos érték a pontos bitmintájával is** (hex), hogy a numerikus tolerancia utólag számolható legyen.
- **A rögzítés tiszta:** nincs titok, hitelesítő adat, API-kulcs, személyes adat vagy a felhasználó valódi médiája a rögzítésben (a VISION 2.3 helyi-adat elve; 10. fejezet 1.0 biztonsági szabályai). Rögzítés előtt kötelező szűrés + tiltólista-teszt.
- **Mellékhatások:** a rögzítés/visszajátszás mindig egyszer használatos, másolt munkakönyvtárban és (ha van) tesztadatbázison fut; a hálózat el van zárva; a visszajátszás **idempotenciáját** külön teszt igazolja (kétszeri futtatás ugyanazt adja). A homokozóra a CFA4 `cfa4-sandbox` (Landlock/seccomp) irányát kell követni, ha elérhető.
- Az AI-modellek kimenete **nem determinisztikus** lehet: ilyenkor a rögzített „arany” kimenet nem bitazonos, hanem a manifest `validated.golden` tolerancia szerinti.

### 4.6 Valós idejű részek speciális validációja

A Control Surface és hang jellegű komponensek (T3) **nem engedhetők tovább** a 4.2 általános benchmarkjával. Kötelező kiegészítés:

1. **Mért mennyiségek:** késleltetés eloszlás (p50/p99/p99,9/max), jitter, sorrendiség, eseményvesztés, hangnál xrun; a hisztogram nyers adata a gépi adat része.
2. **Forrás:** szintetikus, ismételhető eseményfolyam (rögzített időbélyegekkel) **és** valódi eszköz. A valódi eszközös próba fizikai teszt: ha elmarad, a `deferred-physical-tests.md`-be kerül (a Gesture MG-sorozatnak már vannak ilyen sorai).
3. **Nincs allokáció, zár vagy blokkoló hívás** a valós idejű úton a Rust-kódban; ezt kódszintű ellenőrzés (átnézés + teszt) igazolja. A UI-szál szabályai érvényesek (`catch_unwind`, nincs blokkolás, R2.5).
4. **Terhelés alatti mérés:** a mérés a CFA4 többi részének terhelése mellett fut (render + lejátszás + export), nem üres gépen; plusz a minimumgép-profil (4.3).
5. **Hosszú futás:** legalább 8 óra soak (javaslat), eseményvesztés és jitter-drift nélkül.
6. **Eszközkompatibilitás:** a támogatott eszközök listája komponensenként a tervben; új eszközkompatibilitás-romlás = REJECT.
7. A T3-komponens **csak akkor** léphet Gate E-re, ha a fenti pontokból minden mért.

### 4.7 A szekvenciális migrációs szabály indokolása és oldása

Az 1.0 szerint „új migráció nem kezdhető, amíg az előző nincs dokumentálva” – ok nélkül. **Az indokok** (ezek teszik érvényessé, ezek adják a határát is):
- **Mérési zavarás:** két egyidejű változás ugyanazon a referenciagépen és ugyanazon a build-profilon összemossa a baseline-t (`docs/performance.md`: az összehasonlítás csak azonos build-profillal érvényes).
- **Közös erőforrások:** egy referenciagép, a `strict` main-szabály miatt egyszerre egy PR validálódik (`coordination.md` §3b), a gazda egyedül olvaszt.
- **Egy PR = egy téma** (R1.6), 30 nyitott PR felett nincs új téma (R1.11).
- **Egy projekt = egy terv** (R1.14b): a komponensenkénti munka a tervfájl fejezete.

**Szabály (D4):** a „megfelelő állapotban dokumentált” jelentése: a komponens elérte a **kapudöntést** (ACCEPT/ACCEPT WITH RESTRICTIONS/REJECT) és a **jelentés** (8. fejezet) a tervben van. A **végleges bevezetés és a stabilitási idő nem akadály**: ezek alatt a következő komponens baseline-ja és fejlesztése folyhat, **ha** (a) más komponensről van szó, (b) nincs közös függőségük, és (c) a mérési időablakok nem fedik egymást. Tehát nem szigorú sorrend, hanem **mérés- és PR-izoláció**.

### 4.8 Az árnyék-futtatás mellékhatásai

Az 1.0 „összehasonlító futtatás”-a (hibrid migráció E, F8) a felhasználó adatán két implementációt futtatna egyszerre. Szabályok:

1. **Alapállapot: árnyékfuttatás csak offline,** rögzített korpuszon (4.5), fejlesztői és CI-környezetben. A felhasználó éles projektjén **alapból nincs** árnyékfuttatás.
2. **Mellékhatásos komponensnél** (fájlírás, adatbázis, hálózat, eszköz) az árnyék-példány **soha** nem ír az élő célra: csak másolt/ideiglenes célra, vagy a művelet *csak olvasó* részére korlátozódik. Ha a komponens mellékhatása nem szétválasztható, **az árnyékfuttatás nem alkalmazható**, a validáció marad az offline rögzített/visszajátszott változat.
3. **Erőforrás:** az árnyékfuttatás a számítási igényt duplázza; a teljesítménykapu (responsivitás, párhuzamosság) szerint ez nem rontja a felhasználói élményt, **csak** ACS-ütemezővel, alacsony prioritású, erőforrás-korláttal, és csak a fejlesztő kifejezett beállítására. Mintavétel (nem minden hívás) javasolt.
4. **Adatvédelem:** az eltéréseket helyben naplózzuk, tartalom (média, szöveg) nélkül, csak azonosítókkal és kivonattal; semmi nem hagyja el a gépet (VISION 2.3, 5.).
5. **Összeomlás-védelem:** az árnyék-példány `catch_unwind` alatt fut (R2.5); a panic vagy időtúllépés **soha** nem az éles útvonal hibája; az eredeti út kimenete a mérvadó.
6. **Visszaállítás:** az árnyékfuttatás kikapcsolása nem igényel újraindítást és adatmigrációt.

### 4.9 Összefoglaló: a nyolc gyengeség

| # | Gyengeség | Javítás | Hol |
|---|---|---|---|
| 1 | Toolchain-ütközés | izoláció; a tény: 1.97.1, nem 1.95; semmi nem változik a repóban | 4.1 |
| 2 | rust-anything vs 10 komponens | CFA4-eszközök a normatívak; rust-anything opcionális segéd | 2., 3. |
| 3 | Mérhetetlen kapuk | négy osztály számszerű, a baseline előtt rögzített küszöbbel (javaslat, jóváhagyás kell) | 4.2, 4.3 |
| 4 | Tolerancia jóváhagyója | tulajdonos, komponensenként; meglévő `Tolerance::admits` | 4.4 |
| 5 | Nyelvfüggetlen record/replay | rögzítés a komponens határán (protokoll/CLI/adat), nincs in-process FFI | 4.5 |
| 6 | Valós idejű validáció | T3 külön kapu, hisztogram, soak, terhelés alatt, valódi eszköz | 4.6 |
| 7 | Szekvenciális szabály | az okok megnevezve; mérés- és PR-izoláció, nem szigorú sorrend | 4.7 |
| 8 | Árnyékfuttatás mellékhatása | alapból offline; mellékhatásnál tilos; erőforrás- és adatvédelmi korlát | 4.8 |

---

## 5. Migrációs jelöltek és célterületek (a 6. fejezet átdolgozása)

**Egy komponens sem migrálandó kijelölés.** Ez a lista azt mutatja, mit **lehet** mérni, és melyik már Rust.

| Terület | Állapot a repóban | Következmény |
|---|---|---|
| Media Engine (render, kodekek, színkezelés, keretek) | **már Rust** (`crates/render`, `codecs`, `color`, `frame`, 70+ kodek-crate) | Nincs „migráció”; legfeljebb Rust-on belüli optimalizálás, ami a `cargo xtask bench` + PERF-GATE hatáskörébe tartozik, nem ide. FFmpeg/GStreamer nem migrálható (R5.2, ADR 0005) |
| Media Intelligence | `crates/mi` már Rust (tiszta logika, adatbázis nélkül); PostgreSQL/pgvector a döntés szerint marad (ADR 0006, `CFA4-TASKSTORE-PG-001`) | Nincs migrációs cél; DB nem cserélhető |
| AI Video/Audio | a workerek (AI_modules) Python/C++ lehetnek; a GPU-utak (CUDA, Vulkan, stb.) megőrzendők; GPU-s funkció nem lehet csak-CPU és fordítva (ADR 0004, ACS) | Csak **CPU-oldali előfeldolgozás/utófeldolgozás** vizsgálható, **az AI_modules gazdájának és tervének keretében**; a modell nem írható át |
| Event Fabric | `CFA4-EVENT-FABRIC-001` terv létezik | A teljes Fabric nem migrálható; csak izolálható algoritmus, mérés alapján |
| Control Surface | Rust + Gesture MG-sorozat, saját mérések (MG6) | T3 (4.6); a valós idejű rész csak speciális validációval |
| Qt6 GUI | Python/PySide6 (`python/cfa4_qt`); a GUI **nem** migrálandó (R5.7) | A GUI-ból csak GUI-független adatfeldolgozás vizsgálható, Qt-architektúra és UI-szál-szabályok megőrzésével |
| BacklotHub, `cfa4_audit`, `cfa4_files` | **szándékosan Python**, szerkesztőfolyamaton kívül (R5.4a) | **NEM MIGRÁLANDÓ** alapértelmezés; csak külön tulajdonosi döntéssel |
| `workers/` (USD, VDB), libobs | külön folyamat, C/C++ vagy külső | R5.4 szerint maradhat, ha nem lassít; migráció csak mérésből |
| `mlt`, `spdk` tárolók | `mlt`: forrás/donor és SC5 import (`CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001`); `spdk` szerepe a CFA4 dokumentációból **nem derül ki** | Nem vizsgálható, amíg a szerepük nincs tisztázva (9/4) |

**Következmény a jelölt-prioritásra:** az 1.0 P0–P3/NEM MIGRÁLANDÓ kategóriái megmaradnak, de a nyilvántartás **alapértelmezése NEM MIGRÁLANDÓ**; P0–P2 csak profilozott, mért probléma alapján vehető fel, és komponensenként a tulajdonos hagyja jóvá (R1.1, R1.3, 9/5).

---

## 6. Adaptive Capability System (ACS) illesztés

A migráció nem szűkítheti a támogatott hardvert, és nem válhat kötelező úttá (AC-10). Konkrétan:
- A Rust-út és az eredeti út is a **`cfa4-route`/ACS** által ismert, **tartalékkal rendelkező** út; a kihagyás oka rögzül (ADR 0004).
- A **GPU/CPU szimmetria** nem sérülhet: GPU-s funkció nem lesz csak-CPU, CPU-s nem lesz csak-GPU (R5.3; VISION 2.4).
- A **minimumprofil** (ACS: 16 GB minimum, 32 GB ajánlott; 12 GB VRAM az AI alsó határa) méréssel igazolt kell legyen: a migráció nem rontja a minimumgépen a „lassabban, de lefut” elvet.
- **Nincs néma minőségcsökkentés**: ha a Rust-út eltérő eredményt ad, az a jóváhagyott tolerancián belül van (4.4), különben nem aktiválható.
- A **hardverfüggő optimalizáció** (SIMD, szálszám) futásidejű képességfelmérésből jön, nem fordítási időből, mert a kiadott csomag minden gépre ugyanaz (ADR 0004/4).

---

## 7. Fázisok (F0–F9) a CFA4 szabályaihoz igazítva

A fázisok váza az 1.0-é, a CFA4-hez igazított különbségekkel. **Minden fázis csak jóváhagyott terv alapján indul (R1.1, R1.2); eltérés = megállás és jóváhagyáskérés.**

| Fázis | Tartalom | CFA4-igazítás |
|---|---|---|
| **F0** | leletek, kompatibilitás, ütközéslista | **Ez a dokumentum az F0 jelentése.** F0 lezárása a 9. fejezet kérdéseinek megválaszolása után |
| **F1** | nyilvántartás + jelöltválasztás | profilozás a **meglévő** `xtask bench`-csel; nyilvántartás gépi adatként a projektmappában; alapértelmezés NEM MIGRÁLANDÓ |
| **F2** | baseline és rögzítés | 4.5 szerint; referenciagépes rögzítés; `deferred-physical-tests` sor, ha elmarad |
| **F3** | Rust jelölt | a **meglévő workspace-ben**, `unsafe` nélkül (R2.3), `Result`-alapú hibakezeléssel (R2.1–R2.2), rétegezés (`cargo xtask layers`), új függőség csak GPL-3-kompatibilis és `cargo deny`-t kiálló, egy PR = egy téma |
| **F4** | differenciális validáció | 4.4 szerinti tolerancia; AI-workereknél `validated.golden` |
| **F5** | benchmark | 4.2–4.3; referenciagépen; minimumgép-profil is |
| **F6** | fuzz + robusztusság | a **meglévő** `fuzz/` + `xtask fuzz-targets`; találat → regressziós teszt (R2.6); T3: 4.6 |
| **F7** | kapuk A–F | 8. fejezet jelentés; a döntést a tulajdonos hozza (4.4) |
| **F8** | fokozatos bevezetés | fejlesztői beállítás/router; nincs új GUI-kapcsoló; árnyékfuttatás csak a 4.8 szerint |
| **F9** | végleges migráció | az eredeti implementáció csak külön tulajdonosi döntéssel és stabilitási idő után távolítható el; **az eltávolításhoz is jóváhagyott terv kell** (R1.1) |

**CI (az 1.0 11. fejezetének javítása).** Az 1.0 azt írta, hogy minden migrációra automatikusan fusson a teljes lánc. Ez **ütközik az R6.2-vel** (PR-on csak a `cargo-check` kapu fordít). Helyes szabály:
- automatikus: a `cargo-check` kapu és a gyors, nem fordító ellenőrzések;
- **címkére/kézi indításra:** a teljes validáció (`cfa4-full-validation`), a differenciális tesztek, a fuzz-smoke (`cargo test --lib` a `fuzz/`-ban);
- **csak kézzel, referenciagépen:** a teljesítmény-benchmark (Gate C), a soak, a valódi eszközös próba;
- tilos: automatikus migráció, automatikus forrásátírás, toolchain-emelés; a sikertelen kötelező kapu blokkol, benchmark-regresszió esetén nincs automatikus merge/aktiválás (a beolvasztás amúgy is a gazdáé, R1.7).

---

## 8. Kapuk A–F és komponensjelentés

A kapuk az 1.0-ból maradnak (A baseline, B funkció, C teljesítmény, D robusztusság, E integráció, F visszaállítás). A **különbség:**
- Minden kapuérték a 4.2 szerinti **előre rögzített** komponensküszöbhöz van kötve.
- Az **E** kapu a CFA4 kapuit használja (`cargo xtask ci`, `cargo test --workspace --exclude cfa4-ui --release`, Python-ellenőrzések, ha érintett; R6.1) és a **Qt6 GUI-együttműködést** (`cfa4-cli serve` határ, `docs/qt-gui.md`). Linux/amd64 az egyetlen cél (AC-11).
- Az **F** kapu: az eredeti út elérhető marad; a visszaállítás **tesztelt**; a Rust-út letiltható **újraindítás és adatmigráció nélkül**; hibás Rust-út nem veszélyezteti a CFA4-et (`catch_unwind`, §0).
- **Jelentés:** komponensenként a tervfájl egy **fejezete** (R1.14b) a gépi adatokra (nyers mérés, hisztogram) mutató hivatkozásokkal; sablon: identitás, baseline (hardver, build-profil, load, `lscpu`), funkcionális validáció (tesztek, eltérések, tolerancia + jóváhagyás idézete), teljesítmény (4.2 mutatók, bizonytalanság), robusztusság, integráció, döntés (ACCEPT / ACCEPT WITH RESTRICTIONS / REJECT / ROLLBACK, a tulajdonos döntése), visszaállítási állapot. Új tervfájl csak új projekthez (R1.14b).

**Elfogadási kritériumok (AC-01…AC-18) változásai az 1.0-hoz képest:**
- **AC-01:** a 2. fejezet leképezése jóváhagyva, **új crate/könyvtár/workflow nincs** külön jóváhagyás nélkül.
- **AC-02/03:** a repóban a toolchain-fájlok és a `Cargo.lock` bájtra azonosak; a rust-anything nincs függőségként.
- **AC-05/06:** a rögzítés a 4.5 szerinti, titokmentes, idempotens.
- **AC-07/17:** minden teljesítményállítás referenciagépes, a 4.2 statisztikai feltételével; hiányában „előzetes javaslat” (R5.5).
- **AC-09:** a visszaállítás tesztelt, újraindítás nélkül.
- **AC-12 (együttélés):** a rust-anything és bármely eszköz külön folyamat, nem ütközik a rendszercsomagokkal.
- **AC-13:** `cargo deny check licenses` + az átvett kód nyilvántartása (R3.1, `licensing.md` §5).
- **Új AC-19 (jóváhagyás):** minden komponens-terv, tolerancia és kapudöntés tulajdonosi jóváhagyása idézve a tervfejezetben.
- **Új AC-20 (valós idejű):** T3 komponens csak a 4.6 minden pontjának mérésével léphet tovább.
- **Új AC-21 (árnyékfuttatás):** 4.8 megsértése = REJECT.
- **AC-15/16:** tömeges migráció és idő előtti csere tilos (változatlan).

---

## 9. Döntések és nyitott kérdések

### 9.0 Rögzített tulajdonosi döntések (István, 2026-12-18: „a javaslataid elfogadom”)

| Döntés | Tartalom |
|---|---|
| **D1** | A CFA4 saját eszközei a normatívak; a rust-anything legfeljebb opcionális segéd, kaput nem dönt el (3. fejezet) |
| **D2** | A komponensküszöböket a baseline előtt rögzítjük, utólag nem módosíthatók; a 4.2 táblázat értékei a **kiinduló értékek** (T1 ≥ 1,15× és CI-alsó > 1,0×, p95 ≤ +5%, RSS és CPU-idő ≤ +10%, ≥ 10 ismétlés, 8 órás soak) – komponensenként a tervfejezetben pontosíthatók, jóváhagyással (9/7) |
| **D3** | A toleranciát és a kapudöntést a tulajdonos hagyja jóvá; a migráló munkamenet csak előterjeszt (4.4) |
| **D4** | A szekvenciális szabály a 4.7 szerinti mérés- és PR-izoláció |
| 9/3 | A keretrendszer az **editor** tárolóban él; az AI-workerek migrációja az AI_modules gazdájának tervében történik |
| 9/5 | Új projekt: `CFA4-RUST-MIGRATION-VALIDATION-001` a `docs/plans/README.md` jegyzékében; a komponensek alapértelmezésben a **tervfájl fejezetei** (R1.14b), önálló projekt csak külön jóváhagyással |
| 9/7 | A 4.2 küszöbök elfogadva kiinduló értékként |
| 9/8 | Nincs gépi `human_only` kikényszerítés; a tervfejezetben idézett tulajdonosi jóváhagyás elég |
| 9/10 | Árnyékfuttatás csak offline, rögzített korpuszon; a felhasználó gépén nem |

### 9.1 A korábban nyitott kérdések lezárása (1.3, tulajdonosi utasítás: 2026-12-19)

A tulajdonos jelezte, hogy ezekre már válaszolt, és nem kérdezzük újra: ahol nem adott külön választ, a terv szerinti alapértelmezés érvényes. A **változásról a főcsevegésben** adunk jelzést.

| # | Kérdés | Rögzített válasz |
|---|---|---|
| 1 | rust-anything azonosítása | Forrás: https://github.com/erkamyaman/rust-anything (a tulajdonos megadta, 2026-12-15). A tároló oldala szerint: MIT licenc; parancsok `record`, `bridge`, `diff`, `fuzz`, `bench`, `gate` (nyelvek: Python, C és más); telepítés `cargo install rust-anything`; a minimális Rust-verzió **nincs kiírva**; a saját önteszthez Node.js 22.6+ kell; a `gate` futtathat `cargo deny`/`cargo audit` ellenőrzést. **A használat előtt még ellenőrizendő (F0):** a konkrét verzió, a függőségei és azok licence, a minimális Rust-verzió (`cargo install` után, izoláltan, 4.1 szerint). A 3. fejezet (D1) változatlan: opcionális segéd, kaput nem dönt el |
| 2 | „Rust 1.95” eredete | Az irányadó a repó: **Rust 1.97.1** (`rust-toolchain.toml`). Az 1.95 elavultnak minősül, nincs teendő |
| 3, 5, 7, 8, 10 | – | a 9.0 szerint eldőlt |
| 4 | `spdk`, `mlt` szerepe | Alapértelmezés (5. fejezet): **nem jelölt**, amíg a szerepük dokumentálva nincs; az `mlt` csak donor/SC5-import |
| 6 | Aktiválási kapcsoló helye | Alapértelmezés: **komponensenkénti fejlesztői konfiguráció**; a `cfa4-route` csak a médiaszámítási családoknál (ADR 0004), a komponensterv dönt |
| 9 | Referenciagépes mérések ütemezése | Alapértelmezés: kézi futtatás a referenciagépen a tulajdonos/gazda által; ha elmarad, sor a `deferred-physical-tests.md`-ben (R1.15) |
| 11 | Átfedés a meglévő tervekkel | Alapértelmezés: a `CFA4-RULE-PERF-GATE-001`, `CFA4-SECURITY-001`, `CFA4-PY-TYPING-001`, `CFA4-ADAPTIVE-CAPABILITY-001`, `CFA4-CODEC-FELMERES-RUSTAV` terveket **nem módosítjuk**; átfedésnél PR-ban jelezzük (R1.4) |

Következmény: az F0 nyitott kérdései lezártak. Az F1 és a további fázisok továbbra is külön, kifejezett jóváhagyásra indulnak (R1.1, R1.2a).

---

## 10. A jóváhagyás utáni bevitel (R1.14a, R1.14b)

1. Jóváhagyásig ez a fájl **nem kerül PR-ba**, és nem jön létre issue sem (a „Gazda: …” issue csak beolvasztandó PR-ról szól).
2. Jóváhagyás („jóváhagyva”/„mehet”) után: változatlan tartalommal `docs/plans/CFA4-RUST-MIGRATION-VALIDATION-001.md` néven, a `docs/plans/README.md` projektjegyzékének egy új sorával (a tulajdonosi jóváhagyás idézetével), **egy PR-ban, egy témával**, a PR leírásában `Munkamenet:` sor, a commitokban `Claude-Session:` sor (R1.9), a `cfa4-plan-index` ellenőrzés zölden. Kész PR: „Ready for review”; a beolvasztás a gazda dolga (R1.7, R1.12). Kockázat: a terv nem szabályfájl, így CodeRabbit „nem kell”, hacsak a PR szabályfájlt is érint (`coordination.md` §2.9).
3. A fejlesztés (F1…) **külön jóváhagyásra** vár; az első engedélyezhető munka az F0 lezárása (a 9. fejezet kérdései).

---

## 11. F1 – nyilvántartás (jelentés, 2026-12-20)

A tulajdonos jóváhagyta az F1-et („Jóváhagyva, mérés dönt”, 2026-12-19, döntéskártya): komponens nincs előre kijelölve. Eredmény: [`registry-F1-2026-12-19.json`](CFA4-RUST-MIGRATION-VALIDATION-001/registry-F1-2026-12-19.json), statikus leltár a nem-Rust részekről (Qt6 GUI, BacklotHub, `cfa4_audit`, `cfa4_devtools`, USD/VDB-workerek, `mlt`, `spdk`). **Egy komponens sem kerül P0–P2-be**: mért probléma nincs, ezért minden NEM MIGRÁLANDÓ (2.1, 5.). Érvényes profilozás nem készült, mert az F1 környezete nem a referenciagép; a mérés a [`deferred-physical-tests.md`](../development/deferred-physical-tests.md) új sorában vár (R1.15). Az F2 külön jóváhagyást igényel.

## Változásnapló

| Dátum | Verzió | Változás |
|---|---|---|
| 2026-12-12 | 1.0 | Eredeti terv (a tulajdonos beküldése, projektchat) |
| 2026-12-20 | 1.3 (F1) | 11. fejezet: F1 nyilvántartás és a hozzá tartozó gépi adat; referenciagépes mérés a deferred-listában |
| 2026-12-19 | 1.3 | A 9.1 nyitott kérdései lezárva a tulajdonos utasítása szerint (válaszok és terv szerinti alapértelmezések); a rust-anything forrása és a tároló oldalán olvasható adatai rögzítve (MIT, nincs kiírt minimális Rust-verzió); ellenőrzése az F0-ban marad |
| 2026-12-18 | 1.2 | Tulajdonosi jóváhagyás (2026-12-15) és a javaslatok elfogadása (2026-12-18) rögzítve: D1–D4, 9/3, 9/5, 9/7, 9/8, 9/10 eldőlt; nyitott marad: 1, 2, 4, 6, 9, 11 |
| 2026-12-13 | 1.1 | CFA4-kompatibilis átdolgozás: F0-leletek a három tárolóból, a komponensek leképezése a meglévő eszközökre, a nyolc ismert gyengeség javítása (4. fejezet), a CI-szabály az R6.2-hez igazítva, jelöltek valós állapota, nyitott kérdések |
