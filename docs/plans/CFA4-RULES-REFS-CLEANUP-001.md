# CFA4-RULES-REFS-CLEANUP-001 – régi szabály-hivatkozások rendbetétele (terv, jóváhagyásra)

**Állapot:** jóváhagyásra vár (R1.2a: a terv kérése nem jóváhagyás; csak a kifejezett „jóváhagyva” / „mehet”).
**R1.14a:** ez a fájl jóváhagyásig csak Markdown-fájl, PR-ban és a tárolóban nem szerepel; jóváhagyás után változatlanul kerül a `docs/plans/` alá.
**Tároló:** `ubuntuokos/CFA4-editor`, `main` @ `8aaf8bb8` · **Munkamenet:** https://claude.ai/code/session_01NntqCJcggTkpgNhrx9nRvz

## Háttér

A CFA4-AGENT-RULES-001 (6. lépés) szerint az `AGENTS.md §…` / „CFA4 section” hivatkozásokat a szabály új helyére kell írni. Az olvasásos összevetés három maradványt talált. Az `AGENTS.md` ma 100 soros mag, a részletek a `docs/rules/` alatt vannak (`never-crash.md` = régi §0, `assets.md` = régi §1–§2, `platform.md` = CFA4-szakasz).

## Hatókör (3 tétel)

### 1. Két élő hivatkozás átírása (kód/README)
| Fájl:sor | Most | Új |
|---|---|---|
| `crates/dsd/README.md:11` | `(AGENTS.md §2)` | `(docs/rules/assets.md §2)` – a clean-room szakasz a `assets.md` 31. sorában kezdődik |
| `python/cfa4_devtools/skillqa/intake.py:4` | `Rules (AGENTS.md section 0)` | `Rules (docs/rules/never-crash.md §0)` |

Csak a zárójeles hivatkozás szövege változik, a szabály tartalma nem. Ellenőrzés: a `skillqa` intake-teszt (`python/tests/test_skillqa_intake.py`) nem ellenőriz docstring-szöveget (a végrehajtásnál megerősítendő), `ruff check python`, a sorhossz ≤120.

### 2. `docs/rules/platform.md:10`
Most (10–12. sor): „This CFA4-specific section takes priority over inherited upstream platform and frontend instructions below. Existing engine safety, clean-room codec implementation, open-asset attribution and original copyright/licence requirements remain in force.”
Javaslat: a terv 3. lépésének elve (nincs korábbi állapotra utaló megfogalmazás) szerint:
„This section is binding. Engine safety, clean-room codec implementation, open-asset attribution and original copyright/licence requirements remain in force.”
A szabály tartalma nem változik (a CFA4-szabály elsőbbsége az `AGENTS.md` döntőbíró-sora szerint is marad). **Döntés a tulajdonosnak:** (a) az átírás, vagy (b) a sor marad, mert a „takes priority over inherited” az upstream-kódra vonatkozó, ma is érvényes elsőbbség. Javaslatom: (a).
Megjegyzés: `docs/rules/assets.md:21` („inherited upstream assets keep MIT OR Apache-2.0”) tartalmi szabály, nem korábbi állapotra utal, ezért nem érintjük.

### 3. `docs/plans/` alatti öt jóváhagyott terv
Javaslat: **nem nyúlunk hozzájuk (alapértelmezés).** Indok: R1.14a szerint a jóváhagyott terv változatlan tartalommal kerül a `docs/plans/` alá; a régi hivatkozás az akkori szabályszámozás pontos, történeti idézete. A szabályok maguk (§0, §1, §2) tartalmilag ma is megvannak a `docs/rules/` alatt. Ha a tulajdonos mégis kéri, külön jóváhagyás kell, és a csere a jelölt `rewrite_refs.py` logikával, soronként a lenti táblával történne:
| Fájl:sor | Hivatkozás | Átírás esetén |
|---|---|---|
| `CFA4-ST2098-IAB-2026-11-29.md:44` | `AGENTS.md §2` | `docs/rules/assets.md §2` |
| `CFA4-OPENUSD-3D-001-1.1.md:92` | `AGENTS.md` §0.8 | `docs/rules/never-crash.md` §0.8 |
| `CFA4-SETTINGS-HW-006.md:61` | `AGENTS.md §0` | `docs/rules/never-crash.md §0` |
| `CFA4-LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md:198` | `AGENTS.md §0` | `docs/rules/never-crash.md §0` |
| `CFA4-LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md:328` | `AGENTS.md §2` | `docs/rules/assets.md §2` |
| `CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md:22` | `AGENTS.md` §0 | `docs/rules/never-crash.md` §0 |
| `CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md:67` | `AGENTS.md` §0 | `docs/rules/never-crash.md` §0 |
| `CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md:105` | `AGENTS.md` §0.4 és §1 | `never-crash.md` §0.4, `assets.md` §1 |

## Végrehajtás (jóváhagyás után)
1. Friss `main`-ből új ág, egy téma (R1.5, R1.6); az ág neve `claude/rules-refs-cleanup-001`.
2. Az 1. és 2. tétel szerinti három sor átírása (a 3. tétel csak külön jóváhagyással).
3. Kapuk: `ruff check python`, `cargo fmt --check` (a README-hez nem kell fordítás), `.venv/bin/python -m pytest -q python/tests/test_skillqa_intake.py`; a terv `grep` ellenőrzése: a napló és a jóváhagyott `docs/plans/` tervek kivételével nincs `AGENTS.md §…` találat.
4. Egy commit (`RULES-REFS-001: régi AGENTS.md § hivatkozások rendbetétele`), Claude-Session sor; PR leírásában `Munkamenet:` sor, a terv a `docs/plans/CFA4-RULES-REFS-CLEANUP-001.md` alatt változatlanul.
5. CodeRabbit: kell (a `docs/rules/platform.md` szabályfájl, coordination §2.9). „Ready for review”, majd „Gazda: …” issue a beolvasztandó PR-ral; a beolvasztást a gazda végzi (R1.7).

## Elfogadási feltételek
- [ ] `crates/dsd/README.md:11` és `intake.py:4` az új helyre mutat.
- [ ] `platform.md:10–12` nem utal „inherited” állapotra (ha az (a) opció).
- [ ] A `docs/plans/` jóváhagyott tervei változatlanok (hacsak a tulajdonos másként nem dönt).
- [ ] Zöld kapuk és CodeRabbit; a gazda beolvasztotta.

## Pontos fájl- és sorlista
Módosul (jóváhagyás után): `crates/dsd/README.md:11`; `python/cfa4_devtools/skillqa/intake.py:4`; `docs/rules/platform.md:10–12`; `docs/plans/CFA4-RULES-REFS-CLEANUP-001.md` (új, ez a terv).
Nem módosul (alapértelmezés): `docs/plans/CFA4-ST2098-IAB-2026-11-29.md:44`; `…OPENUSD-3D-001-1.1.md:92`; `…SETTINGS-HW-006.md:61`; `…LOSSLESS-MEDIA-TOOLS-001-F0-jelentes.md:198,328`; `…PIXAR-DONOR-001-EGYESITETT-1.1.md:22,67,105`.

## Jóváhagyást vár
1. A terv egésze („jóváhagyva” / „mehet”).
2. A 2. tétel (a) vagy (b) opciója.
3. A 3. tétel: marad az alapértelmezés (nem nyúlunk), vagy átírjuk.
