# CFA4-editor: tervek és megvalósítás ellenőrzése (2026-12-06)

Állapot: JELENTÉS jóváhagyásra (nem PR, nem a docs/plans-ban). Nincs kód- vagy tervmódosítás.

## 1. Dolgoztunk-e a CFA4-editor repóban?
Igen, de közvetve. A CFA4-editor az új tároló (létrehozva 2026-12-04, PR-számozás 1-ről újraindult, ~3840 commit az örökölt előzménnyel). A DV/DVCPRO, LCEVC és LTC/MTC munka a régi CinemaFundArchitecture4 tárolóban folyt; az előzmény átkerült, a régi PR-ok (#388, #583, #918, #1282 stb.) az újban nem léteznek (404).

## 2. Megvalósítás a main-ben (ellenőrizve a kódban)
| Terület | Állapot |
|---|---|
| DV-1..DV-4 (crates/dv: decode, DVCPRO50/HD pro.rs, audio, type-1 AVI, subcode timecode) | MEGVAN |
| DV-5a (DV25 kódoló, encode.rs) | MEGVAN (3bae118e) |
| DV-5b (export: Format::Dv MOV + raw .dv/.dif, hang, kezdő időkód) | HIÁNYZIK: a main-ben nincs crates/export/src/dv_out.rs; a két patch (/mnt/project-files/dv5b/) a jelenlegi main-re már nem alkalmazható (Cargo.lock, export/lib.rs, settings.rs, codec-parity, file-format-parity ütközik) |
| LCEVC-1 (detektálás, crates/lcevc) | MEGVAN |
| LCEVC dekódolás (CB-17.2, LCEVCdec 4.3.1 port) | MEGVAN, más szál munkája |
| TC-1..TC-8 (crates/tcsync, tcsync-io, serve, Qt, ltc_read, varispeed) | MEGVAN |

## 3. Tervek a docs/plans-ban
| Terv | docs/plans | Megjegyzés |
|---|---|---|
| LTC/MTC időkód-szinkron | VAN: TIMECODE-SYNC-LTC-MTC-2026-11-11.md | megfelel a megvalósításnak (TC-0..TC-8) |
| DV/DVCPRO megvalósítási terv (DV-1..DV-5, jóváhagyva 2026-10-30) | HIÁNYZIK | csak claude.ai artifact volt (S4L1E6XHRCwHq1ZcaRcgCY), a repóban soha nem szerepelt |
| LCEVC terv (LCEVC-1 detektálás, dekód a szabadalmi válaszig) | HIÁNYZIK | ugyanabban az artifactban; csak CODEC-BACKLOG* és FFMPEG-9.1-001 említi |
| rust-av / codec-hiányfelmérés (film…craft-avi, oxideav, rawler, licenc) | HIÁNYZIK | artifact Mm3JWqkz3KUQGTRqLRwU7B |
| DV-5b terv (export) | HIÁNYZIK | csak a patch-ek és a memória-jegyzet |

## 4. Javaslat a pótláshoz (jóváhagyásra, md fájlban, PR nélkül)
1. CFA4-DV-001 terv újraírása: DV-1..DV-5b, tényleges állapottal, licenc-döntésekkel (libdv LGPL, DV-3 FFmpeg-port kivétel, nincs Chroma::C411).
2. CFA4-LCEVC-001 terv: LCEVC-1 detektálás + a későbbi CB-17.2 dekóder állapota, V-Nova szabadalmi/FRAND kérdés.
3. Rövid rust-av/codec-felmérés újraírása (csak a döntések: rust-av nem illik, crate-lista).
4. DV-5b újra-implementálása friss main-ből (a patch-ek alapján kézzel), terv jóváhagyása után; utána kész PR + "Gazda: …" issue.

Megjegyzés: a repóban már nyitott PR-ok pótolnak más hiányzó terveket (pl. #66 REPO-GAPS-001, #112 OpenUSD/PIXAR), ezért az átfedést ne duplázzuk.
Szabály: R1.14a szerint a terv először csak md-fájl, jóváhagyás után kerül a docs/plans-ba; R1.1/R1.2a szerint kódot (DV-5b) csak kifejezett „jóváhagyva"/„mehet" után írok.
