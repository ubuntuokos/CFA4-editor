# CFA4-editor: állapot és tervpótlás, jóváhagyásra szánt javaslat

| Adat | Érték |
|---|---|
| Dátum | 2026-12-06 |
| Állapot | **JÓVÁHAGYVA** (István, 2026-12-07 21:00, „jóváhagyom, véglegesítsd”); bevitel dokumentum-PR-ban (R1.14a). A tartalom a 2026-12-06-i állapotot rögzíti, változatlanul; az azóta történt frissítés a Gazda-issue #344-ben van (a 3. pont több terve időközben pótlódott: #112, #110, #108, #73, #66, #60, #88, CFA3-CREATIVE-001) |
| Alap | `ubuntuokos/CFA4-editor` `main` @ `f57c034` (2026-12-06 13:37 CET) |
| Módszer | Csak olvasás (GitHub API, sekély klón). Kódot nem futtattam. A régi `CinemaFundArchitecture4` tárolót nem értem el (nincs hozzáférés, megszűnt) |

## 1. Dolgoznak-e a repóban?

**Igen, nagyon aktívan.** A repó a régi tároló teljes előzményét tartalmazza (7193 commit), az utolsó push ma, 2026-12-06 14:14 UTC. Ma 15+ beolvasztás történt (OTIO fuzz, GPU-interop p0/p1, NVDEC cuarray, parancs-referencia stb.). Nyitott: 59 PR (a 30-as határ fölött, coordination §2.6), 97 nyitott issue, sok `Gazda: …` issue a beolvasztandó PR-okkal. Ágak: sok `claude/…` és néhány `cursor/…`.

A `docs/plans/` mappában 127 elem van. A régi tároló tervei átkerültek; a megszűnés után hiányzó terveket nyitott PR-ok pótolják (lásd 3. pont).

## 2. Kdenlive-terv: megvan-e és megfelel-e?

**A tervek megvannak a `docs/plans/`-ben:** `CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md`, `CFA4-KDENLIVE-EXECUTION-PLAN-001-1.0.md` (a fejléc szerint **1.2**, W0 átvezetve), `CFA4-KDENLIVE-KDN20-EFFECT-MAP-001-1.0.md`, `CFA4-KDENLIVE-K37-COMPARISON-001-1.0.md`. A `docs/kdenlive-parity.md` „ELAVULT” csonk. A #1774 (átszámozás) és a W0-átvezetés (#1889) a történet szerint beolvadt; a régi #1774/#1776/#1889/#1890 számok a régi tároló számai, ebben a tárolóban nem léteznek.

**Végrehajtás a terv szerint (a commitok alapján):**

| Pont | Állapot |
|---|---|
| KDN-1 mag, jelölők, csoportok, Volume-effekt | kész (`crates/interchange/src/mlt.rs`) |
| KDN-20 tábla + regiszter-ellenőrző teszt | kész; az importer használja (2026-11-28 „uses the KDN-20 effect table”) |
| KDN-21 CC0 lumák/LUT-ok | kész (2026-11-28) |
| KDN-23 `project.check` | kész (2026-11-28, beolvadt 11-30) |
| KDN-37 `qc.contactSheet`, KDN-47 import-kapcsoló | kész (2026-11-24) |
| KDN-45 archívum, KDN-46 hálózati erőforrás, KDN-61 export szüneteltetés | kész (2026-11-27/28; a KDN-61 a W0 szerint törlendő volt, de megvan) |

**Hiányzik / nincs bizonyíték rá:**

1. **KDN-1 átmenetek és kompozíciók:** `fn transitions` ma csak „not imported yet” figyelmeztetést ad; a mix-átfedés extra sávra kerül.
2. **Kompatibilitási jelentés osztályai** (támogatott / átalakított / nem támogatott + helyadat): a `Report` még `{level, message, count}`.
3. **KDN-25:** nincs `melt`-összevetés és nincs CI-kör (a `.github/workflows`-ban nincs `melt`); MLT ≥ 7.42 rögzítése sincs.
4. **KDN-11 (platform-presetek: HEVC, AV1, iPhone, archív):** a `crates/export/src/presets.rs`-ben nem találtam; a D-2 (licenc) előfeltétel.
5. **W2 maradék:** KDN-15, KDN-38 (V3 után). **W3–W5** (KDN-14, 16, 13, 8, 49–51, 53, 57–60, 24, 34) nem indult.
6. **FINAL 1.0 átvezetése:** a fejléc maga kéri az ADR 0006 → 0008 átszámozás, KDN-19/KDN-54 kész, KDN-17 szűkítés átvezetését a FINAL fájlba; ez nincs meg (a fejléc csak jelzi).
7. **A Kdenlive-munka 2026-11-30 óta áll** (utolsó KDN-commit), azóta más projektek mentek (nyitott PR-határ miatt is).

## 3. Hiányzó tervek (hivatkozott, de nincs a `docs/plans/`-ben)

Ellenőrzés: a `docs/`, `ROADMAP.md`, `VISION.md` hivatkozásainak összevetése a mappa tartalmával.

**Már nyitott PR pótolja (nem kell újraírni):** OpenUSD/PIXAR (#112), DEV-CONTEXT-MODE (#110), UNDO-STRUCTURE-SHARING (#108), SKILLS-PLAN (#73), REPO-GAPS (#66), mozi/DCP tervek (#60), SMPTE-GAP (#58), SCRAPING-APIS 2.0 (#88), VIDEO-EXTERNAL-SOURCES (#35, #41, #55), CFA4-FINAL-PLAN (#39), PLANNOTATOR (#20).

**Hivatkozott, nincs fájl és nincs PR (újraírandó, vagy tisztázandó, hogy elavult-e):**

| Azonosító | Hol hivatkozzák | Megjegyzés |
|---|---|---|
| `CFA4-CONTROL-SURFACE-001` (alapterv) | hardware-parity, licensing, F0 jelentés (29 említés) | a `…-F0-…` és `GESTURE-001` fájlok megvannak, az alapterv nem |
| `CFA4-BACKLOTHUB-001` és a `G1-01…G1-26` fájlok | 32 említés | a G2-sorozat megvan (`plans/backlothub/`), a G1 valószínűleg elavult: hivatkozásokat kell G2-re javítani |
| `CFA4-MODEL-MANAGER-001` | DEV-OPENSET-LLM-002, SILENCE-REMOVAL, GREENSCREEN | 7 említés |
| `CFA4-FX-AUTHORING-001`, `CFA4-C2PA-001`, `CFA4-FF-CLI-001` | DNEG-VFX, OXIMEDIA-FOLLOWUP | C2PA-nak van ADR-0015 |
| `CFA4-DEV-SPEC-KIT-001`, `CFA4-DEV-OPENSET-LLM-001` | agents.md, PARITY-G7 | a spec-kit mappa megvan a `docs/development/`-ben |
| `CFA4-CFA3-CREATIVE-001` | SHOTCUT-ADAPTATION | |
| `CFA4-FILE-SERVICES-001-TERVVAZLAT-…`, `CFA4-APP-LAUNCHER-001-TERVVAZLAT-…` | vázlatok | a végleges 1.0 megvan, a vázlat elhagyható |
| `CFA4-DVD-MENU-001.md` | hivatkozás | az `…-1.0.md` megvan: csak a hivatkozás javítandó |
| `CFA4-AV2-PLAN-001`, `CFA4-VVC-001`, `CFA4-DCP-VALIDATION-001`, `CFA4-OBJECT-MASK-PLAN-001`, `CFA4-SUBTITLE-STUDIO-PLAN-001` | azonosítók | a fájlok más néven megvannak (dátumos/FINAL névvel): hivatkozásjavítás elég |

A tartalmuk a régi tárolóból **nem olvasható**, ezért a „valóban hiányzik” tételeket (CONTROL-SURFACE-001, MODEL-MANAGER-001, FX-AUTHORING-001, FF-CLI-001, CFA3-CREATIVE-001) csak István döntése után lehet újraírni, a shared folder vázlataiból és a ma létező hivatkozó szövegekből.

## 4. Kérdések Istvánnak (jóváhagyás)

1. **K-1:** Elfogadod, hogy a Kdenlive-terv nem szorul pótlásra a `docs/plans/`-ben, csak a FINAL 1.0 átvezetése (2. pont 6.) hiányzik?
2. **K-2:** A 3. pont „újraírandó” sorai közül melyeket kell valóban újraírni, és melyek elavultak (hivatkozásjavítás elég)?
3. **K-3:** A KDN-1 hátralévő része (átmenetek, jelentés-osztályok, KDN-25 `melt` CI) induljon-e? 59 nyitott PR van, a határ 30 (§2.6): csak kifejezett kérésedre.

Végrehajtás előtt újraelemzés kell (projektszabály 2.): ez a javaslat csak a `CFA4-editor` állapotát elemezte; a forkok és az AI_modules állapota nincs újraellenőrizve (D-8: W2 előtt kötelező).
