# Task Management (BacklotHub 5. lépcső, G2-05)

Feladatok, hozzárendelések, függőségek, ismétlődés, megjegyzések, előzmény; a státuszt a Workflow Engine (4. lépcső) viszi (`task_default` folyamat).
A felület külön PySide6-program: `cfa4-backlothub-qt` (`python/cfa4_backlothub/ui/`, #54), a `backlot.open` paranccsal indítható.

## Táblák (migráció 0006)
`person` (#53), `task_type`, `task`, `task_assignment`, `task_dependency`, `task_recurrence`, `comment`. Adatbázis-triggerek: BL201 produkcióközi hivatkozás,
BL202 elemtípus-eltérés, BL203 részfeladat-mélység (legfeljebb 3) és kör, BL204 függőségi kör (produkciónkénti tanácsadó zár).

## Parancsok
`backlot.person.create|update|retire|list`; `backlot.task.create|bulk_create|update|retire|delete|get|list|history`, `backlot.task.type.list`,
`backlot.task.assign|unassign`, `backlot.task.dependency.add|remove`, `backlot.task.recurrence.create|update|stop|materialize|list`;
`backlot.comment.add|edit|retire|list`; a folyamat generált átmenet-parancsai `backlot.task.<átmenet>` (make_ready, start, submit, approve, request_changes, omit);
`backlot.open` (a felület indítása).

## Hibakódok
`TASK_NOT_FOUND`, `TASK_TYPE_NOT_FOUND`, `TASK_CROSS_PRODUCTION`, `TASK_TYPE_MISMATCH`, `TASK_SUBTASK_DEPTH`, `TASK_DEPENDENCY_CYCLE`, `TASK_DATES_INVALID`,
`TASK_IN_USE`, `RECURRENCE_RULE_INVALID`, `RECURRENCE_NOT_FOUND`, `COMMENT_TOO_LONG`, `COMMENT_NOT_FOUND`, `PERSON_NOT_FOUND`, `PERSON_IN_USE`.

## Eltérések a G2-05-től / a 5–13. lépcső tervétől
- A migráció száma 0006 (a 0005 foglalt).
- Az alapfolyamat a „nincs nyitott részfeladat” feltételt `not any(has_children_in_state planned/active/on_hold)` alakban használja, hogy az elhagyott részfeladat késznek számítson; az `all_subtasks_in_state` feltétel is regisztrált.
- Kiegészítő parancsok: `backlot.task.type.list`, `backlot.task.recurrence.list`.
- `task_type.default_workflow_code` csak tárolt beállítás: egy célhoz egyszerre egy aktív folyamat van.
- Az elemválasztó az új feladat párbeszédben későbbre marad.

## Mérés
`scripts/dev/task-measure.py --profile S|L`. A jegyzőkönyv jóváhagyva (`docs/plans/backlothub/`), a CFA4-MIN végső mérés nyitva.
