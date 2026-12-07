# CFA4-DVD-PULLDOWN-004 — soft 3:2 pulldown a DVD-Video exportban

**Állapot:** JÓVÁHAGYVA (István, 2026-12-07), REKONSTRUKCIÓ, ellenőrizendő. A jóváhagyott eredeti szöveg (régi tároló, #2080 „jóváhagyott terv CFA4-DVD-PULLDOWN-004") nem maradt meg; ez a változat a mainen lévő kódból, tesztekből és a `CFA4-DVD-MENU-001-1.0.md` D4 fázisából készült. Ami nem olvasható ki ezekből, azt `ELLENŐRIZENDŐ` jelöli; tény nincs kitalálva. A megvalósítás a mainen van (D4, `5af391d1`, 2026-12-06), tehát a terv utólagos dokumentáció.

## 1. Cél

23,976 fps (24000/1001) progresszív filmanyag DVD-Video lemezre úgy, hogy a kép és a hang a film ütemében marad, a lejátszó pedig a `repeat_first_field` jelzők alapján 59,94 mezőt/s-ot mutat (soft 3:2 pulldown), nem előre kikevert (hard) mezőkkel. Alapértelmezés: kikapcsolva; a kimenet `dvdPulldown` nélkül változatlan.

## 2. Illeszkedés

- A `CFA4-DVD-MENU-001-1.0.md` **D4 – Pulldown, időkód** fázisa (repeat_first_field a VOBU-időtartamban, STC-megszakadás a cellakategóriában, DTS/MPEG hang-attribútumok, `vob_a_stp_ptm` hanghézag), #277.
- A D4 a T-STD (#1753/#1857) után jobb, mert a VOBU-időtartam és a puffermodell egymásra hat (DVD-MENU-001 §).
- ELLENŐRIZENDŐ: hogy az eredeti terv önálló dokumentum volt-e, vagy a DVD-MENU-001 kiegészítése.

## 3. Viselkedés (a kódból)

| Elem | Szabály | Hely |
|---|---|---|
| Beállítás | `dvdPulldown`: `off` (vagy üres) / `soft`; más érték névvel elutasítva | `crates/export/src/lib.rs`, `crates/engine/src/export_tools.rs` |
| Feltétel | csak `format = mpeg2`, `mpeg2Container = dvd`, mezősorrend progresszív | `ExportSettings::validate` |
| Képfrekvencia | csak 24000/1001; az NTSC lemez 29,97 fps-es időzítésű | `mpeg_out::dvd_picture` |
| Kódolás | `pulldown_flags(index)`: 2-3-2-3 ütem megjelenítési sorrendben, (tff, rff) = (1,1), (0,0), (0,1), (1,0); négy film-kép = tíz mező | `crates/mpeg2v/src/encode/mod.rs` |
| Kódoló kapu | a `pulldown` bekapcsolása 25 fps-en vagy mezős kódolásnál hiba | `Encoder::new` |
| Idő | a kép sorszámához tartozó idő 90 kHz-en: `pulldown_ticks(n)`, mezőnként 1501,5 tick | `mpeg_out.rs` |
| Lemezstruktúra | a VOBU-, cella- és címidő a megjelenített mezőket számolja (egy ismételt mező fél képidő) | `crates/dvd/src/nav.rs` |
| GOP | alapértelmezés 12, a puffer miatt legfeljebb 14 kép (35 mező) | `export/src/lib.rs` |
| Hang | STC-megszakadást jelző cellakategória; DTS (0x88+n) hang-attribútum; a DSI `vob_a_stp_ptm` hanghézag nincs írva | `crates/dvd/src/lib.rs` |
| Felület | Qt export panel: „Pulldown (3:2)": Off / Soft (23.976 fps film), csak DVD-konténernél engedélyezett, `export.dvdPulldown` | `python/cfa4_qt/panels/export.py` |

## 4. Elfogadás (a meglévő tesztekből)

- `soft_pulldown_flags_follow_the_cadence_in_display_order` (mpeg2v): ütem GOP-határon és B-képekkel is; 8 kép = 20 mező.
- `pulldown_is_refused_where_it_cannot_work` (mpeg2v): 25 fps és mezős kódolás elutasítva; kikapcsolva nincs ismétlés.
- `a_dvd_with_soft_pulldown_codes_film_pictures_and_counts_the_displayed_fields` (export): képfrekvencia 24000/1001, rff-ütem, a PGC lejátszási ideje a megjelenített mezőkből; ffprobe-ellenőrzés, ha van.
- `the_dvd_pulldown_parameter_is_checked` (engine); Qt-teszt a panel állapotáról (`test_qt_gui.py`).

## 5. Ismert hiányok

- A DSI hanghézag (`vob_a_stp_ptm`) nincs írva.
- Hard pulldown és fordított telecine (IVTC) nincs a tervben; az IVTC külön, a render-terv G-15 hiánya (`F0-capability-gap-matrix.csv`).
- PAL/25 fps és más képfrekvenciák pulldown nélkül mennek.
- ELLENŐRIZENDŐ: az eredeti terv elfogadási feltételei, a mért (referenciagépen) lejátszóteszt, és hogy fizikai lejátszó-tesztet írt-e elő (R1.15, `deferred-physical-tests.md`).
