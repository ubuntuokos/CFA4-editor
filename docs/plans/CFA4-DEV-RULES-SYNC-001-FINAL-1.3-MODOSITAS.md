# CFA4-DEV-RULES-SYNC-001 FINAL 1.3: 3. módosítás ([CI]-jelölések a 4 kisebb repóban)

**Állapot:** FINAL 1.3, jóváhagyta István, 2026-12-08 20:20 UTC („Jóváhagyva, javaslat szerint”).
**Alap:** [CFA4-DEV-RULES-SYNC-001 FINAL 1.2](CFA4-DEV-RULES-SYNC-001-FINAL-1.2-MODOSITAS.md), jóváhagyva 2026-12-08 17:05 UTC.
Forrás: CodeRabbit, CFA4-sdk #23, 4845165145 (Minor), és ugyanez a hiba a CFA--ffmpeg, CFA4-Codecs, CFA4-private repóban.

## Probléma

A mag néhány sora **[CI]** jelölésű, de az ellenőrzés csak a CFA4-editorban és a CFA4-AI_modulesban létezik.
A 2. módosítás ezt az R1.8/R1.9/R1.16-ra már rendezte; ugyanez a helyzet az alábbiakkal:

| Szabály | [CI]-állítás | sdk | ffmpeg / Codecs / private |
|---|---|---|---|
| R2.2 | clippy a „tiszta” crate-ekben | **van** (workspace lints: `unwrap_used` stb. deny) | nincs (nincs Rust-projekt) |
| R2.3 | `unsafe_code = "forbid"` | **van** | nincs |
| R3.3 | `cargo deny check licenses` | **van** | nincs |
| R3.5 | `test_independence.py` | nincs | nincs |
| R4.2 | `cargo xtask assets` | nincs | nincs |
| R5.9 | `cargo xtask layers` | nincs | nincs |

## Javaslat (ajánlott)

A mag **nem változik** (hash marad: 91c28c74…). Csak a repó-specifikus szakaszba kerül egy-egy sor (R0.7):

- **CFA4-sdk:** `- **R3.5, R4.2, R5.9:** a `test_independence.py`, a `cargo xtask assets` és a `cargo xtask layers` csak a CFA4-editorban és a CFA4-AI_modulesban fut; itt ezek a szabályok kézik. [kézi]`
- **CFA--ffmpeg, CFA4-Codecs, CFA4-private:** `- **R2.2, R2.3, R3.3, R3.5, R4.2, R5.9:** az ezekhez írt CI-ellenőrzések (clippy, `unsafe_code`, `cargo deny`, `test_independence.py`, `cargo xtask assets`/`layers`) csak Rust/Python-projektben futnak, ilyen itt nincs; a szabályok kézik. [kézi]`

Jóváhagyás után: a sor bekerül a 4 PR-ba, a terv `docs/plans/CFA4-DEV-RULES-SYNC-001-FINAL-1.3-MODOSITAS.md`-ként az editor #422-be, naplósor a FINAL-1.0-ba, és a #423 frissül.

## Elfogadási feltételek (az M2.1, M2.2 és e módosítás sorai)

A CodeRabbit (editor #422, 4845208380) jelezte, hogy a jóváhagyott FINAL 1.2-ben az M2.1-hez és M2.2-höz nincs elfogadási feltétel. A jóváhagyott szöveget nem írom át (R1.14a), ezért a feltételek itt, a FINAL 1.3 részeként kerülnek be:

- **M2.1:** mind a 6 repóban az `AGENTS.md` R0.7-sora az új jelölést hordozza, és `bash scripts/rules/check-agents-core.sh` zöld (a hash egyezik a `docs/rules/agents-core.sha256`-tal).
- **M2.2:** az sdk, CFA--ffmpeg, Codecs és private `AGENTS.md`-jének repó-szakaszában szerepel az R1.8/R1.9/R1.16-sor, a mag hash-e változatlan.
- **E módosítás:** a fenti két sor a 4 repó repó-szakaszában szerepel, és a 4 repó `agents-core` CI-ja zöld.

## Alternatíva

Az ellenőrzések bevezetése a 4 repóban (például `test_independence.py` átvétele). Ez új CI-munka, külön terv kellene; nem ajánlom most, mert ezekben a repókban nincs mit ellenőrizni.

## Közben javítva (kód, a jóváhagyott terven belül)

- `agents_core.py`: a címes Markdown-linkek (`[x](docs/y.md "T")`) is átíródnak (Codecs #1 4845148601, sdk #23 4845165159).
- `branch_ownership.py` (editor #422, AI_modules #119): az `Átadva:`/gazda-sorokat visszalépő regex helyett sztringműveletek dolgozzák fel, sorhossz-korláttal (ReDoS, 4845203034, 4845208400); a külső tulajdonosnév tartalmazhat vesszőt (4845203018); a coordination §2.13 vessző-szövege pontosítva (4845202986).
- `agents_core.py sync`: nem írja felül a marker nélküli, helyben módosított `AGENTS.md`-t (sdk #23 4845165166, Major).
