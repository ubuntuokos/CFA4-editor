# Production Calendar (17. lépcső, G2-17)

A naptár **réteges nézet** a feladatok, a mérföldkövek, az erőforrás-kivételek és a saját adatok (események, forgatási napok) fölött. Határidőt és mérföldkövet nem másol, a húzás a forrás saját parancsát hívja.

- **Migráció 0012:** `calendar_event` (helyi idő + IANA időzóna + UTC-határ az előszűréshez), `calendar_event_override` (egy előfordulás módosítása vagy elmaradása), `calendar_event_participant`, `calendar_event_link`, `shooting_day`; keresési oszlopok és trigram-indexek.
- **Ismétlés:** zárt RRULE-részhalmaz (FREQ, INTERVAL, COUNT, UNTIL, BYDAY, BYMONTHDAY, BYMONTH, BYSETPOS, WKST), lekérdezéskor kibontva, eseményenként legfeljebb 2000 előfordulás. Hatókör: `all`, `occurrence`, `following` (a sorozat kettéválik).
- **Ütközés:** olvasáskor számolt, mentést soha nem tilt: `event_overlap`, `participant_on_leave`, `shooting_on_holiday`, `participant_overload_day` (info).
- **Rétegek:** `deadlines`, `milestones`, `assignments`, `unavailability`, `events`, `shooting_days`; egy réteg hibája a többit nem viszi el (`CALENDAR_LAYER_FAILED`). Tartomány legfeljebb 366 nap és 20 000 elem.
- **Parancsok:** `backlot.calendar.layers|range|conflicts`, `.event.create|update|cancel_occurrence|retire|get|list`, `.event.participant.add|remove`, `.event.link.add|remove`, `.shooting_day.create|update|retire|list`.
- **Felület:** `ui/prodcal.py`, Naptár fül; nap, hét, hónap és erőforrás-idővonal `QPainter`-rel; húzás és dupla kattintás; az esemény húzása előtt `preview` kéri le az ütközéseket (semmi nem íródik), és ha van, megerősítést kér.

## Eltérések a tervtől és ami nincs benne (a gazdának és Istvánnak döntésre)

1. **Esemény és értesítés** (`event_invited/changed/cancelled`): nincs, mert az EF-R1 nincs a mainben; nem stub, hanem hiányzik.
2. **`expiries` réteg:** a dokumentummodul (14. lépcső) még nincs, ezért a réteg nincs regisztrálva.
3. **17-2 `.ics` export/import:** a terv szerint a G3 után, új függőséggel; nincs UI-gombja és nincs stub.
4. **CFA4-MIN mérés** (366 nap, 20 000 elem, 200 ismétlődő esemény) nem futott.
5. **Hivatkozás-fajták:** csak a meglévő `task_comment.SUBJECT_KINDS` (`task`, `entity`, `production`).
6. **Áthelyezett előfordulás:** legfeljebb ±7 nap az eredetitől; `occurrence` hatókörnél csak cím, helyszín és idő módosítható; a `all` hatókör elhagyja a sorozatból kiesett felülbírálásokat.
7. **Húzás előnézete:** `backlot.calendar.event.update` `preview=true` paraméterrel a tranzakciót visszagörgeti, és csak az ütközéseket adja vissza.
8. **Szabadság felirata** csak az érintett személynek látszik (`planning.calendars.exception_view`).
