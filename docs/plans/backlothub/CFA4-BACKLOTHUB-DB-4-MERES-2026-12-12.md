# Production Dashboard DB-4: PERF-05 mérés (2026-12-12), JÓVÁHAGYVA

**Állapot:** jóváhagyva (István, 2026-12-12); R1.14a szerint változatlan tartalommal a `docs/plans/backlothub/` mappában.
**Szkript:** `scripts/dev/dashboard-measure.py` (6. lépcső PR). **Gép:** felhős konténer, 4 vCPU, a CFA4-MIN **helyettesítője**; a végső mérés nyitva (K1). Eldobható PostgreSQL-klaszter, a valódi `backlot.dashboard.*` parancsokon át.

**Profil:** S: 500 snitt, L: 5 000 snitt (NYITOTT #9; egy produkció, 1 sorozat, 10 jelenet), snittenként 3 feladat (animáció, kompozit, hang), harmaduk kész, a határidők ±20 napon szórnak; mellette 51 kis produkció, így az áttekintés 52 aktív produkciót listáz. Feladatok: S 1500, L 15000. Minden mérés 5 ismétlés.

| Csempe (medián / max, ms) | S | L |
|---|---|---|
| Áttekintés (52 produkció) | 4.7 / 9.5 | 23.9 / 27.3 |
| Produkció státusza | 1.8 / 3.7 | 1.9 / 4.7 |
| Mérföldkövek | 1.3 / 1.6 | 1.8 / 2.1 |
| Mátrix (típus × állapot) | 4.5 / 5.0 | 29.1 / 33.2 |
| Lejárt feladatok | 3.4 / 3.8 | 23.6 / 25.4 |
| Hamarosan esedékes | 4.0 / 5.3 | 9.1 / 11.1 |
| Saját feladatok | 5.4 / 6.1 | 28.8 / 29.3 |
| Készültség | 5.1 / 5.8 | 20.8 / 23.6 |
| Legutóbbi változások | 4.2 / 4.7 | 3.7 / 5.9 |
| Mátrix sorozatonként | 5.9 / 6.1 | 40.0 / 42.6 |
| **Összes csempe egyben (`summary`)** | **30.5 / 33.1** | **114.6 / 131.7** |
| Változásjelzés (`changed`) | 0.6 / 0.7 | 0.7 / 1.3 |

**PERF-05 (frissítés ≤ 2 s):** teljesül mindkét profilon, nagy ráhagyással: az összes csempe együtt ~30 ms (S) és ~115 ms (L). Az L-ben a méretnövekedés (10×) ~4×-es időt hoz, nem lineárisat. A változásjelzés egy sor olvasása (< 1 ms), ezért az időzített frissítés változatlan adatnál nem számol újra. Összesítő tábla vagy materializált nézet **nem kell** (G2-06 6.), a terv szerint csak mért hiány esetén jönne.

**Mérésből tanult hiba, javítva.** Az első változatban a „lejárt feladatok” csempe a nézetet `task.id IN (SELECT id FROM task_overdue ...)` alakban használta, és ~700 ms-ig lassult már 1 500 feladatnál is (rossz terv). A javított változat a nézetből közvetlenül olvas (3–4 ms). A teszt a nézet és a feladatlista „lejárt” szűrőjének egyezését őrzi.

**Nem mért / korlátok:** (1) a teljes L-profil (≈ 630 500 elem, ≈ 1,9 millió feladat, 52 nagy produkció) nem készült el itt; ez a CFA4-MIN gépre marad, és a `tasks.matrix`, `entities.progress`, `production.overview` a legérzékenyebb rá; (2) hideg lemezgyorsítótár; (3) a Qt-felület rajzolási ideje; (4) párhuzamos felhasználók.

**Nyitott (István egyeztetett idejében, CFA4-MIN gépen):** a fenti (1)–(4) mérése `scripts/dev/run-minspec.sh` alatt.
