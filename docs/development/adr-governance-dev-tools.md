# ADR Governance fejlesztői eszközök (F5)

Az eszközök a `cfa4-adr` offline validátort hívják. Nincs UI, nincs DB-hozzáférés és nincs jóváhagyási művelet.

## Hol van a regiszter

- Kanonikus regiszter: `CFA4-Plans/docs/architecture/decisions/` (R1.14e, B2 döntés).
- Régi ADR-könyvtárak (`CFA4-AI_modules/docs/adr`, `CFA4-editor/docs/adr`, `CFA4-sdk/docs/cfa4/adr`) befagyottak.

## Pre-commit hook

A hook a staged ADR-fájlokat ellenőrzi a validátorral.

```bash
git config core.hooksPath .githooks
```

Csak a `docs/architecture/decisions/` alatti staged Markdown-fájlok futnak.

## Kézi ellenőrzés

```bash
# alapértelmezett: a CFA4-Plans központi regisztere
scripts/adr-check.sh

# megadott fájlok
scripts/adr-check.sh path/to/CFA4-ADR-000001-*.md
```

A `cfa4-adr` bináris keresési rendje: `CFA4_ADR_BIN`, majd `../AI_modules/target/debug/cfa4-adr` a repóhoz képest, majd `/home/horvathi/GIT/CFA4-AI_modules/target/debug/cfa4-adr`. Ha nincs meg:

```bash
cd CFA4-AI_modules && cargo build -p cfa4-adr
```

Kilépési kód: `0` = PASS/WARNING, `1` = BLOCKER (a validáció megáll). A kimenet JSON.

## VS Code feladat

`.vscode/tasks.json`: „CFA4: ADR check” (`scripts/adr-check.sh`).

## CI-minta

A `.github/workflows/cfa4-adr-check.yml` csak akkor fut, ha a PR `docs/architecture/decisions/` alatti fájlt módosít. A központi regiszter a `CFA4-Plans`-ban él, ezért a mintát ott kell használni, ahol a regiszter elérhető a CI-ben.
