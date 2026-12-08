# BacklotHub 4. lépcső – Workflow Engine (mag): megvalósítási terv (JÓVÁHAGYVA)

> **JÓVÁHAGYVA (István, 2026-12-08):** K1–K4 elfogadva, majd „a tervet jóváhagyom … indulhat a fejlesztése”. A fejlesztés a WF-1-gyel indul.

**Dátum:** 2026-12-08 · **Terv:** CFA4-BACKLOTHUB-001 1.1, 4.12 · **Alap:** G1-04 (jóváhagyva 2026-11-10), G2-04 (jóváhagyva 2026-11-11), döntés #19 ·
**Állapot:** **jóváhagyva (2026-12-08)**; a jóváhagyás után kerül a `docs/plans/backlothub/` mappába (R1.14a).

## 1. Összefoglaló

A 4. lépcső a G2-04 szerint épül, **eltérés nélkül**: saját futtató (nincs állapotgép-könyvtár), JSON-definíció, zárt őrfeltétel-nyelv, átmenet = parancs, egy tranzakció az audittal. Új Python-függőség nincs, Event Fabric-kapcsolat nincs, nem létező közös szolgáltatásra semmi sem épül. A terv a G2-04 §2–§11-et csak **munkacsomagokra, sorrendre és ellenőrzési pontokra** bontja, és a jelenlegi kód (2. és 3. lépcső, beolvasztva) alapján pontosítja az átállást.

## 2. Előfeltételek és blokkolók

| Előfeltétel | Állapot | Megjegyzés |
|---|---|---|
| 2. lépcső (Production Management) | Kész, beolvasztva | `production/service.py`, `set_status` |
| 3. lépcső (Production Structure) | Kész, beolvasztva | `structure/*`, `entity.status_id` |
| 1. lépcső (Audit) és `Uow` | Kész | `db/uow.py`; az elutasítás-auditot bővíteni kell (WF-3) |
| István jóváhagyása a 4. lépcsőre | Megvan (2026-12-08) | K1–K4 elfogadva, a terv jóváhagyva |
| REV-05 (A/V-szinkron) mérés | Nyitott | **Nem 4. lépcsős előfeltétel** (K1, elfogadva 2026-12-08): a README és a G2-04 szerint a 8. lépcső G4 kapuja előtt kell. A WF-mag nem érint médiát. |
| CFA4-MIN mérés (audit 50 M, 52 produkció, L-profil) | Nyitott | A WF-mag teljesítménye a helyettesítő (felhős, 4 vCPU) gépen S/L profilon mérhető (WF-6); a CFA4-MIN-en végzett végső mérés nyitva marad, ahogy az AU-3-nál. |

**K1 (eldöntve, István, 2026-12-08):** a „G4/implementáció csak a REV-05 és a CFA4-MIN mérése után” kapu a médiát/Review-t érintő lépcsőkre (8., 13.) vonatkozik, a 4. lépcsőre nem. A CFA4-MIN végső mérése nyitva marad.

## 3. Hatókör (G2-04 §2 szerint)

**Bent (4. lépcső):**
- Folyamatdefiníció: JSON (`cfa4.backlot.workflow/1`), séma, validálás, életciklus (tervezet → aktív → visszavont), aktiválás után változtathatatlan (SHA-256).
- Példányok: objektum ↔ definícióverzió kötés; a hiteles állapot az objektum `status_id`-ja (nincs második állapotmező).
- Átmenet parancsként, egy tranzakcióban: zárolás, verzióellenőrzés, szerep, kötelező megjegyzés, őrfeltételek, írás, audit.
- Őrfeltétel-nyelv: `all`/`any`/`not` + regisztrált predikátumok (`has_children_in_state`, `all_children_in_state`, `linked_count`, `field_set`, `field_equals`, `before_date`). A `has_approved_version` nincs regisztrálva (8./13. hozza).
- Határidő kiértékelése lekérdezéskor (`overdue`, nézet), `workflow_state_period` riporttábla.
- Alapfolyamatok: **produkció** és **szerkezeti elem** (sorozat, szekvencia, jelenet, snitt).
- Parancsok: generált átmenet-parancsok, `backlot.wf.available`, `definition.create/update/validate/activate/retire/diagram`, `instance.migrate`, `overdue`.
- Elutasítás hibakóddal, auditált (`outcome = rejected`).
- Migráció: a 2./3. lépcső egyszerű státuszváltásáról.

**Kint:** eseményre induló átmenet, automatikus kiosztás, értesítés, határidő-figyelmeztetés eseményként (12. lépcső); feladat- és verzió-jóváhagyás folyamata (5., 13.); az `after_transition` kampó csak a bővítési pont, hívó nélkül.

## 4. Mit találtam a jelenlegi kódban (a G2-04 §9 pontosításához)

1. `production/service.py::set_status` (`backlot.production.status.set`) ma **bármely** státuszra enged átlépni a típus listájából, szerepek: `owner`, `producer`. A 4. lépcső ezt váltja ki az átmenetekkel; a szerepellenőrzés a `production_member`-ből marad.
2. Az `entity.status_id` oszlop **nullable**, és a 3. lépcsőben **nincs** parancs, amely beállítaná (a `structure/*` nem nyúl hozzá). A G2-04 §9 „elem-státusz közvetlen beállítása megszűnik” tehát a gyakorlatban: nincs mit megszüntetni, de a migrációnak a meglévő (NULL státuszú) elemeket a definíció kezdő állapotába kell kötnie, és a státuszt beírnia. Új elem létrehozásakor a kezdő állapot automatikus.
3. A `Uow` ma „mindent vagy semmit”: hiba esetén visszagörget, az auditot is. A G2-04 §7/6 viszont azt kéri, hogy elutasításkor az üzleti rész visszagörgetődjön, **de az audit megmaradjon**. Ehhez a `Uow` kap egy külön, fail-closed „elutasítás-audit” útvonalat (WF-3). Ha az elutasítás-audit írása sikertelen, a hívó hibát kap (nincs néma elnyelés).
4. A parancsregiszter statikus lista (`commands.py`); a generált átmenet-parancsokhoz dinamikus regiszterbővítés kell (`commands.changed` értesítés a G2-04 §8 szerint).
5. A migrációk Alembic-ben vannak (`0001`–`0003`); a 4. lépcső a `0004_workflow_engine`.

## 5. Munkacsomagok (egy commit = egy azonosító, R6.1; a sorrend az ellenőrzési pontokkal)

| Azonosító | Tartalom | Teszt |
|---|---|---|
| **WF-1** | `0004_workflow_engine` migráció (`workflow_definition`, `workflow_instance`, `workflow_state_period`, nézet a határidőhöz), SQLAlchemy-leírók | séma-teszt, up/down, indexek (célonként egy aktív) |
| **WF-2** | Definícióséma + validátor (G2-04 §4 aktiválási szabályok), őrfeltétel-nyelv és -kiértékelő (mélység- és méretkorlát, `WF_GUARD_ERROR`), SHA-256 | validálás szabályonként 1 teszt; őrfeltétel-fuzz (hibás, mély kifejezés; nincs összeomlás) |
| **WF-3** | `WorkflowRunner`: átmenet egy tranzakcióban, `SubjectAdapter` (produkció, elem), `Uow` elutasítás-audit, `after_transition` kampó | párhuzamos átmenet: pontosan egy sikerül; elutasítás után üzleti adat változatlan + audit megvan; tulajdonságalapú teszt |
| **WF-4** | Definíciókezelő parancsok (`create/update/validate/activate/retire/diagram`), DOT-generálás, `available`, `overdue`, `instance.migrate` | parancs-tesztek; verzióváltás: régi példány a régi szerint fut, migráció után az újon |
| **WF-5** | Generált átmenet-parancsok + dinamikus regiszter, alapfolyamatok (`production_default`, sorozat/szekvencia/jelenet/snitt) seedelése | `engine.commands`-paritás, `commands.changed` |
| **WF-6** | Átállás: migráció a meglévő produkciókra/elemekre; `backlot.production.status.set` kivezetése; teljesítménymérés S/L profilon (`scripts/dev/gen-backlot-data.py`) a helyettesítő gépen | migráció: nem elérhető státusznál megáll és listáz, nem módosít csendben; mérés jegyzőkönyve `docs/plans/backlothub/`-ban |
| **WF-7** | Dokumentáció: modul README, parancs- és hibakód-lista, átvezetés a `docs/plans/backlothub/README.md`-ben | doc-link ellenőrzés |

**Qt6-felület** (gombok az `available` alapján, diagram nézet): a G2-04 megemlíti, de a terv nem rögzíti, hogy a 4. lépcsőben vagy külön készül-e (K3, eldöntve): külön, az 5. lépcső felületével együtt, mert a mag parancsokon át teljesen hajtható (CLI, vezérlőcsatorna).

## 6. Ellenőrzési pontok (kapuk)

- **EP-1 (WF-2 után):** definíció- és őrfeltétel-tesztek zöldek; fuzz 0 összeomlás.
- **EP-2 (WF-3 után):** párhuzamossági és „elutasítás után változatlan” tesztek zöldek; az audit-lánc `verify` hibátlan.
- **EP-3 (WF-6 előtt):** migráció próbája a `gen-backlot-data.py` S és L profilján; minden meglévő státusz leképezhető, vagy a lista megáll.
- **EP-4 (átadás):** `.venv/bin/python -m ruff check python`, `.venv/bin/python -m mypy` (új fájl strict), `.venv/bin/python -m pytest -q python/tests --ignore=python/tests/test_qt_gui.py`, `cargo xtask ci`; a szűretlen napló a PR-ban (R6.3). A kapukat a `cfa4-ci-runner` futtatja.
- **Szabályok:** Never-crash (R2.x) a Python-kódban is: nincs elnyelt kivétel, korlátos rekurzió/mélység az őrfeltételnél, korlátos listák; saját hibakódok (`WF_*`); fordítás csak `i18n/*.tsv`-ben (R5.8); új függőség nincs, ezért a G3 nem változik.

## 7. Ág, PR, átadás

Friss `main`-ből új ág (R1.5), egy PR = egy téma (R1.6), a PR-leírásban `Munkamenet:` sor, a commitokon `Claude-Session:` (R1.9). Ha a lépcső nagyra nő, javaslat: két PR (WF-1…WF-3 mag, WF-4…WF-7 parancsok és átállás), de csak akkor, ha az első önmagában zöld és használható. Kész PR „Ready for review”, én nem olvasztom be; a beolvasztandó PR-okról „Gazda: …” kezdetű issue készül (R1.7, R1.12).

## 8. Döntések (István, 2026-12-08: „a javaslatok elfogadva”)

| # | Kérdés | Döntés (eldöntve) |
|---|---|---|
| **K1** | A „G4 csak REV-05 és CFA4-MIN után” kapu a 4. lépcsőre is vonatkozik-e? | Nem: a WF-mag nem érint médiát; a CFA4-MIN végső mérése nyitva marad, a helyettesítő gépen S/L mérés készül (ahogy az AU-3-nál). |
| **K2** | Jelölhetők-e a jóváhagyási átmenetek `human_only`-nak (R5.12, ADR-0017)? | Igen: a séma tartalmazza a `human_only` jelzőt, és a futtató elutasítja a nem GUI-csatornáról érkező hívást (`HUMAN_ONLY_REFUSED`, auditálva); az alapfolyamatok (produkció, elem) egyik átmenete sem jelölt, a gyakorlati használat a 13. lépcsőben dől el. A jelző a WF-2 (séma) és a WF-3 (futtató) csomag része. |
| **K3** | A Qt6-felület a 4. lépcső része-e? | Nem: az 5. lépcső felületével együtt készül; a mag parancsokon át (CLI, vezérlőcsatorna) teljesen hajtható. |
| **K4** | A `backlot.production.status.set` kivezetése azonnali-e? | Igen, a WF-6-ban, ahogy a G2-04 §9 írja; kiadott felhasználó még nincs. |

Más tervváltozást nem tartalmaz. A munka jóváhagyva, WF-1-gyel indul.
