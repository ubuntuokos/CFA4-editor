# Workflow Engine WF-6: teljesítménymérés (2026-12-08), JÓVÁHAGYVA

**Állapot:** jóváhagyva (István, 2026-12-08); a jóváhagyás után kerül a `docs/plans/backlothub/` mappába (R1.14a).
**Szkript:** `scripts/dev/workflow-measure.py` (PR #426). **Gép:** felhős konténer, 4 vCPU, a CFA4-MIN **helyettesítője**, nem maga a CFA4-MIN (K1: a végső mérés nyitva marad). Eldobható PostgreSQL-klaszter, a valódi `runner.transition` / `service.available` / `service.overdue` úton.

**Profil:** egy produkció, 1 szekvencia, 10 jelenet, S: 500 snitt, L: 5 000 snitt (NYITOTT-KÉRDÉSEK #9). Minden mérés 300 snittre.

| Mérés (medián / p95 / max, ms) | S (500) | L (5 000) |
|---|---|---|
| Első átmenet (lusta kötés + átmenet) | 5,93 / 7,69 / 17,19 | 6,12 / 7,90 / 19,22 |
| Átmenet kötött példányon | 5,49 / 8,18 / 13,92 | 5,27 / 7,27 / 15,39 |
| `backlot.wf.available` (snitt) | 3,01 / 4,90 / 7,36 | 3,54 / 6,04 / 8,44 |
| `available` a szekvencián (őrfeltétel a gyerekeken) | 3,07 / 3,19 / 5,21 | 4,59 / 4,62 / 7,07 |
| `overdue` lekérdezés (301 példány) | 3,13 | 4,77 |
| Fixture-felépítés (SQL tömeges beszúrás) | 0,13 s | 1,31 s |

**Értékelés.** Az átmenet ~5–6 ms, a lekérdezések 3–5 ms; a 10-szeres méretnövelés (S → L) nem rontja érdemben. Egy felhasználói művelet (tíz ms nagyságrend) bőven elbírja. Az átmenet költsége a sorosított audit-írás (~0,5 ms/esemény, AU-3) és a zárolások; a definíció minden hívásnál újra feldolgozódik (JSON → `Definition`), ez a mért idő része, és gyorsítótárral csökkenthető, ha a CFA4-MIN mérés indokolja.

**Nem mért / korlátok:** (1) csak 301 példány volt kötve (300 snitt + a szekvencia), tehát az `overdue` nézet 5 000 kötött példányon nem mért; a nézet indexelt illesztés, de ez extrapoláció. (2) Párhuzamos átmenetek áteresztése (a korrektség tesztelt: pontosan egy sikerül). (3) `fsync=on` lemez és a CFA4-MIN korlátai. (4) A migráció eager kötése nagy meglévő adaton (630 500 elem, L-profil) nem mért.

**Nyitott (István egyeztetett idejében, CFA4-MIN gépen):** a fenti (1), (3), (4) mérése `scripts/dev/run-minspec.sh` alatt.
