# Szövegjavítások jóváhagyásra: PROCODEC-002, camera-raw.md, DTS-UHD „A” szint (3. lépés)

Ez nem kerül PR-ba (R1.14a). Állapot: **TERVEZET**; István 2026-12-06-án elfogadta a javaslatokat („javaslatokat elfogadom rögzítsd”), de a konkrét szövegre kifejezett „jóváhagyva/mehet” kell (R1.2a). Jóváhagyás után egy docs-only PR viszi be, „Gazda: …” issue-val. Az ellenőrzés 2026-12-06-án a `main` @ `f57c0347` ellen történt.

## 1. CFA4-PROCODEC-002-2026-11-11.md

**1.1 Új szakasz a „## Véglegesítés (2026-11-23)” elé:** „Cinepedia-hivatkozások összevetése (2026-11-29, jóváhagyva)”. A szöveg változatlanul a `plan-proposals/procodec002-cinepedia-szakasz-2026-12-06.md` „Beillesztendő szöveg” része (10 tétel, régi PR-számok nélkül). [E: a tervben ma nincs „Cinepedia”.]

**1.2 Új alszakasz a Véglegesítés végére: „Állapot 2026-12-06 (CFA4-editor)”**
- Kész a `main`-en: WP0, 11.0, 1a/1b, WP3 (EXR, DPX export, hiányzó képkocka figyelmeztetés), WP4 (HTJ2K, IMF App 2E, SigProp/MagRef), WP6/7 interlace, 11.1 RAW-protokoll és engine-parancsok, WP9 HEVC B-képek (#2049 az új tárolóban beolvadt).
- PR-ban: 10-IAB A–D újraírva (#70), 11.2 REDline import (#68), DTS-UHD B szint (#62, #63, #64).
- A régi tároló (CinemaFundArchitecture4) megszűnt; a régi PR-/issue-számok (#2007, #2011, #2023, #2144, #2147…) nem hivatkozhatók.
- Hozzáadott hivatkozások: ISDCF-DOCS-001, DCSS151-001, DCI-FIPS-001, ST430-001, PLAYOUT-VERIFY-001 (#60), SMPTE-GAP-001 (#58): a 10. munkacsomag és az 5a. a hozzájuk tartozó ISDCF-01…12 csomagokra mutat; az `ISDCF-12` a lejátszás-ellenőrzés.
- DTS-UHD: a 10. munkacsomag új pontja „DTS-UHD (ETSI TS 103 491) B szint: felismerés és átengedés, dekódolás döntésre vár” (lásd 3.).
- WP8 (H.264 pro) és WP9 maradék (SAO, 2-pass, 4:2:2): állapot „szabad, indítható”.

**1.3 11. munkacsomag, sorrend:** a `procodec-raw-sorrend-2026-11-28.md` szerint 11.1 → REDline → BRAW (a fejlesztői SDK fejlécei után) → Sony/Canon csak metaadat/proxy; ARRI `art-cmd`, ha az ARRI-út megjön. **A ProRes RAW natív dekóder kimarad** (nincs nyilvános specifikáció, tiszta szoba). Átvitel: csövön (stdin/stdout), mert a megosztott memória `unsafe`-ot kívánna (ADR 0001); a `GetFrame.proxy` mérsékli a költséget.

## 2. docs/camera-raw.md

- „Order” (44–52. sor) cseréje: 1. 11.1 adapterprotokoll és mock (kész); 2. REDline import (11.2, #68) és `art-cmd` import; 3. BRAW adapter a 11.1 után, SDK-fejlécek függvényében; 4. Sony/Canon metaadat és proxy.
- A ProRes RAW sor (19. sor) célja „native (11.4)” → „metaadat/proxy/külső eszköz; natív dekóder kihagyva (tiszta szoba)”.
- Az „11.4” hivatkozás törlése vagy „kihagyva” jelölése.

## 3. DTS-UHD „A” szint (csak szöveg, kód nélkül)

- **CFA4-SMART-CUT-RENDER-R2.md, 6. Kockázatok 1. pont:** „a TrueHD és a DTS:X belső szerkezete nincs nyilvánosan specifikálva” → a DTS:X (ExSS-hordozású, privát metaadat) maradhat; kiegészítés: „A **DTS-UHD** bitfolyamát az ETSI TS 103 491 leírja; felismerése és átengedése B szinten tervezett (DTS-UHD-1…3 PR-ok), dekódolása döntésre vár.”
- **docs/codec-parity.md:** új sor: „DTS-UHD (ETSI TS 103 491): felismerés és bitstream-másolás tervezett (B szint); dekódolás döntésre vár”.
- **docs/gaps.md G10:** ugyanez egy új sorként.
- **docs/patent-review.md:** új sor „DTS-UHD (ACE, XLL, objektumhang)”, eredmény: függőben.
- Megjegyzés a DCP-VALIDATION felé (nem nyúlunk a fájljaihoz): DTS-UHD/DTS-HD/AC-3 hangsáv DCP/IMF track fájlban nem megengedett.

## 4. Ami szándékosan kimarad
- CINECERT 2.3 tényhiba (249., 301., 324., 520. sor): a CINECERT-gazda dolga; ez a PR nem nyúl hozzá.
- A Cinepedia-, mxf-st429-, GDC- és RAW-sorrend mdk külön „docs/plans” bevitele: István egyenkénti megerősítése után.

## 5. Jóváhagyandó
„Jóváhagyva” vagy „mehet”: az 1–3. rész szövege így, egy docs-only PR-ban.
