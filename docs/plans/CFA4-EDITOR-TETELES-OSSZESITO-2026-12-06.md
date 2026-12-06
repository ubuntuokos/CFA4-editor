# Tételes összesítő: CFA4-editor tároló, PR-ok, tervek, kód (jóváhagyásra)

Nem kerül PR-ba (R1.14a). Állapot: TERVEZET. Ellenőrizve GitHubon (`gh api`), 2026-12-06 ~15:00, `main` @ `f57c0347`. [E] = most ellenőriztem.

## 1. Ténylegesen a CFA4-editorban dolgoztak-e a szálak?
**Igen** [E]. A tárolóban 116 PR van (#1–#116); a szálak ágai (`claude/project-thread-*`, `claude/dts-uhd-*`, `claude/procodec-redline-import`, `cursor/gesture-*`, `gpu-interop/*`) mind itt vannak. A `main` 12-06-án is kap beolvasztásokat (#7, #8, #53, #54, #87). A régi tároló PR-számai (#2144 stb.) itt nem léteznek; az újraírt munkák új számon futnak.

## 2. Tervek a docs/plans-ban (main) [E]
| Terv | A `main`-en | Hol van, ha nem |
|---|---|---|
| CFA4-PROCODEC-002 | megvan | – (szövegjavítások hiányoznak, lásd 4.) |
| CODEC-BACKLOG (2026-10-27, PLAN) | megvan | #116 az állapotfelméréssel |
| ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001 | **nincs** | **#60** (nyitott, Ready) |
| ST 2098 IAB terv, ETSI TS 103 491 (DTS-UHD) terv | **nincs** | **#60** |
| SMPTE-GAP-001 | **nincs** | **#58** (nyitott, „behind”) |
| Cinepedia, mxf-st429, GDC, RAW-sorrend | **nincs** | senkinél; jóváhagyásuk nincs rögzítve |
| OpenUSD/PIXAR, DEV-CONTEXT-MODE, UNDO-STRUCTURE, REPO-GAPS | nincs | #112, #110, #108, #66 (más szálak) |

## 3. Kód a tervekhez képest
| Tétel | Állapot | PR / szál |
|---|---|---|
| PROCODEC WP0, 1a/1b, WP3 (EXR, DPX 12/16 bit, hiányzó képkocka), WP4 (HTJ2K, IMF HTJ2K, SigProp/MagRef), WP6/7 interlace, 11.1 RAW-protokoll, HEVC B-képek | **kész, a `main`-en** | régi tárolóból átjött |
| 10-IAB A–D újraírás (`conformance`, ST 2098-5 kiosztások, 19 zóna, Annex A) | **PR-ban** | **#70** (+ Gazda #71) |
| 11.2 REDline R3D import + engine-parancsok | **PR-ban** | **#68** (+ Gazda #69) |
| DTS-UHD B szint: isobmff / mpegts / smart-edit | **PR-ban** | **#62, #63, #64** (+ Gazda #65) |
| SD-04 sztereó 3D DCP | PR-ban, `blocked` | #59 |
| ISDCF-01…12, DCSS151, FIPS, ST430, PLAYOUT-VERIFY **kód** | **hiányzik (0)** | nincs szál; a #58/#59 beolvadása után kezdhető (sor: SD-01 → ISDCF-01 → …) |
| `art-cmd` import, Sony metaadat-olvasó, 11.3 | hiányzik | RAW-szál, #68 után |
| BRAW adapter | blokkolt (SDK fejlécek) | – |
| WP8 H.264 pro, WP9 HEVC maradék (SAO, 2-pass, 4:2:2), WP6 kvantálás | hiányzik | szabad kodek-sáv |
| FFV1 kódoló | hiányzik, §2.8 döntés kell | – |
| Cineon log-címke | valószínűleg kész (`eeee1040`), nem ellenőriztem részletesen | – |

## 4. Hiányzó szövegjavítások (md-ben jóváhagyásra, 3. lépés)
PROCODEC-002: Cinepedia-szakasz (a másik szál újraírt szövege kész), 10-IAB, 11.1/11.2 állapot, WP8/9; `camera-raw.md` „Order” még a régi (ProRes RAW az első); DTS-UHD „A” szint (SMART-CUT R2 120. sor, `codec-parity.md`, `gaps.md` G10, `patent-review.md`). Még egyik sincs a `main`-en [E].

## 5. Újraírás: kinél mi
1. **Beolvasztás (gazda):** #58, #59, #60, #62–64, #68, #70 (a sorrendet a Gazda-issue-k adják).
2. **Én (doksi):** a 4. rész javítási md-je jóváhagyásra → utána PR; Cinepedia/mxf-st429/GDC/RAW-sorrend csak István megerősítése után.
3. **ISDCF-01…12 + DCSS151/FIPS/ST430/PLAYOUT kód:** új szál, de csak a #58/#59 beolvadása után, egy PR egyszerre a `dcp-validate`-on.
4. **RAW (`art-cmd`, Sony):** a #68 után. **Kodek-sáv (WP8/9/6):** szabad, indítható.
