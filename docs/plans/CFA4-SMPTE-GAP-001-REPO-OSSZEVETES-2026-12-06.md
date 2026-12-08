# Terv–tároló összevetés: ubuntuokos/CFA4-editor (2026-12-06)

Cél: mielőtt bármi készül a CFA4-editor tárolóban, megnézni, mi van meg a tervekből. Csak olvastam, kódot nem írtam. A tároló sekély klón (1 commit mély), a korábbi PR-történetet nem láttam.

## Összegzés

A régi tároló (`cfa4-video-editor/CinemaFundArchitecture4`) nem érhető el (404). Az új tárolóban a CineCert-alap és a validátor megvan, de a SMPTE hiánypótlási terv és az SD-04 munka nincs benne. A régi PR-ok (#2139, #2150) itt nem léteztek, az itteni PR-számozás 55-nél tart.

## Megvan

| Elem | Hol |
| --- | --- |
| CineCert terv v2.3 | `docs/plans/CFA4-CINECERT-001-v2.3.md` |
| WP00 gap matrix | `docs/audit/CINECERT-WP00-GAP-MATRIX-2026-11-13.md` |
| PROCODEC-002 terv, DCP-VALIDATION terv | `docs/plans/CFA4-PROCODEC-002-2026-11-11.md`, `docs/plans/DCP-VALIDATION-2026-10-27.md` |
| CineCert-only kód: mxf-digest, VTFP, ISDCF, archiválás/átadás | `crates/cinema-pkg/` (`mxf_digest.rs`, `vtfp.rs`, `isdcf/`, `archive.rs`, `delivery.rs`) |
| Oracle-telepítő (asdcplib, Photon, Clairmeta), átvételi teszt | `xtask` (`cinema-oracles`), `crates/cinema-acceptance/` |
| Validátor, DCP, MXF, export crate-ek | `crates/dcp-validate`, `crates/dcp`, `crates/mxf`, `crates/export` |
| 3D olvasás: `MainStereoscopicPicture` a CPL-ben | `crates/dcp/src/cpl.rs`, `crates/engine/src/dcp_import.rs`, validátor tesztek |
| Felirat 2014-es névtér, `Zposition` | `crates/captions/src/dcst.rs` |
| VOLINDEX írás | `crates/export/src/imf_out.rs`, `crates/dcp/src/assetmap.rs` |

## Hiányzik

- **SMPTE hiánypótlási terv** (`CFA4-SMPTE-GAP-001`): nincs a `docs/plans/`-ben. A jóváhagyott szöveg csak a projektmappában van (`CFA4_SMPTE_D-Cinema_hianypotlasi_terv.md`).
- **SD-04 (3D DCP export)**: a `DcpStereo`, a `dcp_stereo` beállítás, a sztereó MXF-író (Stereoscopic Picture Sub-Descriptor, 2× mintavételi frekvencia) és a CPL-író `MainStereoscopicPicture` ága nincs meg. A kész munka 4 commitban a régi tároló `claude/project-thread-tfo7nn-sd04` ágán van, a konténerem helyi másolatában még megvan (21 fájl, +610/−45).
- SD-05 (zárt felirat sáv), az SD-06 3D-rész (`LoadVariableZ` írás) és SD-07..SD-11: itt sincs, ahogy a régi tárolóban sem volt.
- A CineCert WP-k egyenkénti ellenőrzése (WP01-A, WP08, WP09, WP13 stb.) még nem történt meg; fent csak a kód jelenlétét néztem.

## Eltér

- **Szabály R1.14a (2026-12-05)**: a terv először csak Markdown-fájl jóváhagyásra, PR nélkül; jóváhagyás után kerül változatlanul a `docs/plans/`-be. A régi tárolóban a terv PR-ban ment (#2139). Ezért a SMPTE tervet most nem teszem PR-ba.
- Az `AGENTS.md` itt rövid magra és `docs/rules/` részletekre van bontva; a CineCert v2.3 itteni példánya ezekre hivatkozik, és az „upstream” szót használja a márkanév helyett. Tartalmilag egyezik a projektmappa v2.3-mal.
- A régi tároló PR-hivatkozásai (#1340–#1359, #2139–#2150) érvénytelenek ebben a tárolóban.

## Javaslat

1. István jóváhagyja ezt az összevetést és a SMPTE terv átvételét (a terv szövege változatlan, csak a tároló-hivatkozások és a PR-számok frissülnek).
2. Jóváhagyás után a terv bekerül a `docs/plans/`-be, és a régi SD-04 commitokat átviszem erre a tárolóra friss `main`-ből (R1.5), külön PR-ban.
3. Utána SD-06 3D-rész, SD-05, majd P3.

