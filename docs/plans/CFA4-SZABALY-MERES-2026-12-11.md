# CFA4 szabályfájlok – mérés és döntési pontok

**Forrás:** `ubuntuokos/CFA4-editor`, `main` @ 8a8d5a2 (2026-12-11 20:27)
**Mérési időszak:** 2026-11-11 – 2026-12-11, 1657 commit (merge nélkül)
**Állapot:** csak javaslat, nincs végrehajtva semmi

## 1. Milyen gyakran érinti a munka az egyes szabályterületeket

| Terület (szabály) | Commit | Arány |
|---|---:|---:|
| Rust kód (`crates/`, `xtask/`) – soha ne omoljon össze (R2) | 775 | 46,8% |
| Tervek (`docs/plans`) | 416 | 25,1% |
| Python/Qt (`python/`) | 228 | 13,8% |
| Licenc (`deny.toml`, `docs/licensing.md`, `vendor/`) – R3 | 101 | 6,1% |
| CI workflow (`.github/`) | 42 | 2,5% |
| Szabályfájlok (AGENTS, CLAUDE, `docs/rules`, coordination) | 38 | 2,3% |
| `crates/platform` (unsafe-kivétel) | 19 | 1,1% |
| FFmpeg build/verzió – R5.11 | 11 | 0,7% |
| Assetek (R4) | 9 | 0,5% |
| Betűkészletek | 5 | 0,3% |
| GStreamer | 2 | 0,1% |
| Közreműködői nevek (R7) | 1 | 0,1% |

## 2. Mit mutat a mérés

- **A ritka területek szabályai már most is rövidek a magban:** az assetek (R4) kb. 0,9 KB, a közreműködők (R7) 0,2 KB. Kiszervezésük alig spórolna.
- **Ezeket nem is érdemes kiszervezni**, mert tiltások („soha Adobe-asset”, „másét soha”). Az ügynök nem tudja előre, hogy szüksége lesz rájuk; épp akkor kell ismernie őket, amikor megszegné.
- **Az állandóan betöltött szöveg:** `AGENTS.md` 12,8 KB + `CLAUDE.md` 12,1 KB = **24,8 KB** (kb. 6–7 ezer token munkamenetenként).
- **A valódi megtakarítás a `CLAUDE.md`-ben van**, nem a ritka szabályokban:

| `CLAUDE.md` rész | Méret | Megjegyzés |
|---|---:|---|
| „AI Agent Fejlesztési Szabályok” (2026-11-12, fe08cf78) | ~3,4 KB | Részben ismétli az `AGENTS.md`-t, és **ellentmond az R6.1-nek** (lásd 3. pont) |
| „Non-negotiables” | ~5,2 KB | Több sora az R5.9/R5.10 (rétegezés, Tick, chrono) ismétlése |
| „Running and looking at the app” | ~1,2 KB | Csak UI-munkánál kell (a commitok ~14%-a) |

## 3. Ellentmondás a mostani szabályokban

Az ellenőrzési parancsok két helyen eltérően szerepelnek:

| | R6.1 és „Quality gates” | „Kötelező Önellenőrzési Protokoll” |
|---|---|---|
| Clippy | `cargo xtask ci` (`--exclude cfa4-ui --release`) | `cargo clippy --workspace --all-targets` (cfa4-ui-val, debugban) |
| Tesztek | `cargo test --workspace --exclude cfa4-ui --release` | nincs |
| Licenc | CI-ben | `cargo deny check` (teljes) |
| Python | `ruff`, `mypy`, `pytest` | csak `test_independence.py` + `cfa4-doctor --strict` |

Egy ügynök így vagy kétszer fordít (más kapcsolókkal, ami teljes újrafordítás), vagy rosszat választ. Ez közvetlenül fogyasztja a limitet.

## 4. Döntési pontok

- **D1 – A „Kötelező Önellenőrzési Protokoll” sorsa.** Ezt te írtad be 11-12-én.
  - *Javaslat:* a parancslista egyetlen helyen legyen (R6.1 + „Quality gates”); a protokoll ennyi marad: „Kész jelentés előtt futtasd az R6.1 kapuit, és javíts minden hibát, figyelmeztetést és `deprecated` jelzést.” A Qt5/PyQt-tiltólista és a `.venv` szabály átkerül a magba (R5.7 mellé).
- **D2 – A „Non-negotiables” ismétlései.** *Javaslat:* ami az `AGENTS.md`-ben szabályként szerepel (rétegezés, Tick, chrono), az a `CLAUDE.md`-ben csak hivatkozás; a gyakorlati parancsok maradnak.
- **D3 – „Running and looking at the app”.** *Javaslat:* átkerül a `docs/qt-gui.md`-be; a `CLAUDE.md`-ben egy sor marad: „UI-munkánál olvasd el.”
- **D4 – A ritka szabályok (R4, R7).** *Javaslat:* maradnak a magban, a mérés szerint nem érdemes kiszervezni őket.

**Becsült hatás D1–D3 elfogadása esetén:** a `CLAUDE.md` kb. 12 KB-ról 6–7 KB-ra csökken (munkamenetenként kb. 1300–1500 token), és megszűnik a dupla fordítás oka.
