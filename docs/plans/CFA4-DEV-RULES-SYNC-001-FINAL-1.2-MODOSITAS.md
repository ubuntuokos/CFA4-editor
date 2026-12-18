# CFA4-DEV-RULES-SYNC-001 FINAL 1.2: 2. módosítás ([CI]-jelölések)

**Állapot:** FINAL 1.2, jóváhagyta István, 2026-12-08 17:05 UTC („Jóváhagyva, javaslatok szerint”: M2.1 és M2.2; „jóváhagyom és véglegesítsd”).
**Alap:** [CFA4-DEV-RULES-SYNC-001 FINAL 1.1](CFA4-DEV-RULES-SYNC-001-FINAL-1.1-MODOSITAS.md), jóváhagyva 2026-12-08 16:34 UTC.
Ok: a CodeRabbit a Codecs #1-en két pontatlan **[CI]** jelölést talált. A szövegük jóváhagyott, ezért csak tulajdonosi döntéssel javítható (R0.7, R1.2).

## M2.1 – R0.7 jelölése (mag, mind a 6 repóba szinkronizálva)

A jelenlegi `[CI: agents-core, a szakasz nem számít bele a mag hash-ébe]` azt sugallja, hogy a gép ellenőrzi a szakasz jóváhagyását. Ezt nem ellenőrzi: az `agents-core` csak a mag hash-ét nézi.

Új jelölés:
`[kézi; CI: az agents-core csak a mag hash-ét ellenőrzi, a szakaszt és a jóváhagyását nem]`

A mag hash-e emiatt megváltozik; a CFA4-editorban frissül, majd `agents_core.py sync` a többi 5 repóba.

## M2.2 – R1.8, R1.9, R1.16 a `cfa4-branch-ownership` nélküli repókban

A `cfa4-branch-ownership` workflow csak a CFA4-editorban és a CFA4-AI_modulesban van. A CFA4-sdk, CFA--ffmpeg, CFA4-Codecs és CFA4-private repóban a három szabály **[CI]** jelölése nem igaz.

Új sor e 4 repó „Repó-specifikus kiegészítés” szakaszában (az R5.12-sor mintájára):
`- **R1.8, R1.9, R1.16:** a cfa4-branch-ownership ellenőrzés csak a CFA4-editorban és a CFA4-AI_modulesban fut; itt ezek a szabályok kézik. [kézi]`

## Ajánlás

Mindkettő elfogadása. Mindkettő csak jelölést pontosít, és egyik szabály tartalmát sem változtatja meg. Utána a 6 PR Ready for review, és a gazda-issue (#423) frissül.

## Már javítva, jóváhagyás nélkül (kód, a terven belül)

- `agents_core.py` sync: a `./` link-írásmód megmarad, így a hash egyezik (mind a 6 repó, regressziós teszttel).
- `branch_ownership.py`: a `Gazda visszaadta:` sor külső tulajdonost is visszaállít, és a `session_`-t tartalmazó külső név külső marad (editor, AI_modules, regressziós tesztekkel).
- `agents_core.py` sync: a forrást előbb normalizálja, így szinkronizált forrásból is relatív link lesz, ahol a célfájl megvan (mind a 6 repó, teszttel; a hash nem változik).
- `branch_ownership.py`: a külső azonosító csak szóköz/elválasztó szerint normalizálódik (`Codex – Ann A` ≠ `Codex – Anna`); az `Átadva:` és `Gazda átvette:` sor is elfogad `<eszköz> – <név>` tulajdonost, vesszővel lezárva (az R1.9-ben jóváhagyott érték, új sorforma nélkül). A coordination §2.13 egy mondattal leírja (editor, AI_modules, tesztekkel).
- CFA4-AI_modules coordination §3b: új commit után a `cfa4-full-validation` címkét újra fel kell tenni.
