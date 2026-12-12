# Production Dashboard (BacklotHub 6. lépcső, G2-06)

Élő összesítések a többi modul táblái fölött; saját adat csak a mentett nézet (`dashboard_layout`, migráció 0007, nem auditált megjelenítési beállítás).

## Csempék (`tiles.py`)
`production.overview`, `production.status`, `milestones.upcoming`, `tasks.matrix`, `tasks.overdue`, `tasks.due_soon`, `tasks.mine`, `entities.progress`, `changes.recent`.
Minden csempe `data` és `drill` párt ad; a `drill` a `backlot.task.list` paramétere, amely pontosan a számolt rekordokat listázza (a tesztek az egyezést őrzik).
„Lejárt” egy helyen van definiálva: a `backlot.task_overdue` SQL-nézet.

## Parancsok
`backlot.dashboard.tiles|tile|summary|changed`, `backlot.dashboard.layout.list|save|delete|set_default`. Egy csempe hibája csak azt jelöli (`DASHBOARD_TILE_FAILED`), a többi marad.
`backlot.dashboard.changed` az audit lánc végének `seq`-jét adja (egy sor): változatlan `seq` esetén a felület nem számol újra.

## Hibakódok
`DASHBOARD_TILE_UNKNOWN`, `DASHBOARD_TILE_FAILED`, `DASHBOARD_LAYOUT_INVALID`, `DASHBOARD_LAYOUT_NOT_FOUND`, valamint `PRODUCTION_NOT_FOUND`, `PERMISSION_DENIED`, `INPUT_INVALID`.

## Eltérések a G2-06-tól
- Az alapnézetek („Áttekintés”, „Produkció”) nem migrációban vannak (a nézet személyhez kötött), hanem a kódban; a személy saját nézete felülírja őket.
- Kiegészítő parancs: `backlot.dashboard.changed` (a G2-06 6. szakasz változásfigyelése). A `backlot.task.list` új szűrői: `due_from`, `open`.
- A csempék sorban töltődnek (nem párhuzamosan): az összes együtt ~30–115 ms, a párhuzamosítás nem indokolt.
- A „Legutóbbi változások” csempe az utolsó 200 000 audit eseményben keres (korlátos).
- A nézetszerkesztő felület (csempék áthelyezése) nincs; a nézet a parancsokkal menthető. Az alap csempék rajzolása QPainter (diagrammodul nincs, G2-06 2.).
- A `tasks.matrix` és az elemenkénti nézete csak elemhez kötött feladatot számol a sorokban.

## Felület
`python/cfa4_backlothub/ui/dashboard.py`: Áttekintés és Műszerfal fül, kézi és 60 másodperces frissítés (változásjelzéssel), lefúrás a feladatlistába.

## Mérés
`scripts/dev/dashboard-measure.py --profile S|L`; PERF-05 teljesül a helyettesítő gépen, a CFA4-MIN mérés nyitva.
