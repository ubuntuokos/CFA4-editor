# CFA4-DEV-WORKTRUNK-001 – elemzés és javaslat

**Készült:** 2026-11-05 · **Alap:** `CinemaFundArchitecture4` `main` @ `10fb82c` (felhős klón), Worktrunk dokumentáció (`max-sixty/worktrunk` `main`), crates.io adatok.
**Módszer:** csak olvasás. Semmi nem lett telepítve, módosítva, worktree nem jött létre, PR nem nyílt. Az F1 nem kezdődött el.
**Fontos:** ez a vizsgálat felhős klónban futott, nem a tulajdonos Ubuntu Studio 26.04 gépén. A gépfüggő pontokat **[GÉPEN]** jelöli: azokat ott kell ellenőrizni.

---

## 1. Összefoglaló

A terv biztonsági szemlélete jó (fázisonkénti kapu, tiltott destruktív parancsok, „a worktree nem sandbox”). Hat ponton viszont a mostani formájában nem hajtható végre pontosan, vagy hamis eredményt adna:

1. **A Rust-verzió adat elavult.** A repo ma **1.97.1**-et rögzít (`rust-toolchain.toml`), nem 1.95.0-t. A Worktrunk legfrissebb kiadása (0.81.0) **1.98**-at kér, a 0.80.0 még 1.97-et. Ez forrásból fordításnál számít, előre fordított binárisnál nem.
2. **A Worktrunk fő funkciói ütköznek a CFA4 folyamatával.** A `wt merge` helyben squash-ol, rebase-el, a `main`-be fast-forwardol, majd **törli a worktree-t és az ágat**. A CFA4-ben az integráció GitHub PR-on át, a gazda feladata (`docs/coordination.md` §2.3). A `wt merge` használatát ezért teljesen tiltani kell, nem csak az „automatikus” formáját.
3. **ext4-en nincs reflink.** A Worktrunk saját dokumentációja szerint a copy-on-write cache csak APFS-en, btrfs-en és XFS-en működik. Ezt nem kell tesztelni, ez ismert. Viszont a `wt step copy-ignored` alapból **minden** gitignored fájlt másol (`target/`, `.venv/`, `plan/`, `log/`), és ext4-en ez teljes másolás. A másolt `.venv` abszolút útvonalai miatt el is romlik.
4. **A technológiai lista nem a repót írja le.** Nincs npm- és yarn-projekt, nincs C/C++/CMake build, a Qt6 PySide6-on át, Pythonból fut. PostgreSQL egyelőre csak döntés (ADR-0006), kód és adatbázis-crate még nincs.
5. **A terv az AI-ORCHESTRATION része.** A tulajdonos pontosítása szerint (2026-11-05) a Worktrunk a CFA4-DEV-AI-ORCHESTRATION-001 TC-02 „Workspace Coordinator” eszköze. Ott az F0 (#336) még nincs elfogadva, F1–F9 nincs engedélyezve, ezt a Worktrunk F1 előtt figyelembe kell venni.
6. **A hookbiztonság szabálya hiányos.** A projekthookok (`.config/wt.toml`) jóváhagyást kérnek, de a **felhasználói hookok nem**, a `--yes` átlépi a jóváhagyást, a `post-*` hookok a háttérben futnak. A Claude Code plugin `WorktreeRemove` hookja ráadásul `wt remove`-ra irányítja a Claude saját worktree-törlését, ami az ágat is törli, ha „beolvasztottnak” látja.

**Javaslatom:** a tervet egy 1.1-es revízióval javítsuk (2–6. fejezet lent), utána az F0 a gépen fusson. Mielőtt sok munka megy bele, érdemes kimondani az értékajánlatot is: ext4-en, `wt merge` nélkül, hookok nélkül a Worktrunk haszna főleg a `wt switch -c`, a `wt list` áttekintés és a Claude-aktivitásjelölők. A Claude Code ma is tud natív worktree-t (`.claude/worktrees/` már szerepel a `.gitignore`-ban). Az F1-ben ezért legyen egy összevetés a „sima `git worktree` + Claude Code natív worktree” alapvonallal.

---

## 2. Tényhelyesbítések a repo alapján

### 2.1 Rust és Worktrunk-verzió (WT-AC-02)

| Adat | Érték | Forrás |
|---|---|---|
| CFA4 rögzített toolchain | `1.97.1` (profile minimal, rustfmt, clippy) | `rust-toolchain.toml` |
| CFA4 workspace `rust-version` | `1.97` | `Cargo.toml:13` |
| Worktrunk 0.81.0 (2026-10-20) | `rust-version = 1.98`, MIT OR Apache-2.0 | crates.io, `Cargo.toml` |
| Worktrunk 0.80.0 (2026-09-27) | `rust-version = 1.97` | crates.io |
| Telepített rustc a gépen | **[GÉPEN]** `rustc -V`, `rustup show` | – |

Következmények:

- A `rust-toolchain.toml` könyvtárhoz kötött. Ha valaki a CFA4 könyvtárában adja ki a `cargo install worktrunk` parancsot, az 1.97.1-gyel fordít, és a 0.81.0 elbukik. Ez a BLOCKED-ok egyik valószínű, de félrevezető oka lehet.
- A Worktrunk MSRV-je nem a CFA4 toolchain kérdése, mert a `wt` különálló eszköz. Három út van, a CFA4 toolchain egyikhez sem változik:
  - **A (javasolt):** előre fordított Linux amd64 bináris, rögzített verzióval, ellenőrzőösszeggel. A kiadási eszközök listáját innen nem értem el (a GitHub API ehhez a repóhoz nincs engedélyezve ebben a munkamenetben), ezért ez **[GÉPEN]** / F1-ben ellenőrizendő.
  - **B:** `cargo install worktrunk --version 0.80.0 --locked`, a CFA4 könyvtárán kívül, a meglévő 1.97.x toolchainnel. Nem kell új toolchain, de egy kiadással le vagyunk maradva.
  - **C:** külön 1.98-as toolchain a 0.81.0-hoz. Ez új toolchain telepítése, a terv 4. fejezete szerint külön jóváhagyás kell hozzá.
- A terv mondata („a korábban megadott CFA4 Rust-verzió 1.95.0”) helyett: „a CFA4 toolchain a `rust-toolchain.toml` szerinti érték, az F1 idején onnan olvasandó”.

### 2.2 Technológiák (6. fejezet)

| Terv szerint | Repo valósága | Javasolt státusz az F4-ben |
|---|---|---|
| Rust/Cargo | 1 workspace, `crates/*` (63 crate), `apps/*` (cfa4, cfa4-cli), `xtask`, resolver 3 | releváns |
| Python | `pyproject.toml`, Python ≥3.12, `.venv` a repo gyökerében, `requirements/linux-amd64.txt` hash-ekkel, `pip install -e .` | releváns, worktree-nként külön `.venv` kötelező (az editable telepítés egy worktree útvonalához köt) |
| Qt6 | PySide6 (`qt` extra), nem C++ | a Python-sorba olvad |
| C/C++ | nincs saját C/C++ build (CMake, Meson, qmake nincs) | NOT_APPLICABLE |
| npm / yarn | nincs `package.json` / lockfile | NOT_APPLICABLE |
| PostgreSQL | ADR-0006 elfogadva, kód még nincs | NOT_APPLICABLE most; újranyitandó, amikor a BacklotHub adatrétege bekerül |

### 2.3 ext4, reflink, cache (WT-AC-04, WT-AC-07)

- A reflink-teszt az F2-ben fölösleges: ext4-en nincs reflink. Elég egy mondat: „ext4-en a `copy-ignored` teljes másolás”.
- A `copy-ignored` alapértelmezése veszélyes ebben a repóban. A `.gitignore` szerint a `target/`, `.venv/`, `plan/` (karbantartói helyi anyag), `log/`, `dist/` mind másolódna. Javaslat: ha egyáltalán használjuk, csak `--require-include` kapcsolóval, és `.worktreeinclude` nélkül (azaz no-op). A `target/` és `.venv/` soha ne másolódjon.
- Cargo: a `CARGO_HOME` (registry, git cache) közös lehet, a Cargo maga zárolja. A `target/` worktree-nként külön (a `CLAUDE.md` már előírja: `CARGO_TARGET_DIR=target/agent-<név>`). A közös `target/` zárolási versenyt okozna.
- Teszt-fixture-ök: a `CFA4_FIXTURES` megosztható a worktree-k között (`docs/testing.md`), de csak olvasásra.
- **[GÉPEN]** mérendő: egy friss `target/` mérete és a szabad hely azon a partíción, ahol a worktree-k lesznek. Ha a hely szűk, tulajdonosi döntés lehet egy külön XFS- vagy btrfs-kötet a worktree-knek (ott a reflink működik).

### 2.4 Közös erőforrások (WT-AC-08) – már most látható ütközések

| Erőforrás | Ütközés | Javaslat |
|---|---|---|
| Vezérlőport | a dokumentáció fix `9876`-ot használ (`docs/control-protocol.md`) | worktree-nként külön port `CFA4_CONTROL_PORT`-tal; a Worktrunk `hash_port` szűrője ezt determinisztikusan adja |
| GPU, CPU, memória | a referenciagép mérési szabálya korlátozott futtatást kér (`docs/development/reference-machine.md`) | teljesítménymérés (`xtask bench-playback`) csak akkor, ha más agent nem fut |
| `.venv` | gyökérben, editable | worktree-nként külön |
| `~/.claude`, `.claude/skills` | a skillek a checkoutból töltődnek | worktree-nként a saját ág skilljei érvényesek, ezt az F3-ban tudatosan ellenőrizni kell |
| PostgreSQL (később) | ADR-0006: saját klaszter | worktree-nként külön adatbázisnév vagy séma, migráció csak a sajátra |
| GitHub | közös remote, közös PR-sor (`coordination.md` §2.6: 20 nyitott PR felett új munka csak kérésre) | a ThinkRail-kiosztás vegye figyelembe |

---

## 3. Biztonsági szabályok – kiegészítés (4. fejezet, WT-AC-10, WT-AC-11)

### 3.1 Tiltandó Worktrunk-parancsok

A „automatikus merge tilos” túl szűk. Javasolt lista agentekre:

- `wt merge` (bármilyen kapcsolóval): helyi integráció a `main`-be, a CFA4 PR-folyamat megkerülése.
- `wt remove`, `wt step prune`: worktree- és ágtörlés. A `wt remove` alapból törli az ágat, ha szerinte „beolvadt” (squash-felismerés heurisztikával); `-D` és `--force` még erősebb.
- `wt step squash`, `wt step rebase`: történet átírása.
- `--yes` bármely parancson, és `wt config approvals add`: hookjóváhagyás megkerülése.

Javasolt felhasználói beállítás: `[remove] delete-branch = false`.

### 3.2 Hiányzó Git-tiltások

A lista kiegészítése: `git push --force` / `--force-with-lease` más ágán, `git branch -D`, `git worktree remove --force`, `git worktree prune`, `git checkout -- .` / `git restore .`, `git stash drop` / `clear`.

### 3.3 Hookok

- **Felhasználói hook** (`~/.config/worktrunk/config.toml`) jóváhagyás nélkül fut: első körben legyen tilos.
- **Projekthook** (`.config/wt.toml`) csak a repóban, PR-ral, review-val kerülhet be; a jóváhagyások helye `~/.config/worktrunk/approvals.toml`, ezt agent nem szerkesztheti.
- A `post-start`, `post-remove` hookok a háttérben futnak; ha ilyen kell, a kimenetük naplózása kötelező.
- Az LLM-alapú commitüzenet (`[commit.generation]`) külső parancsot hív: első körben ne legyen beállítva.
- Agent-futtatásnál a `--no-hooks` legyen az alapértelmezés, amíg a WT-AC-11 nem PASS.

### 3.4 Claude Code plugin

A `worktrunk@worktrunk` plugin harmadik féltől származó kód a Claude Code-ban, és a `WorktreeRemove` hookja `wt remove`-ra köti a Claude worktree-törlését. Javaslat: az F3 a plugin **nélkül** induljon (`wt switch -c <ág>`, majd kézzel `claude`). Ha később kell, előbb a CFA4 meglévő skill- és pluginellenőrzésén menjen át (`docs/development/skillspector.md`).

### 3.5 Kikényszerítés

A szabályok most csak szövegben élnek. Az F5-ben javasolt Claude Code engedélyszabályokkal (deny) is rögzíteni őket. Ez a `.claude/settings.json` módosítása, tehát külön PR és jóváhagyás.

---

## 4. Folyamat- és dokumentumszintű észrevételek

1. **Viszony az AI-ORCHESTRATION tervhez (tulajdonosi pontosítás, 2026-11-05).** Az AI-ORCHESTRATION a CFA4 szerves része, az AI-val automatizált eszköztárakhoz tartozik. A Worktrunk-terv ezért nem külön projekt, hanem a TC-02 „Workspace Coordinator” megvalósítási eszköze. Javasolt elsőbbségi sorrend: `VISION.md`, `AGENTS.md`, `coordination.md` → CFA4-DEV-AI-ORCHESTRATION-001 → CFA4-DEV-WORKTRUNK-001. Nyitott kérdés: az AI-ORCHESTRATION F1–F9 most nincs engedélyezve (#336 F0 nincs elfogadva). A Worktrunk F0 (csak olvasás) ettől függetlenül futhat, az F1-től (telepítés) viszont tisztázni kell, hogy a Worktrunk-terv saját fázisengedélye elég-e, vagy a TC-02-höz tartozó AI-ORCHESTRATION fázis engedélye is kell.
2. **Státusz és verzió.** „JÓVÁHAGYVA” mellett ténybeli hiba van benne (Rust 1.95.0). Javaslat: 1.1-es revízió, és a többi tervhez hasonlóan bekerülés a `docs/development/` alá hash-sel és eredetnyilvántartással.
3. **Integráció lépése.** A 3. fejezet 6. pontja („integrálható a fő fejlesztési ágba”) helyett: „PR nyílik a GitHubon; a beolvasztás a gazda dolga a tulajdonos hívására” (`coordination.md` §2.3).
4. **F2 egyszerűsíthető.** A reflink-mérés helyett a valós kérdés: mennyi idő és hely egy új worktree hideg buildje (`cargo build`, `.venv` felépítése) ext4-en.
5. **F3/F4 csak a gépen futhat**, a felhős klónban nem érvényes (más gép, más fájlrendszer, más Claude Code környezet).
6. **Új elfogadási kritériumok:** WT-AC-13 lemezhely-költség worktree-nként; WT-AC-14 alapvonal-összevetés (Worktrunk vs. `git worktree` + Claude natív worktree); WT-AC-15 harmadik féltől származó plugin/hook ellenőrzése.
7. **Visszaállítási terv konkrétan:** mit kell visszaállítani a `wt` után: shell-integrációs sor (`wt config shell install` a `~/.bashrc`-be ír), `~/.config/worktrunk/` (config, approvals), Claude-plugin (`wt config plugins claude uninstall`), az állapotjelölők (`wt config state marker clear`). A worktree-k maguk sima Git-worktree-k, a Worktrunk eltávolítása után is kezelhetők.
8. **Megszakadt munkamenet (WT-AC-09):** a plugin aktivitásjelölője beragadhat, ha a folyamat megszakad. Ez a helyreállítási tesztben külön eset.

---

## 5. F0 – mi ellenőrizhető már, mi csak a gépen

| # | F0-pont | Felhős klónból | Teendő a gépen |
|---|---|---|---|
| 1 | Repo gyökér | – | **[GÉPEN]** `git rev-parse --show-toplevel` |
| 2 | Git verzió | – | **[GÉPEN]** `git --version` (Worktrunk Git-minimuma F1-ben) |
| 3 | Ág és commit | `origin/main` = `10fb82c` | **[GÉPEN]** `git status -sb`, `git log -1` |
| 4 | Working tree állapota | – | **[GÉPEN]** `git status --porcelain=v2` |
| 5 | Meglévő worktree-k | – (a klónban csak egy) | **[GÉPEN]** `git worktree list --porcelain`, `ls .claude/worktrees` |
| 6 | Rust/Cargo | rögzítve 1.97.1 / MSRV 1.97 | **[GÉPEN]** `rustup show`, `cargo -V`, telepített toolchainek |
| 7 | Cargo workspace | 1 db, 63 crate + 2 app + xtask | – |
| 8 | Python | `pyproject.toml`, `.venv` a gyökérben, hash-elt requirements | **[GÉPEN]** létező `.venv`, `python3 -V` |
| 9–10 | npm / yarn | nincs | **[GÉPEN]** `npm -v`, `yarn -v` csak tájékoztatásul |
| 11 | Qt6 / C++ | PySide6; C++ build nincs | **[GÉPEN]** telepített PySide6-verzió |
| 12 | Hookok, automatizmusok | nincs `core.hooksPath`, `.githooks`, husky, pre-commit; `.claude/settings.json` csak `model: opusplan`; 2 subagent, 2 skill, 11 CI workflow | **[GÉPEN]** `.git/hooks/` (nem `.sample`), `~/.claude/settings.json`, globális `core.hooksPath` |
| 13 | Worktrunk-konfig | nincs `.config/wt.toml` | **[GÉPEN]** `which wt`, `~/.config/worktrunk/`, shell-rc sorok |
| 14 | Közös erőforrások | lásd 2.4 | **[GÉPEN]** szabad hely, `target/` mérete, futó szolgáltatások portjai (`ss -ltn`) |

---

## 6. Javasolt végrehajtási sorrend

1. **Tulajdonosi döntések** (lent), majd a terv 1.1-es revíziója.
2. **F0 a gépen**, csak olvasással, az 5. fejezet táblázata szerint. Kimenet: jelentés a `docs/audit/` alá, PR-ban.
3. **F1** a kiválasztott telepítési úttal (A/B/C), a Git-minimum, a bináris ellenőrzőösszege és aláírása, és az alapvonal-összevetés.
4. **F2** hideg build idő- és helyköltségével ext4-en, `copy-ignored` nélkül.
5. **F3–F4** plugin nélkül, `--no-hooks`-szal, két worktree-vel, külön vezérlőporttal, benchmark nélkül.
6. **F5**: engedélyszabályok és esetleges projekthook csak PR-ral.

### Döntést igénylő kérdések

- **D1:** Telepítési út: A) előre fordított 0.81.0 bináris (javasolt), B) 0.80.0 forrásból a mostani toolchainnel, C) külön 1.98-as toolchain.
- **D2:** ~~Önálló projekt vagy TC-02?~~ Eldöntve 2026-11-05: az AI-ORCHESTRATION része (TC-02). Új kérdés: a Worktrunk F1-hez elég a saját fázisengedély, vagy az AI-ORCHESTRATION megfelelő fázisának engedélye is kell?
- **D3:** `wt merge`, `wt remove`, `wt step prune/squash/rebase` agenteknek teljes tiltás? (javasolt: igen)
- **D4:** Claude Code plugin az első körben? (javasolt: nem)
- **D5:** Külön XFS/btrfs kötet a worktree-knek, ha az ext4-es teljes másolás vagy a hely kevés?
