# Tulajdonosi kivételek a kötelező ellenőrzések alól

Ezeket a kivételeket a tulajdonos (Horváth István) adhatja írásban, lejárati idővel; a szabály a
[`docs/coordination.md`](coordination.md) §2.15-ben van. A fejlesztő vagy a gazda (agent) nem adhat
magának kivételt. A lejárt kivétel nem érvényes: az ellenőrzés utána újra piros lesz. A kivételt a
`cfa4-plan-index` ellenőrzés (`scripts/ci/check_plan_index.py`) olvassa.

A `## Kivételek` szakasz után minden sor egy kivétel, négy mezővel, `|`-vel elválasztva:

`- <cél> | <indoklás> | <a tulajdonos szavának helye és ideje> | <lejárat>`

- `<cél>`: `#<PR-szám>` (a PR minden ellenőrzésére), `<ellenőrzés neve>` (pl. `cfa4-plan-index`
  vagy `cargo-check`), vagy `#<PR-szám>/<ellenőrzés neve>`.
- `<lejárat>`: `ÉÉÉÉ-HH-NN ÓÓ:PP`, Europe/Budapest idő szerint. Ettől az időponttól a kivétel lejár.

## Kivételek
