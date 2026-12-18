# CFA4-VIDEO-EXTERNAL-SOURCES-001 – F1 megvalósítási terv (FINAL 1.0)

> **Állapot:** JÓVÁHAGYVA – végleges (FINAL 1.1; 2026-12-06-án István jóváhagyta az F0 azonosítójának (#37) és a tároló átköltözésének átvezetését, lásd az ELTERESEK-2026-12-06 jegyzéket). Horváth István 2026-11-29-én 18:39-kor (Europe/Budapest) jóváhagyta: „ezt a változatot jóváhagyom, véglegesítsd, és utána mehet a fejlesztés”. Az E-1–E-3, N-1 és N-2 döntéseket 18:36-kor fogadta el. A jóváhagyás **csak az F1-re** szól; az F2–F6 mindegyikéhez külön engedély kell. Az F0 (#37) beolvasztása előtt az F1 ága nem indul (E-3). A fájl 2026-12-05-től a `docs/plans/` mappában van (R1.14a: jóváhagyás után, változatlan tartalommal, csak dokumentum-PR, kód nélkül), és onnantól a repóbeli fájl az irányadó.
> **Tulajdonos:** ez a munkamenet, átvétel 2026-11-29, zár: [#34](https://github.com/ubuntuokos/cfa4-editor/issues/34).
> **Alap:** `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` (jóváhagyva, FINAL-1.0), 8. fejezet F1 sora és 4.1–4.5, 7. fejezet. `main` @ `a9c7a522`.


## 0. Eltérések a jóváhagyott tervtől (beépítve, 0.2)

A terv 2026-11-15-i állapotra készült. A `main`-en azóta változott három dolog. István 2026-11-29-én elfogadta az alábbi döntéseket (E-1–E-3, N-1, N-2), és a beépítésüket kérte; ez a fájl innentől az F1-re az alap tervet **felülírja** ott, ahol eltér. Az F1 indításához még külön engedély kell (§2.10).

| # | Terv szerint | Ma a `main`-en | Döntés (**ELFOGADVA**, István, 2026-11-29 18:36) |
|---|---|---|---|
| E-1 | `.fcproj` **v17**, `v16_to_v17` (4.2) | A v17 foglalt: `v16_to_v17` az OM-A1b-é (`Project::objects`, `crates/format/src/lib.rs:408`), `SCHEMA_VERSION == 17`. | Az `external` mező **v18**, `v17_to_v18` no-op lépés. Minden „v17” a tervben és az AC-10-ben „v18”-ra olvasandó. A fixture a v17-es, a teszt `SCHEMA_VERSION == 18`. |
| E-2 | `cfa4-fetch` új program, a speech `ureq`-letöltése a motorban (3.2, 8. F3) | `apps/cfa4-fetch` és `crates/fetch-client` (L3) már létezik, a speech letöltése azon megy; a motor crate-jeiben nincs `ureq`. | Az F1-et nem érinti. Az F3 tervét külön, az F3 előtt, a valós állapotra írom újra. |
| E-3 | Az F0 a belépési kapu | #37 még nincs beolvasztva (Ready for review, Gazda: #38; a korábbi tárolóban #2088/#2089). | Az F1 ága csak az F0 beolvasztása után indul (friss `main`-ből, §2.1); a terv-áttekintés közben nem várunk rá. |

> **Előzményjegyzet (E-3, 2026-12-10):** az E-3 sor a 2026-11-29-i pillanatkép, a szövege változatlan. A #37 2026-12-06-án beolvadt.

Más eltérés nincs: az `ExternalRecord`, a repair-szabályok és a validátor a 4. fejezet szerint készül.

## 1. Hatókör

**Benne (F1, a terv 8. fejezete szerint):**
1. `crates/project/src/external.rs` (L1): `ExternalRecord`, `Retrieval`, `TosRef`, `Produced`, korlátok, `repair_external()`.
2. `Project::external: BTreeMap<ItemId, Vec<ExternalRecord>>` (`skip_serializing_if` üresre), betöltéskori repair.
3. `cfa4-format`: `v17_to_v18` (no-op), `MIGRATIONS` bővítése, v17-es fixture, tesztek.
4. `crates/external` (új crate `cfa4-external`, L2): csak váz, **hálózat és fájlrendszer nélkül**: leírósémák és validátor (4.5), tiltólista (6.). Az `ExternalProvider`/`LocalImporter` trait és a `FetchPlan` típusok az F3-ra maradnak (N-1).
5. `xtask` `LAYERS`: `("external", 2)`.
6. Dokumentáció: `docs/project-files.md` (v18 sor, `external` mező), a crate README.

**Nincs benne:** `cfa4-fetch` változás, jóváhagyó ablak, Qt6, `external.*` parancs, oEmbed-parser (az F3/F4/F5), szolgáltatóleíró (nulla leíró érvényes kimenet), PG (F6). Az F1 nem nyit hálózatot, nem indít folyamatot, a felhasználónak semmi nem látszik belőle.

## 2. Lépések (egy lépés = egy commit, `F1.n: …`, csak zöld állapotok)

| Lépés | Tartalom | Fő fájlok |
|---|---|---|
| F1.1 | `ExternalRecord` és társai, korlátok, serde (`camelCase` a `Retrieval`/`Produced`-on a terv szerint), `Default`-ok | `crates/project/src/external.rs`, `lib.rs` (`pub mod external;` + `pub use`) |
| F1.2 | `repair_external()` a 4.3 mind a nyolc szabályával, a `studio.rs` `repaired()`/`clip_chars` mintájára; visszaadja az eldobott elemek számát | `external.rs` |
| F1.3 | `Project::external` mező, `Project::new` inicializálás, az `ItemId`-gyűjtő (`lib.rs` ~1537) kiegészítése, hívás a betöltésnél (`crates/format/src/lib.rs` ~269, a `studio.repair()` mellett) | `lib.rs`, `crates/format/src/lib.rs` |
| F1.4 | `v17_to_v18` no-op, `MIGRATIONS`, `schema_version_matches_table` → 18, v17-es kézi fixture + betöltési teszt, régebbi build v18-at olvasva `TooNew` | `crates/format/src/lib.rs`, `tests/fixtures/v17-minimal.fcproj` |
| F1.5 | `cfa4-external` váz: leíró TOML-típus, validátor (4.5 minden elutasítása, 365 napos elévülés), tiltólista (6.), `toml`/`serde` függőség, `xtask` LAYERS sor | `crates/external/**`, `xtask/src/main.rs`, `Cargo.toml` (csak a saját sorunk, §2.5) |
| F1.6 | Dokumentáció: `docs/project-files.md` v18 sor és `external` mező, crate README, `docs/roadmap.md`/`ROADMAP.md` állapot | `docs/**` |

A `Cargo.toml`/`Cargo.lock` közös fájl (§2.5): csak a saját sort adjuk hozzá, nem formázunk újra.

## 3. Tesztek (a terv 7. fejezete szerint)

- **`cfa4-project`:** `repair_external()` minden 4.3-szabályra ellenséges bemenettel (nem létező `ItemId`, rossz `provider`, `http://` URL, túl hosszú URL, rossz SHA, hosszú mezők, `html` kulcs, duplikált (provider, external_id, revision), tételenkénti limit, rossz `tos.date`); szerializálás oda-vissza; üres `external` esetén a kulcs nincs a kimenetben.
- **`cfa4-format`:** v17-es fixture betöltése; `SCHEMA_VERSION == 18`; v19-es dokumentum `TooNew`.
- **`cfa4-external`:** a validátor mind a 4.5-elutasításra (hiányzó `tos_*`/`legal_gate`, `kinds ⊄ tos_permits`, `http://`, csillag, IP-literál, userinfo, nem 443 port, `endpoint`/`url_schemes` host nincs az `allowed_hosts`-ban, hitelesítési mező, alapértelmezett bekapcsolás, tiltólistás `id`/`name`); 365 napos elévülés; egy érvényes mintaleíró elfogadása (fixture, **nem** kerül a csomagba); tiltólista mind a hét kategóriára (AC-13 része).
- **Fuzz:** a `repair_external` és a leíró-validátor kap `fuzz/` célt, ha a `xtask` fuzz-ellenőrzése megköveteli (a SECURITY-001 szabálya szerint új, külső adatot olvasó parser fuzz-célt kap). Ezt az F1.5 végén egyeztetem a `fuzz/Cargo.toml` aktuális szabályával.
- **Kapuk, mint a CI:** `cargo xtask ci`, majd `cargo test --workspace --exclude cfa4-ui --release`; a futtatás a `cfa4-ci-runner` ügynökkel; hibás teszt esetén csak a hibásat futtatom újra.

## 4. Átvételi feltételek (F1 kilépési kapu)

1. A terv 7. fejezetének project-, format- és external-tesztjei zöldek.
2. `cargo xtask layers` PASS (`external` L2, nem függ hálózattól/fájlrendszertől).
3. AC-10 (v18-ra olvasva) és AC-12 (`html` és nem https URL soha nem tárolódik) teljesül, AC-7 és AC-13 a validátorra.
4. A `.fcproj` régi fájljai változatlanul betöltődnek; üres `external` esetén a mentett fájl bájtra azonos a mostanival.
5. A PR leírásában: `Munkamenet:` sor, „CodeRabbit: nem kell” (a fájllista nem esik a §2.9 kockázatos útvonalai közé; ha az F1.5 `deny.toml`-t vagy `.github/`-ot érintene, ott kell), kész állapotnál „Ready for review” és „Gazda: …” issue. Beolvasztást nem végzek.

## 5. Kockázatok

| Kockázat | Kezelés |
|---|---|
| Másik nyitott PR is emeli a sémát v18-ra | A PR-lista alapján ma egyik sem teszi (csak a `main` v17), de az F1.4 előtt újra megnézem; ütközésnél a gazdával rendezzük, a másik PR ágához nem nyúlok (§2.4). |
| Közös fájlok ütközése (`Cargo.toml`, `lib.rs`, `xtask`) | Csak a saját sor; a `main`-t rendszeresen behúzom. |
| Az `ExternalRecord` mezői később bővülnek | Minden mező `serde(default)`-os, a bővítés no-op; kulcsos API (V-4) külön ADR. |
| Az F0 elakad | Az F1 nem indul, a zár marad; a terv-szöveg nem változik. |

## 6. Eldöntött kérdések (István elfogadta, 2026-11-29 18:36)

- **N-1 (beépítve):** az `ExternalProvider`/`LocalImporter` trait és a `FetchPlan` típusok az **F3-ban** készülnek; az F1 csak adatmodell és validátor. Az 1. fejezet 4. pontja ennek megfelelően: az F1-ben nincsenek trait- és IPC-típusok.
- **N-2 (beépítve):** a v18 sorszámot az F1 nem várakoztatja; az F1.4 előtt újra ellenőrzöm, hogy nyitott PR nem emeli-e a sémát.
- **E-1–E-3 (beépítve):** v18 a v17 helyett; az F3 újraírása az F3 előtt; az F1 az F0 (#37) beolvasztása után indul.

## 7. Jóváhagyás

Az F1 megvalósítása jóváhagyva (István, 2026-11-29 18:39). Az F2–F6 mindegyikéhez külön engedély kell.
