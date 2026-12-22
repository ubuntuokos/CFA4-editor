# Tulajdonosi kivételek a kötelező ellenőrzések alól

Ezeket a kivételeket a tulajdonos (Horváth István) adhatja írásban, lejárati idővel; a szabály a
[`docs/coordination.md`](coordination.md) §2.15-ben van. A fejlesztő vagy a gazda (agent) nem adhat
magának kivételt. A lejárt kivétel nem érvényes: az ellenőrzés utána újra piros lesz.

**Gépileg ma csak a `cfa4-plan-index` ellenőrzés olvassa** (`scripts/ci/check_plan_index.py`). A
többi ellenőrzés (például a `cargo-check`) nem olvassa a fájlt: azok a CI-ben továbbra is pirosak
lehetnek. Az ilyen kivételt a gazda **beolvasztás előtt kézzel alkalmazza**: megnézi, hogy a
kivétel ehhez a PR-hoz és ehhez az ellenőrzéshez szól, érvényes és nem járt le; ha igen, az
ellenőrzés a §2.15 szerint zöldnek számít, és a gazda ezt a beolvasztás jelentésében rögzíti. Ha a
kivétel lejárt, a korábban zöld eredmény nem számít: az ellenőrzést újra kell futtatni.

A `check_plan_index.py` a nyilvántartást a báziscommitból olvassa (`--base`, `git show
<bázis>:docs/coordination-exceptions.md`), nem a PR saját fájljából: a PR-ban felvett kivétel nem
érvényesül, ezért a kivételt előbb a `main`-be kell beolvasztani. `--base` nélküli helyi futás nem
alkalmaz kivételt.

A `## Kivételek` szakasz után minden sor egy kivétel, négy mezővel, `|`-vel elválasztva:

`- <cél> | <indoklás> | <a tulajdonos szavának helye és ideje> | <lejárat>`

- `<cél>`: `#<PR-szám>` (a PR minden ellenőrzésére), `<ellenőrzés neve>` (pl. `cfa4-plan-index`
  vagy `cargo-check`), vagy `#<PR-szám>/<ellenőrzés neve>`.
- `<lejárat>`: `ÉÉÉÉ-HH-NN ÓÓ:PP`, Europe/Budapest idő szerint. Ettől az időponttól a kivétel lejár.
  A `check_plan_index.py` a lejáratot és az aktuális időt UTC-ben hasonlítja össze. Ha az óraátállítás
  miatt a helyi időpont kétszer fordul elő, a lejárat az első előfordulás (nyári idő szerint).

## Kivételek
