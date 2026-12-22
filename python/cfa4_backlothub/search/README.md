# Search (BacklotHub 7. lépcső, G2-07)

Szabad szöveges keresés és zárt szűrőnyelv az 1–6. lépcső objektumai fölött: produkció, szervezet, elem, feladat, megjegyzés, személy. Saját adat csak a mentett keresés (`saved_search`, migráció 0008).

## Szöveg (migráció 0008)
- Kiterjesztések: `unaccent`, `pg_trgm`. Konfigurációk: `backlot_hu` (magyar szótövezés, ékezettel – a toldalékot az ékezetes végződésekből vágja le: *vízesésnél* → *vízesés*), `backlot_en` (angol, ékezetmentesítve), `backlot_fold` (minden szó pontosan, ékezetmentesen: az ékezet nélkül gépelt keresés is megtalálja).
- Generált `search_vector` oszlop + GIN index a hat táblán (kód A, név/cím B, leírás C súly); `backlot.f_norm(text)` (IMMUTABLE kisbetű + ékezetmentesítés) fölött trigram GIN index a kódokon és neveken.
- Illesztés: `websearch_to_tsquery` mindhárom konfigurációval; 4 karakternél rövidebb szöveg a szavakon belül (`LIKE %…%`), hosszabb előtagra és elütéstűrően (`word_similarity ≥ 0,5`). Rangsor: `ts_rank_cd` + trigramhasonlóság, holtverseny az id szerint.
- Kivonat (`ts_headline`) csak az oldal találataira; a találatot `[[` `]]` jelöli (a felület escape-eli, a tárolt szöveg nem lesz jelölőnyelv).

## Szűrőnyelv (`filters.py`, `registry.py`)
`{"all": [...]}` / `{"any": [...]}`, levél: `{"field", "op", "value"}`. Mezőt és műveletet csak a nyilvántartás (`registry.py`) ad; az érték mindig kötött paraméter. Műveletek: `eq ne in lt le gt ge between contains is_null under linked_to`; relatív dátum: `today`, `today+7d`. Korlát: mélység 5, 50 feltétel, `in` legfeljebb 100 érték, szöveg 500 karakter (`SEARCH_FILTER_TOO_COMPLEX`); 5 s `statement_timeout` (`SEARCH_TIMEOUT`).
A feladat „lejárt/nyitott/enyém” mezői ugyanazt jelentik, mint a `backlot.task.list` és a műszerfal (egy definíció; a tesztek az egyezést őrzik).

## Láthatóság
Minden produkcióhoz kötött sor csak a produkció tagjának látszik (a feltétel az SQL része). A szervezet és a személy M1-ben mindenkinek látszik; produkció megadásakor a hozzá tartozóra szűkül.

## Parancsok
`backlot.search.query` (szöveg, típusok, `where`, `sort`, `limit` ≤ 100, `after`, `facets`), `.types`, `.related` (szülő, gyerekek, linkek, feladatok, megjegyzések), `.saved.list|save|delete|run`.
Hibakódok: `SEARCH_QUERY_INVALID`, `SEARCH_FIELD_UNKNOWN`, `SEARCH_OPERATOR_INVALID`, `SEARCH_FILTER_TOO_COMPLEX`, `SEARCH_TIMEOUT`, `SEARCH_TYPE_UNKNOWN`, `SAVED_SEARCH_NOT_FOUND`.
Mentett keresés: saját vagy a produkció tagjainak megosztott; a megosztott létrehozása/módosítása/törlése auditált, a saját nem. Ha egy későbbi változat kivesz egy mezőt, a keresés listázható és szerkeszthető marad (figyelmeztetéssel), futtatása `SEARCH_FIELD_UNKNOWN`.

## Új típus felvétele (SE-3, a későbbi lépcsőknek)
`registry.register_type(SearchType(...))`; a típust adó lépcső maga hozza létre a `search_vector` oszlopot és az indexeket. A 8. (asset) és 11. (betöltés) lépcső SE-4 feladata az újravizsgálat.

## Eltérések a G2-07-től
- A találatlap kurzora ofszet alapú (átlátszatlan, legfeljebb 10 000): a rangsor nem kulcsolható, a rangsor változása két oldal között elférhet.
- A `backlot.task.list` nem épül át a szűrőnyelvre; helyette a tesztek igazolják, hogy a szűrők ugyanazt a halmazt adják, mint a feladatlista paraméterei.
- A magyar szótövezés ékezetet igényel; ékezet nélkül gépelt szó a pontos szóalakot (`backlot_fold`) és a trigram/előtag utat találja meg.
- Szűrőszerkesztő felület nincs; a felület három kész feladatszűrőt (nyitott, lejárt, enyém) és a mentett keresést adja, a teljes `where` a parancsokkal használható.

## Felület
`python/cfa4_backlothub/ui/search.py`: „Keresés” fül (Ctrl+K), típusválasztó, facet-számok, kivonat, kapcsolódók, mentett keresések; a találat a feladatlistában vagy a műszerfalon nyílik meg.

## Mérés
`scripts/dev/search-measure.py --profile S|L` (PERF-04: ≤ 500 ms); a CFA4-MIN mérés nyitva (R1.14b: a jegyzőkönyv a BacklotHub tervfájl fejezete lesz).
