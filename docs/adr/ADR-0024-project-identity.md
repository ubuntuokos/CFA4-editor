# ADR 0024: stabil projektazonosító

**Állapot:** elfogadva (István, 2026-12-28, CFA4-AGENTIC-INTELLIGENCE-001, D-2 és D-3).

## Döntés

A `.fcproj` `project.project_uuid` mezője (UUIDv7) azonosítja a projektet. A projektmemória és minden
projekthez kötött tár ehhez kötődik; név és útvonal soha nem azonosít.

| Helyzet | Azonosító |
|---|---|
| Új projekt, sablonból vagy demóból indított projekt | létrehozáskor kap újat |
| A v26 előtti fájl | az első mentéskor kap |
| Mentés, automatikus mentés, visszaállítás, visszavonás | változatlan |
| Mentés másként egy másik fájlba | új |
| Másolat mentése, kijelölés exportja, Project Manager másolata | a másolat újat kap |
| Sablon | nincs azonosítója |

A fájlból érkező, nem UUID alakú értéket a betöltő eldobja. A mezőt parancs nem írhatja át.

## Következmény

- A `.fcproj` sémaverziója emelkedik, hogy a régebbi build ne dobja el a mezőt mentéskor.
- Ha a felhasználó a fájlt a CFA4-en kívül másolja le, a két fájl azonosítója egyezik. Ennek
  felismerése és a „áthelyezés vagy másolat” kérdés a projektmemória-nyilvántartással együtt készül el.
