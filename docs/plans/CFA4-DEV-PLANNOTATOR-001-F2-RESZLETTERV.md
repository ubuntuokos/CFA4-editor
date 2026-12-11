# CFA4-DEV-PLANNOTATOR-001 – PLR-F2 részletes terv (Annotation & Versioning)

**Állapot:** JÓVÁHAGYVA (v1.0, István, 2026-12-06; minden javaslat elfogadva, a döntések a 6. fejezetben). Kód nincs, ág nincs, PR nincs: az F2 indítása külön döntés (Q-F2-7). A terv md-fájl; a `docs/plans/` mappába az F2 első PR-jával kerül, változatlanul.
**Alap:** a jóváhagyott F0 terv FINAL 1.0 (7., 10. fejezet, F2), [ADR 0017](../adr/ADR-0017-human-only-parancsok.md), az F1 jelentés. Az F2 az F1-re épül, ezért **a [#20](https://github.com/ubuntuokos/CFA4-editor/pull/20) beolvasztása után, friss `main`-ből** indul (R1.5), és csak az „indulhat az F2” döntés után.
**Jelölések:** **[Javaslat]** tervezői javaslat; **[Not Provided]** nincs adat, nem találtam ki semmit.

## 1. Cél és határ

Az F2 teszi lehetővé, hogy a felhasználó a terv konkrét szövegéhez **annotációt** fűzzön, hogy egy terv **új verziót** kapjon (az előzőt érintetlenül hagyva), és hogy két verzió **különbsége** látszódjon, az annotációk pedig új verzióban is a helyükre kerüljenek vagy jelezzék, hogy nem.

**Nem része (F3–F5):** döntések, jóváhagyás, challenge, `human_only` parancsok (F3); a feedback-csomag és az Inbox (F4); a Scope Guard találatai (F5). Az F2 diffje a Scope Guardnak ad majd bemenetet (SG-15), de szabályt nem futtat.

## 2. Munkacsomagok

| WP | Tartalom | Kimenet |
|---|---|---|
| WP1 | **Kanonikus szöveg és horgony** a `cfa4-plan-review` crate-ben: szakaszonkénti kanonikus szöveg, Unicode-kezelés, horgonyképzés (7. fejezet), határeset-készlet | `anchor` modul; PLR-T03 |
| WP2 | **Újrahorgonyozás**: egy meglévő annotáció eredménye új verzióban (`carried` / `needs_reanchor` / `orphaned`, jelölt-lista), soha nem automatikus fuzzy áthelyezés | `reanchor` modul; PLR-T07 |
| WP3 | **Diff**: szakaszszintű és blokkszintű különbség, valamint a szerkezeti mezők (cél, hatókör, kizárások, függőségek, kockázatok, átvételi feltételek) diffje | `diff` modul; PLR-T08, T09 |
| WP4 | **`plan` séma v2** migráció: annotációk, revíziók, események, linkek; immutable triggerek, szűkített jogok | v2 lépés a `cfa4-store`-ban; trigger-/szerepteszt |
| WP5 | **Motorparancsok és adapterek**: `plan.annotation.*`, `plan.revise`, `plan.diff`, `plan.versions`; MCP `plan_revise`; `cfa4-cli plan revise` | JSON-metódusok a `plan_api`-ban |
| WP6 | **Qt**: inline annotáció (kijelölés → új annotáció), annotációlista, Compare Versions nézet, megjegyzés- és agent-válasz-előzmény | panel-bővítés; PLR-T04 |
| WP7 | **Kapu**: PLR-T03…T09, AC-03, AC-05, AC-06, fuzz-célok, `cargo xtask ci`, jelentés | F2 jelentés, piszkozat PR |

## 3. Tervezési döntések (a részletek, amelyeket az F0 terv nyitva hagyott)

### 3.1 Kanonikus szöveg és Unicode [Javaslat]
- Az F1 blokkmodellje adja a szakasz kanonikus szövegét (blokkok szövege `\n`-nel összefűzve). Az **offsetek Unicode skalárértékben** vannak (nem bájtban, nem UTF-16-ban), így a Rust és a Qt azonos helyet jelöl.
- **Összehasonlításhoz (újrahorgonyozás, diff) NFC-normalizált** másolatot használunk; a tárolt `anchor_exact` az **eredeti** (nem normalizált) szöveg, mellette a `text_hash` az NFC-alakból készül. Ok: ugyanaz a szöveg különböző bevitelű ékezetekkel (összetett és bontott alak) ugyanaz a horgony; a megjelenített idézet viszont változatlan.
- A normalizáláshoz a `unicode-normalization` crate (MIT/Apache-2.0) kell: új függőség, `cargo deny` ellenőrzi **[Javaslat]**.
- A teljes Unicode-szegmentálás (grapheme) **nem része**; egy kijelölés a szkalárértékek határán vágható, a Qt oldalon a grapheme-határra igazítjuk a kijelölést, az offset ennek megfelelően szkalárérték-határra kerül.

### 3.2 Horgony
Az F0 terv 7. fejezete szerint: `section_key` + `anchor_exact` + `anchor_prefix`/`anchor_suffix` + `text_hash` + `start/end offset`. Pontosítás:
- Kontextus-hossz: **32 szkalárérték** előtte és utána (a szakasz határán megáll) **[Javaslat; Q-F2-2]**.
- Üres kijelölés **elutasított** (`ANCHOR_EMPTY`); túl hosszú kijelölés korlátja: **4 000 szkalárérték** **[Javaslat; Q-F2-2]** (a méretkorlát-döntések Q-PR-14 mintájára, mérés után véglegesítjük).
- A horgony **az annotáció verziójához kötött** (`version_id`), sosem módosul; az új verzióra vonatkozó állapot új `annotation_link` sor.

### 3.3 Újrahorgonyozás (a 7. fejezet táblázata szerint, itt a pontos algoritmus)
Bemenet: egy annotáció az `A` verzióból, az új `B` verzió szakaszai. Lépések:
1. A `B` verzióban az **azonos `section_key`** szakaszban keressük az NFC-normalizált `anchor_exact`-et. Ha nincs ilyen kulcs, az egész `B` szövegében keresünk (a szakasz átnevezése/átkerülése esete).
2. **Pontosan egy találat + egyező prefix és suffix** → `carried` (új offsetek, új link-sor, automatikus).
3. **Pontosan egy találat, de a kontextus eltér**, vagy **több találat**, vagy a szakasz megszűnt → `needs_reanchor` jelölt-listával (legfeljebb 5 jelölt, kontextus-egyezés szerint rendezve); **nem automatikus**, a felhasználó erősíti meg.
4. **Nincs találat** → `orphaned`.
5. Fuzzy (hasonló szöveg) legfeljebb **jelölt** lehet a 3. pontban; automatikusan sosem választ.
Az eredmény determinisztikus: azonos bemenetre azonos kimenet (teszt).

### 3.4 Annotáció adatmodell: hozzáfűzés-alapú [Javaslat]
Az F0 DDL-vázlatban az `annotation` sora `status`, `resolution_state`, `agent_response` mezőt tartalmaz, ami módosítást jelentene. Az F0 terv hozzáfűzés-alapú elve (5.2: „a szerkesztés új revízió; törlés tombstone + audit”) és a verzió-állapot mintája (események) alapján **a változó részek külön, csak hozzáfűzhető táblába kerülnek**:

| Tábla | Tartalom | Módosítható? |
|---|---|---|
| `plan.annotation` | azonosító, `plan_id`, `version_id`, `section_key`, típus (10 érték), horgony, szerző, létrehozás ideje | nem (trigger) |
| `plan.annotation_revision` | `annotation_id`, `rev_no`, szöveg (a felhasználó megjegyzése), szerkesztés ideje, szerkesztő | nem; új szerkesztés = új sor |
| `plan.annotation_event` | `annotation_id`, `seq`, esemény (`opened`, `addressed`, `resolved`, `withdrawn`, `deleted`), `resolution` (`none/accepted/rejected/deferred`), `agent_response` (≤ 16 384 karakter), szereplő, `audit_seq` | nem; az állapot az utolsó esemény |
| `plan.annotation_link` | `annotation_id`, `to_version_id`, kimenet (`carried/needs_reanchor/orphaned/reanchored_by_user`), új offsetek, jelölt-lista | nem; új sor minden átvitelnél |

- **Törlés = tombstone**: `deleted` esemény, a szöveg a revíziókban megmarad (auditálhatóság), a felületen eltűnik; a törlés audit-eseményt ír (PLR-T05).
- A megjegyzés **szövege nem kerül az audit-láncba, csak a kivonata** (az F0 terv 5.3 szerint).
- Az annotációt **csak felhasználó** hozhatja létre és szerkesztheti (`ui_only` jelleg, ADR 0017 A-5/8. pont); az agent válasza (`agent_response`) az `addressed` eseménnyel jön, `actor_kind='agent'`, hitelesítetlenül jelölve.

### 3.5 Verzióképzés és `plan.revise` [Javaslat]
- `plan.revise` új `plan_version` sort hoz létre: `version_no = max + 1`, **`based_on_version_id` kötelező**, és csak a **legutóbbi** verzióra szólhat; elavult alapra szóló revízió elutasítva (`REVISE_STALE_BASE`). Ez az F4-ben kritikusnak jelölt szabály (a feedback mindig a megfelelő verzióra megy) alapja; az F2-ben a parancs és a teszt már megvan.
- Az új verzió állapota `draft → in_review`; **jóváhagyás nem öröklődik** (5.4 invariáns 1., 4.). Az F2-ben még nincs jóváhagyás, ezért a teszt azt ellenőrzi, hogy az új verzió **nem** kap korábbi állapotot.
- A `change_summary` kötelező agent-revíziónál (nem üres, ≤ 16 384 karakter) **[Javaslat; Q-F2-3]**.
- Az új verzió létrehozásakor **ugyanabban a tranzakcióban** fut az újrahorgonyozás a legutóbbi verzió minden nyitott annotációjára, és minden eredmény `annotation_link` sor + audit-esemény. Hiba esetén az egész verzió nem jön létre.
- Az MCP `plan_revise` nem tartalmaz jóváhagyó eszközt, az `plan_submit` mintájára.

### 3.6 Diff [Javaslat]
- **Szakasz-párosítás:** először azonos `section_key`, majd (a maradékon) azonos NFC-cím; a nem párosított szakasz `added`/`removed`; az azonos szakaszkulcs más helyen (áthelyezés) `moved` jelölést kap.
- **Blokk-diff** a párosított szakaszban: LCS a blokkok NFC-szövegén; a módosított blokkban soron belüli (szó szintű) kiemelés. Korlát: ha a blokkok száma egy szakaszban > **2 000**, a szó szintű diff kimarad, a blokk `changed` jelölést kap (időkorlát helyett determinisztikus korlát) **[Javaslat; Q-F2-4]**.
- **Szerkezeti mező-diff** (cél, hatókör, kizárások, függőségek, kockázatok, átvételi feltételek, elvárt kimenet): mezőnként `unchanged/changed/added/removed`, a `Not Provided` ↔ érték váltás **külön jelölve** (nem „üres”).
- **Scope diff:** a `scope_sha256` változása + a hatókörmezők változása egy összegző találatban; ez adja az F3-ban az „új jóváhagyás kell” jelzést és az F5-ben az SG-15 bemenetét.
- A diff **tiszta függvény** (két `ValidatedPlan` → diff), I/O nélkül, a `cfa4-plan-review`-ban; a tárolás nem tárolja a diffet, mindig számolja (a verziók immutable-ek, így a diff determinisztikus).

### 3.7 Szerepek és jogok
- Az `annotation`, `annotation_revision`, `annotation_event`, `annotation_link` táblákon az app-szerep **csak INSERT/SELECT**; triggerek tiltják az `UPDATE`/`DELETE`/`TRUNCATE`-t (az F1 `plan.forbid_change()` függvényével).
- A jogosultság-ellenőrzés **külön, nem-superuser szerepkörös klaszteren** is fusson egy tesztben (az F1-ben ez nem történt meg, lásd az F1 jelentés korlátait) **[Javaslat; Q-F2-5]**.

## 4. Tesztek és kapu

| Teszt | Mit ellenőriz |
|---|---|
| **PLR-T03** horgony | képzés, offsetek szkalárértékben, NFC-egyezés, üres/túl hosszú kijelölés elutasítva, a határeset-készlet: azonos mondat kétszer, táblázatcella, kódblokk, szakasz átnevezése/áthelyezése, emoji, bontott és összetett ékezet |
| **T04** szerkesztés | szerkesztés új revízió, a régi szöveg megmarad, az audit csak kivonatot kap |
| **T05** törlés | tombstone, audit-esemény, nincs fizikai törlés |
| **T06** verzióképzés | `based_on` kötelező, elavult alap elutasítva, régi verzió érintetlen, új verzió nem örököl állapotot, hibánál nincs félkész verzió |
| **T07** orphan és újrahorgonyozás | mind a négy kimenet; determinizmus; fuzzy sosem automatikus |
| **T08** diff | szakasz/blokk/szó szint, áthelyezés, `Not Provided` váltás, korlát feletti blokkszám |
| **T09** scope diff | hatókörváltozás jelzése, cím- és időváltozás nem hatókörváltozás |
| trigger-/szerepteszt | UPDATE/DELETE/TRUNCATE az új tábláin elbukik, app-szerepen is |
| fuzz | horgony- és diff-bemenet (nem érvényes UTF-8-ból érkező szöveg a JSON-ban, hatalmas blokkszám) nem omlik össze |
| **AC-03** inline annotáció | kijelölés → annotáció a Qt panelben, újrabetöltés után ugyanott |
| **AC-05** immutable verziók | verzió/annotáció módosítási kísérlet elbukik |
| **AC-06** helyes diff | ismert tervpárokon a várt diff |

Kötelező minden commit előtt: `cargo xtask ci`, az érintett crate-ek tesztjei, `ruff`, `mypy`, `pytest`. A `cargo deny` ebben a felhős környezetben nincs telepítve: **az F2 kapuhoz telepíteni kell, vagy a CI futtatja**; a jelentés megmondja, melyik történt.

## 5. Kockázatok

| Kockázat | Hatás | Kezelés |
|---|---|---|
| Rossz újrahorgonyozás: annotáció másik szövegre kerül | **Critical** (félrevezető review) | bizonytalan eset sosem automatikus; teszt a határesetekre; a felhasználó látja a státuszt |
| Unicode-eltérés Rust és Qt között (offset) | High | szkalárérték-offset, grapheme-határra igazított kijelölés a Qt oldalon, közös tesztvektorok |
| Nagy terv lassú diffje | Medium | determinisztikus blokkszám-korlát, nem időkorlát; mérés (Q-PR-14 szerint) |
| `unicode-normalization` új függőség | Low | `cargo deny`; MIT/Apache-2.0 |
| Annotáció-szöveg személyes adat a láncban | Medium | csak kivonat kerül az audit-láncba |

## 6. Nyitott kérdések (jóváhagyásra)

István 2026-12-06-án elfogadta az összes javaslatot; a javaslat szövege a döntés.

| ID | Kérdés | Döntés (István, 2026-12-06) | Mikor kell |
|---|---|---|---|
| **Q-F2-1** | Az annotáció változó részei (állapot, válasz) külön hozzáfűzés-alapú táblában legyenek-e az F0 DDL-vázlattal szemben? | Igen: `annotation` + `annotation_revision` + `annotation_event` + `annotation_link`, mind csak hozzáfűzhető (3.4) | F2 indítás előtt |
| **Q-F2-2** | Horgony-kontextus és kijelölés-korlát | 32 szkalárérték kontextus, 4 000 szkalárérték kijelölés-korlát, üres kijelölés elutasítva; mérés után véglegesítjük | F2 indítás előtt |
| **Q-F2-3** | Kötelező-e a `change_summary` agent-revíziónál? | Igen, nem üres, ≤ 16 384 karakter | F2 indítás előtt |
| **Q-F2-4** | Diff-korlát nagy tervre | 2 000 blokk/szakasz felett nincs szó szintű diff, a blokk `changed`; nincs időkorlát | F2 indítás előtt |
| **Q-F2-5** | Jogosultság-teszt nem-superuser szerepkörös klaszteren | Igen, külön tesztként az F2 kapuban (az F1-ben kimaradt) | F2 kapu |
| **Q-F2-6** | Unicode-összehasonlítás | NFC-normalizált összehasonlítás, az idézet eredeti marad; új függőség: `unicode-normalization` | F2 indítás előtt |
| **Q-F2-7** | Az F2 indítási döntése | Az F1 (#20) beolvasztása után, friss `main`-ből, külön ágon és PR-ral; addig kód nem készül | most |

## 7. Nem ismert / nem megadott

- Nagy terv terhelési küszöbei (blokkszám, annotációszám verziónként): **[Not Provided]**, F2-ben mérés után javaslom (Q-PR-14).
- A Qt kijelölés grapheme-határ-kezelésének pontos módja a PySide6 `QTextCursor` API-val: **[Unknown]** amíg a WP6 spike el nem készül.
- Az `unicode-normalization` crate pontos verziója és licenc-ellenőrzése: **[Not Provided]**, a `cargo deny` dönt.
- Időbecslés: **[Not Provided]**. Relatív méret: L (az F0 terv szerint).

## 8. Jóváhagyás (2026-12-06)

István: „a javaslataidat elfogadom, rögzítsd”. A jóváhagyás nem indítja el az F2-t: azt a Q-F2-7 szerint külön („mehet az F2”), a #20 beolvasztása után kell kérni; addig kód nem készül.
