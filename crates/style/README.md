# cfa4-style

Style packages (layer L2), phase F6c of `CFA4-FINAL-PLAN` (decisions W-5, D-23). Pure logic: no UI, no
database, no donor code. Rust only, `unsafe` forbidden, no `unwrap`/`expect`/`panic!` outside tests.
The format is CFA4's own; compatibility with another tool is not a goal.

A **style** is a folder named by its id (lower-case letters, digits, `-`, `_`):

```
quiet-documentary/
  STYLE.md          required
  …                 any other files that belong to the style (at most 64 files, 4 MiB, 2 levels)
```

`STYLE.md` is a header between two `---` lines, then prose. The header is a small subset of YAML:

```
---
name: Quiet documentary
summary: Slow, low-contrast cutting.
license: LicenseRef-CFA4-Own      # must be on the open list (as for recipes)
roles:
  - interview
motifs:
  - one gentle push-in per scene
tokens:
  transition-dip-fade.fade: 0.5   # <recipe-id>.<parameter>: number | true/false | text
---
Prose: a description of a taste. It is never copied into a project as a template.
```

* **Identity.** One SHA-256 over every file of the folder (path and content, in path order). A changed
  file is another style.
* **TASTE.md.** The project's file: `extends: <style-id>@<64 hex>` and its own `tokens` (they win over the
  style's). If the style on disk has another hash the project follows no style (`status: changed`).
* **Reading never fails.** A bad field is left out and listed as a diagnostic with its line. Only a folder
  that cannot be trusted is refused: a symbolic link, no `STYLE.md`, a file over 256 KiB, too many files.
* **Tokens only set parameters that exist.** The engine (`crates/engine/src/styles.rs`) applies a token to a
  recipe only when the recipe has that parameter and the value is inside its range; otherwise the token is
  dropped with a note. An explicit parameter always wins over a style.
* **The application only reads.** Nothing here writes a file.

## Registered open items (F6c)

| Item | Status | Reason |
|---|---|---|
| The ShotCraft style catalogue (209 styles) | not built | the donor numbers are "nem igazolt" (F0 report 3) and the donor repository is not available; the three styles in `styles/` are own work. More styles are added by writing packages, no code change |
| G-10: a style description extracted from a reference | open, waits for the reference analysis (G-1, a later phase) | it needs the analysis of a reference video, which does not exist yet |
| A Styles panel in the Qt6 GUI | partly done | done: the Recipes panel has a style row (open a styles folder, choose a style, its summary and roles; Apply sends `style: id@hash`). Done: the chosen style's tokens, prose and header diagnostics are shown under the style row (`style.get`, read-only). Open: a TASTE.md view (`style.resolveTaste`; it needs the project folder's `TASTE.md`, which the panel does not know yet) |
| `style` parameter of `recipe.applyTransition` | done | works as in `recipe.apply`; `replace` was added with it |
| The style's effect on the audit table (W-3: a style may only tighten) | open | the audit table belongs to F8/F13 |
| `restyle` and layers born in a style (W-5) | open | needs the layer model of a later phase |
| Fonts in a style | by design | a style names no font file and packs none (R4.5); typography styles wait for F6b |
