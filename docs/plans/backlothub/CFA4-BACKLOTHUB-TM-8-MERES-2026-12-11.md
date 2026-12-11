# Task Management TM-8: teljesítménymérés (2026-12-11), JÓVÁHAGYVA

**Állapot:** jóváhagyva (István, 2026-12-11); R1.14a szerint változatlan tartalommal a `docs/plans/backlothub/` mappában.
**Szkript:** `scripts/dev/task-measure.py` (5. lépcső PR). **Gép:** felhős konténer, 4 vCPU, a CFA4-MIN **helyettesítője** (K1: a végső mérés nyitva). Eldobható PostgreSQL-klaszter, a valódi szolgáltatási parancsokon át.

**Profil:** egy produkció; S: 500 feladat, L: 5000 feladat; a feladatok tizede felső szintű, a többi részfeladat; mindegyik hozzárendelve 10 személy egyikéhez. Minden mérés 300 (a listák 10, az előzmény 50) mintán. Fixture: S 9.61 s, L 93.43 s.

| Mérés (medián / p95 / max, ms) | S | L |
|---|---|---|
| Feladat létrehozása | 11.36 / 14.98 / 27.89 | 9.23 / 13.24 / 29.58 |
| `backlot.task.get` | 5.56 / 8.32 / 9.86 | 5.24 / 6.66 / 15.99 |
| `backlot.wf.available` | 6.29 / 9.49 / 14.27 | 4.81 / 7.08 / 13.22 |
| `start` (első átmenet, lusta kötéssel) | 13.70 / 15.86 / 19.11 | 12.64 / 18.79 / 27.37 |
| `submit` | 11.55 / 13.87 / 14.53 | 11.21 / 15.91 / 23.97 |
| `backlot.task.history` | 7.06 / 7.58 / 17.28 | 5.77 / 7.42 / 17.57 |
| `backlot.task.list`, 500 soros oldal | 44.26 / 56.25 / 57.62 | 48.25 / 52.32 / 108.52 |
| `task.list` mine | 8.68 / 9.27 / 12.72 | 5.34 / 5.63 / 9.34 |
| `task.list` overdue | 4.36 / 4.98 / 6.64 | 3.34 / 4.67 / 5.71 |
| `task.list` status_category=active | 36.12 / 38.01 / 39.14 | 27.56 / 29.98 / 32.38 |
| `dependency.add` | 8.04 / 9.98 / 14.09 | 5.37 / 8.56 / 13.63 |

**Értékelés.** Az egy feladatot érintő műveletek 5–14 ms-osak, és az S→L tízszeres növekedés nem rontja őket. A 500 soros oldal listázása ~45–50 ms mindkét profilon, a felület oldalanként 500-at kér, 100 oldalig. Ez egy felhasználói művelethez bőven elég. Az átmenet költsége a sorosított audit-írás és a zárolások.

**Nem mért / korlátok:** (1) a `mine` szűrő itt az OS-felhasználó személyére fut, akinek nincs hozzárendelése, ezért a szám a szűrő alsó határa; (2) párhuzamos felhasználók; (3) ismétlődés-materializálás nagy mennyiségen (a helyessége tesztelt, a kerete 400 előfordulás); (4) a CFA4-MIN korlátai és `fsync=on` lemez; (5) a Qt felület rajzolási ideje nem mért.

**Nyitott (István egyeztetett idejében, CFA4-MIN gépen):** a fenti pontok mérése `scripts/dev/run-minspec.sh` alatt.
