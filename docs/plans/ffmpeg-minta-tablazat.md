# Valódi minták az FFmpeg-archívumban (2026-11-23)

Forrás: https://samples.ffmpeg.org/ (az `archive/video` és `archive/audio` csak a 2009-es régi gyűjtemény: nincs benne egyik cél-kodek sem; a teljes lista: `allsamples.txt`). A repó szabálya: mintát nem commitolunk, a tesztek `target/fixtures/fate/...` alól opcionálisan olvasnak (AGENTS.md: nagy bináris nem kerül a repóba). A samples.ffmpeg.org-on nincs kifejezett licenc, ezért csak helyi/opcionális letöltés javasolt.

| Kodek | Minta (https://samples.ffmpeg.org/...) | Méret | Repó-állapot |
|---|---|---|---|
| HYMT | nincs | | csak szintetikus |
| ATRAC9 (.at9) | nincs | | csak szintetikus |
| CRI HCA | nincs | | csak szintetikus |
| EVC | nincs | | xevd-orákulum |
| LCEVC | nincs | | orákulum |
| AVS3 multi-slice | nincs | | uavs3d-orákulum |
| RealAudio Lossless (RALF) | real/AC-ralf/Wonderful_RA10_Lossless_706K_30s.rm | 2,9 MB | nincs dekóder a repóban (backlog: Matroska hiánylista) |
| QDMC | A-codecs/QDMC/rumcoke.mov, slick.mov (kb. 780 KB), tidemo1-24bit-rle.mov (3,9 MB); mov/qtaudio/surge-2-16-B-QDMC.mov (39 KB) | | nincs dekóder (a qdm2 csak QDM2/QDCA) |
| Indeo 4 | V-codecs/IV41/indeo41.avi (13 MB), indeo4-avi/volcano.avi, mario001.mov (1,7 MB), crashtest.avi (5 MB), 00186002.avi (94 MB) | | indeo41-partial.avi már van helyben; B-keret: nincs ellenőrzött minta, a fájlokat még meg kell nézni |
| Indeo 5 | V-codecs/IV50/ (indeo5.avi 177 KB, sample.avi, wigout.avi, higovdemo.avi stb.) | | Educ_Movie_DeadlyForce.avi már van |
| Sofdec (.sfd) | game-formats/sfd/ (Chu2CM.sfd 1,1 MB, vt_cut.sfd 1,5 MB, stl_ten_1_big.sfd, nfl2k1_gb_mia_2.sfd, fzero-gx, resident-evil-4/cvx, sonic-adventure-2, starfox-assault) | | nincs demuxer |
| TPG | nincs | | |
| PSP PMF | playstation/gameboot*.PMF (238-516 KB), Gaara10sec.pmf, sting.pss; PSMF/EV01_01_0500D.PMF (1,7 MB) | | nincs demuxer |
| HVQM | nincs | | |
| MPEG-H 3D Audio | A-codecs/MPEGH3D/mpeg-h_3d_audio_mhm1_sample.mp4 | | |
| EVS, AC-4 | nincs | | |
| Huffyuv v1 / klasszikus | V-codecs/HuffYUV/yuv_v1.avi (906 KB), rgb_v1.avi (1,5 MB), huffyuv.avi (1,8 MB), cons-huffyuv.avi, yuv_pred{left,grad,med}.avi, rgb_pred*.avi, rgb24_interlaced.avi; archive/video/huffyuv/hfyu_small.avi | | a v1 klasszikus táblák nem támogatottak (Error::Unsupported) |

## Az István-féle 672x432 HFYU AVI
A fájl 5 120 000 bájt (pontosan 5000 KiB, vagyis valószínűleg csonka), MEncoder 2004, biBitCount 12, 174 bájt extradata: ez nem v1, hanem 4:2:0-s (12 bites) HFYU, amit a cfa4-huffyuv sem támogat (csak YUY2/RGB), az ffmpeg 6.1 pedig a táblaolvasásnál elbukik.

## Feliratok (archive/subtitles + sub/)
A repóban a PGS / DVB / DVD feliratokhoz csak folyamatcímke van (`crates/codecs/src/streams.rs`, `crates/mpegts`), bitmap-felirat dekóder nincs; a `crates/captions` szövegalapú.

| Típus | Minta (https://samples.ffmpeg.org/...) | Méret |
|---|---|---|
| PGS (HDMV) | sub/PGS/supsample.mkv; sub/PGS/Girl_With_The_Dragon_Tattoo_2:23:56.mkv; sub/BluRay/Subpictures_20.sup | 23 KB; 716 KB; 893 KB |
| PGS, nagy | sub/BluRay/title03_track2.sup | 36 MB |
| DVB bitmap | archive/subtitles/dvbsub/mpegts+h264++dvbsub+dvbtnorway_1.ts; ...topfield.rec; sub/dvbsub/DVBSUB-TEST-FILE_UK_PAL_SD_* (50-58 MB), 14-11-27_sample_DVBsub_multiple_langage_frenchTV.ts | 5 MB; 10 MB; 47-108 MB |
| DVD / VobSub | archive/subtitles/dvdsub/matroska+h264+ac3+dvdsub+NoDuration.mkv (32 KB), ...dsmux.mkv (1,4 MB), ...reddwarf-vobsub.mkv (5,5 MB), mpeg+mpeg2video+ac3+dvdsub+Tr_Plan.vob (512 KB); sub/largeres_vobsub.mkv | |
| MP4 mp4s (VobSub MP4-ben) | archive/subtitles/mp4s/mov+h264+aac-sac3+mp4s+ETERNAL_cut.mp4 | 7 MB |
| tx3g | archive/subtitles/tx3g/...jfb_podcast...m4a | 16-32 MB |
| DVB szöveges | sub/dvbtextualsubtitles.ts | |
| CEA-608/708 | sub/atsc-cea-708-dtvcc-and-cea-608.ts; MPEG2/subcc/orig-sn-0311.cnn.scc | |
| ARIB | MPEG2/subcc/arib-captions.ts | |
| Teletext, TTML, EBU-STL | nem találtam névre | |
