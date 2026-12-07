# CFA4-editor tároló-ellenőrzés és hiánylista (2026-12-06)

**Állapot:** JÓVÁHAGYVA (István, 2026-12-06). A szöveg a jóváhagyott md változatlan tartalma; csak ez az állapotsor változott (R1.14a).

## 1. Dolgoztunk-e ebben a tárolóban?
Igen. `ubuntuokos/CFA4-editor`: első commit 2026-10-23, utolsó 2026-12-06 (f57c0347, #87 beolvasztva).
- 4167 commit (ebből ~2867 Claude, ~1170 István/ubuntuokos), 117 PR (101 nyitott issue/PR), 78 ág.
- A Qt6 GUI munka is itt van: `python/cfa4_qt/` 580 commit; a `docs/qt-parity.md` 94 ✅ sor, a maradék 6 sor 🟡: 1.9, 1.10, 5.5 (kézi/halasztott, István 2026-11-23 döntése szerint), 6.22, 6.23 (MG5, részben kész).
- A régi tároló (`CinemaFundArchitecture4` / `cfa4`) már nem érhető el; ebből a tárolóból a története a commitokban megvan (a #1650-es, #831, #865 stb. hivatkozások a régi számozásból valók).

## 2. A tervek a `docs/plans/`-ban
A `main`-en 127 fájl van a `docs/plans/`-ban (köztük `CFA4-QT6-FINISH-001.md` FINAL 1.4, `CFA4-QT6-UI-ELEMZES-001-0.1.md`, `CFA4-PARITY-G7-2026-11-20.md`). A VISION.md, az AGENTS.md és a docs/coordination.md létezik.

### 2.1 A `main`-ről hivatkozott, de hiányzó terv-fájlok
| Fájl | Hivatkozás | Állapot |
|---|---|---|
| `CFA4-OPENUSD-SOURCEBUILD-001-0.1.md` | `docs/architecture.md`, `workers/usd-probe/README.md` | pótolja a #112 (nyitott) |
| `CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md` | `docs/audit/…S2-AUDIT…` | pótolja a #112 (nyitott) |
| `CFA4-CFA3-CREATIVE-001.md` | `CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001.md` 161. sor | **sehol nincs**: az ág (`claude/cfa3-creative-studio-sources`) megszűnt a régi tárolóval |

### 2.2 Tervek, amelyek csak nyitott PR-ban vannak (nincsenek a `main`-en)
Ez ellentétes a szabállyal (terv előbb md-ben, jóváhagyásra, PR nélkül). A tartalmuk megvan, de a `main`-re csak a gazda olvasztásával kerülnek:
- #112 OpenUSD/PIXAR (7 fájl), Gazda-issue: #113
- #110 DEV-CONTEXT-MODE (2), #111
- #108 UNDO-STRUCTURE-SHARING FINAL 1.0, #109
- #88 SCRAPING-APIS v2.0 rekonstrukció, #89
- #73 SKILLS-PLAN FINAL 1.0/1.1, #75
- #66 REPO-GAPS-2026-12-06, #67
- #60 mozi/DCP tervek (7 fájl), #61
- #58 SMPTE-GAP-001, #55 és #41, #35 VIDEO-EXTERNAL-SOURCES (elozmény, 1.0, F1), #39 FINAL-PLAN
- #116 codec-backlog, #117 PROCODEC-002 javítások + hiánylista (#118), #114 LOSSLESS-MEDIA-TOOLS állapotfelmérés
Javaslat: István külön jóváhagyása a gazda-issue-kra (#113, #111, #109, #89, #75, #67, #61, #118 stb.); a #115 lezárt, a #116 váltja.

### 2.3 Egyéb megfigyelések
- Két közel azonos nevű fájl: `CFA4-ADAPTIVE-CAPABILITY-001-OSSZEVETES.md` és `…-osszevetes.md` (kis/nagybetű; macOS/Windows alatt ütközne). Javaslat: egyesíteni.
- Régi, még nyitott F0-jegyek (#44–#51) és több régi Gazda-issue tisztításra vár.

## 3. Mi veszett el, és mit lehet újraírni
Egyedül a `CFA4-CFA3-CREATIVE-001.md` (1.2, „tulajdonosi jóváhagyásra vár”, soha nem volt jóváhagyott). A tartalma ebből a tárolóból nem állítható helyre, csak a hivatkozó mondat maradt: Videó-6 „Képességfelmérés: mit tud még két nyílt vágóprogram”, Hang-2 „Hangszerkesztő” (hullámforma, spektrum, sávok; F9-cel részben átfed; 150–280 óra; Qt6-ra vár).
Nem találok ki tartalmat. Újraírás két módon lehetséges: (a) István megadja a két vágóprogram nevét és a kívánt hatókört, és én a meglévő `SHOTCUT-CAPABILITY-ADAPTATION-001` és `KDENLIVE-*` tervek mintájára új 0.1 vázlatot írok; (b) a hivatkozást a SHOTCUT-terv 161. sorában „elveszett tervezet” megjegyzésre cseréljük.

## 4. Kérdések Istvánnak
1. (a) vagy (b) a CFA3-CREATIVE-001-re?
2. Jóváhagyod, hogy a §2.2 PR-jait a gazda beolvassza, és ennek a jelentésnek a változatlan szövege a `docs/plans/` alá kerüljön?
