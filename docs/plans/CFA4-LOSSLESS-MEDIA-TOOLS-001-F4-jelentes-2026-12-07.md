# CFA4-LOSSLESS-MEDIA-TOOLS-001 – F4 jelentés (jóváhagyásra, 2026-12-07)

Ág / PR: `claude/project-thread-tdup9c`, draft PR #114 (CFA4-editor). Beolvasztás: a gazda.

## 1. Kész
| Elem | Állapot | Ellenőrzés |
|---|---|---|
| K1 `ranges`, `joinOutput` (MP4/M4V/MOV, `cfa4_isobmff::concat`) | kész | `smart_cut_ranges_tests.rs` (3 új teszt), `concat_keeps_every_sample_and_what_each_part_presents`; a join minden mintát visszaolvas és ellenőriz |
| §7 felülírás-megerősítés (`"overwrite": true`) | kész | tesztek a batch- és join-úton; "nothing was written" előellenőrzés |
| K6 marker CSV/EDL import-export | kész | `segment_io_tests.rs` |
| K7 Export Frame (WebP veszteségmentes, JPEG minőség, méret) | kész | `keyboard_tests.rs`, still.rs tesztek |
| K14 fejezetek a Smart Cut kimenetben (MP4) | kész | `the_cut_carries_the_chapters_that_start_inside_it_shifted` (ffprobe-orákulum) |
| Fordítás | kész | 31 katalógus, `test_qt_translations.py` 99 teszt zöld; a 34 saját szöveg lefordítva |

## 2. Nem kész / korlát
1. **MKV és konténerek közötti fejezetek (K14)**: az engine-ben nincs MKV Smart Cut parancs; ez a Smart Cut R2 projekthez tartozik, ezért itt nem valósítható meg. Dokumentálva, nem implementálva.
2. **Join csak MP4/M4V/MOV**: más konténerhez a R2 bekötése kell.
3. **Teljesítménymérés a referenciagépen**: nem történt meg.
4. **Licenc**: a WebP kódolás az `image` crate `webp` funkciójával (image-webp, MIT/Apache) veszteségmentes módban; `cargo deny check licenses` a CI-ben fut. Jogi felülvizsgálat a tulajdonos feladata (D13).
5. **Nem futott itt**: a teljes workspace-teszt, a Qt/mypy/pytest helyi futtatása (nincs PySide6); a nehéz CI-kapuk a `cfa4-full-validation` címkével indulnak.
6. 23 fordítatlan szöveg más projektekhez (gesztus/vezérlőfelület) tartozik, a katalógusonként 55 hiányos szöveg határ alatt vagyunk.

## 3. Javaslat
A PR átadható a gazdának, ha a CI zöld; a `cfa4-full-validation` címke kérése a gazdától/tulajdonostól. A 2–3. pont külön jóváhagyott lépés.
