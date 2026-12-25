# CFA4 skill-nyilvántartás

> Állapot: él (2026-12-06). Forrás: [`CFA4-SKILLS-PLAN-001-FINAL-1.1.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SKILLS-PLAN-001-FINAL-1.1.md)
> (S2.1, D7; E1, E4). **A CFA4 skilljei és skill-tervei kizárólag a CFA4-editor tárolóban élnek**; a CFA4-sdk és a CFA4-AI_modules nem kap skillt (E1). A kódátvételi nyilvántartás ([`docs/licensing.md`](../licensing.md) §5) mintájára: egy helyen látszik,
> mi engedélyezett, honnan jön, milyen licenccel és ítélettel.

## Szabályok

1. **Minden skill és ügynök ebben a táblában szerepel.** Új elem előbb a táblába kerül, ugyanabban a
   commitban, amelyik a `main`-re viszi.
2. **Külső forrású skill** előbb átmegy a [`cfa4-skill-review`](../../.claude/skills/cfa4-skill-review/SKILL.md)
   skillen ([`skillspector.md`](skillspector.md)). Az ítélet az `analysis_completeness` mezőkre épül
   (`is_complete`, `status`, `coverage_percent`, `ledger_exceptions`), nem a `SAFE` szóra.
3. **Új projekt-skill alapból `disable-model-invocation: true`** és rövid leírású: minden
   `.claude/skills/` skill leírása minden munkamenet kontextusába bekerül (takarékossági szabály,
   [`CLAUDE.md`](../../CLAUDE.md) „Usage budget”).
4. A fejlesztői skillek nem kerülnek a CFA4-csomagba, és semmi nem töltődik le kérés nélkül.
5. Állapotok: **aktív** (alapértelmezetten használható), **kézi** (csak kérésre indul), **opcionális**
   (dokumentált, nincs telepítve), **lezárt**.

## Nyilvántartás

| Név | Tároló | Hely | Forrás és commit | Licenc | Ítélet (dátum) | Állapot | Ki használja |
|---|---|---|---|---|---|---|---|
| `gazda` | editor | `.claude/skills/gazda` | CFA4 saját | GPL-3.0-or-later | saját, nincs külső tartalom | kézi (`/gazda`) | beolvasztási gazda |
| `cfa4-skill-review` | editor | `.claude/skills/cfa4-skill-review` | NVIDIA SkillSpector `skills/skill-inspector/SKILL.md`, `54921c8c7c23008c8af2328d5ab492a904b6ece4`; magyarra fordítva, CFA4-kiegészítésekkel | Apache-2.0 (upstream), a CFA4-módosítások GPL-3.0-or-later | SkillSpector 2.13.7 (felhős munkamenetben mérve; a `skillspector.md`-be a SkillEvaluator D3.0 viszi be): pontszám 8, SAFE, egy MEDIUM találat (AS3) (2026-11-29) | kézi | bárki, külső skill bevétele előtt |
| `cfa4-elephant` | editor | `.agents/skills/cfa4-elephant` | CFA4 saját | GPL-3.0-or-later | SkillSpector 2.13.7 (felhős munkamenetben mérve): pontszám 0, SAFE, complete_with_caveats, lefedettség 100% (2026-11-29) | opcionális (az EGM maga nincs telepítve, [`egm-design-review.md`](egm-design-review.md)) | EGM-tervezés és -review |
| `cfa4-terv` | editor | `.claude/skills/cfa4-terv` | CFA4 saját | GPL-3.0-or-later | kézi áttekintés (2026-11-29); SkillSpector-vizsgálat függőben | kézi | terv írása jóváhagyásra |
| `cfa4-pr-atadas` | editor | `.claude/skills/cfa4-pr-atadas` | CFA4 saját | GPL-3.0-or-later | kézi áttekintés (2026-11-29); SkillSpector-vizsgálat függőben | kézi | PR átadása a gazdának |
| `cfa4-ui-nezd-meg` | editor | `.claude/skills/cfa4-ui-nezd-meg` | CFA4 saját | GPL-3.0-or-later | kézi áttekintés (2026-11-29); SkillSpector-vizsgálat függőben | kézi | Qt6 felület ellenőrzése képernyőképpel |
| `cfa4-fixture` | editor | `.claude/skills/cfa4-fixture` | CFA4 saját | GPL-3.0-or-later | kézi áttekintés (2026-11-29); SkillSpector-vizsgálat függőben | kézi | tesztminta-készítés |
| `cfa4-ci-runner` | editor | `.claude/agents/cfa4-ci-runner.md` | CFA4 saját | GPL-3.0-or-later | nem skill, csak olvas (Haiku) | aktív | minőségi kapuk futtatása, `CLAUDE.md` szerint kötelező |
| `cfa4-branch-lister` | editor | `.claude/agents/cfa4-branch-lister.md` | CFA4 saját | GPL-3.0-or-later | nem skill, csak olvas (Haiku) | aktív | ág-leltár |

## Viszony a SkillEvaluator fájl-registryhez

Ez a nyilvántartás **ember által olvasott** lista a repó saját skilljeiről. A SkillEvaluator D5 fájl-registryje
(`state.jsonl`, `reports/<report_id>.json`, `CFA4-DEV-NVIDIA-SKILLEVALUATOR-001` FINAL 1.2 (még nincs az editor `docs/plans` mappájában)
6a.5, a SkillEvaluator-terv FINAL 1.2) az **importált** skillek gépi nyoma. A kettő nem helyettesíti egymást; az importált, engedélyezett
skill ide is bekerül egy sorral, a registry-bejegyzés azonosítójával.

Első külső jelölt a lánchoz: az ffmpeg-skill (S3.3, D8), a CFA4 FFmpeg Skill terv 1.1 szerint ([`CFA4-FFMPEG-SKILL-PLAN-001.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-FFMPEG-SKILL-PLAN-001.md)).

A fejlesztői skillek (a repóban) és az importált skillek (felhasználói gyökér: `$CFA4_SKILLS_HOME`, alapból `${XDG_DATA_HOME:-~/.local/share}/cfa4/skills`) két külön hely; a `skillqa` registry (`python/cfa4_devtools/skillqa/`) az utóbbit kezeli.

## Kontextus-többlet (S2.3, mérve 2026-11-29)

Munkamenetenként legfeljebb a skillek `description` sora kerül a kontextusba, a törzs csak híváskor. A négy új skill mind kézi
indítású (`disable-model-invocation: true`), a Claude Code leírása szerint ezek leírása nem is kerül be, tehát az alábbi szám felső korlát. A négy új skill leírása együtt 451 bájt (kb. 110–150 token); a törzsek
együtt 5 789 bájt, de csak a meghívott skillé töltődik be. A mérés bájtszámláló, nem tokenmérés a modellen:
a tokenes mérés (Spec Kit AC-SK-15 módszer) a referenciagépes munkamenetre marad.

