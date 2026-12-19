# BacklotHub: G2 architektúra-tervek, G3 nyilvántartás, V1 mérés

Tulajdonosi jóváhagyás: István, 2026-11-21 (G2-01–G2-26, G3 nyilvántartás, proxyszabvány). Csak dokumentáció,
implementáció nincs. A G1 (funkcionális követelmények) jelentései, a nyitott-kérdés lista, az NFR-javaslat és az SQL/offline elemzés
(a korábbi tároló megszűnése miatt, változatlan tartalommal) ebben a mappában is megvannak.

- `CFA4-BACKLOTHUB-G2-01…26-*.md`: lépcsőnkénti architektúra (adatmodell, parancsok, hibakódok, események, licenc).
- `CFA4-BACKLOTHUB-G2-13-26-OSSZEFOGLALO-2026-11-21.md`: a 13–26. lépcső összefoglalója és az eltérések a G1-től.
- `CFA4-BACKLOTHUB-G3-FUGGOSEG-ES-LICENCNYILVANTARTAS-2026-11-21.md`: függőségek és licencek lépcsőnként.
- `CFA4-BACKLOTHUB-V1-PROXY-MERES-2026-11-21.md`: CPU-only proxy-mérés (előzetes), a proxyszabvány alapja.
- Kapcsolódó ADR-ek: [ADR-0006](../../adr/ADR-0006-backlothub-postgresql.md), [ADR-0007](../../adr/ADR-0007-media-services.md), [ADR-0009](../../adr/ADR-0009-cfa4-file-services.md), [ADR-0016](../../adr/ADR-0016-backlothub-konfliktuskezeles.md).
- 4. lépcső (Workflow Engine mag): megvalósítási terv jóváhagyva 2026-12-08 (`CFA4-BACKLOTHUB-4-LEPCSO-WF-MAG-MEGVALOSITASI-TERV-2026-12-08.md`); modul: `python/cfa4_backlothub/workflow/README.md`; mérés (helyettesítő gép, jóváhagyva 2026-12-08): `CFA4-BACKLOTHUB-WF-6-MERES-2026-12-08.md`.
- 5–13. lépcső (a 11a-val): közös megvalósítási terv jóváhagyva 2026-12-11 (`CFA4-BACKLOTHUB-5-13-LEPCSO-MEGVALOSITASI-TERV-2026-12-08.md`); lépcsőnkénti újabb jóváhagyás nélkül, a mérési kapu (8., 13.) és az érdemi terveltérés kivételével.
- 5. lépcső (Task Management): megvalósítva a 5–13. lépcső jóváhagyott terve szerint (TM-1…TM-8); modul: `python/cfa4_backlothub/task/README.md`; felület: `python/cfa4_backlothub/ui/`; mérés (jóváhagyva 2026-12-11): `CFA4-BACKLOTHUB-TM-8-MERES-2026-12-11.md`, szkript `scripts/dev/task-measure.py`.
- 6. lépcső (Production Dashboard): megvalósítva a jóváhagyott terv szerint (DB-1…DB-4); modul: `python/cfa4_backlothub/dashboard/README.md`; mérés: szkript `scripts/dev/dashboard-measure.py`.
- 7. lépcső (Search): megvalósítva a jóváhagyott terv szerint (SE-1…SE-3); modul: `python/cfa4_backlothub/search/README.md`; felület: `python/cfa4_backlothub/ui/search.py`; mérés: szkript `scripts/dev/search-measure.py`.
- Hátravan a 8. lépcső G4 kapuja előtt: REV-05 A/V-szinkron mérés és a CFA4-MIN gépen végzett mérés.

- `CFA4-BACKLOTHUB-G1-*.md`: funkcionális követelmények (27 jelentés + összefoglaló); `CFA4-BACKLOTHUB-NYITOTT-KERDESEK.md`, `…-NFR-JAVASLAT-…`, `…-SQL-OFFLINE-ELEMZES-…`, `CFA4-EVENT-FABRIC-001-ILLESZKEDES-…`: háttéranyagok; `v1-bench.sh`: a V1 mérés szkriptje.
