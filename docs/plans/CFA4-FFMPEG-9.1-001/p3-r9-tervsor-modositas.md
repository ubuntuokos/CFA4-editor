# P3 – a terv R9-sorának módosítása

**Állapot:** JÓVÁHAGYVA (István, 2026-12-06 16:08 budapesti idő: „javaslataid elfogadom rögzítsd”). A szöveg a #119-ben kerül a `docs/plans/CFA4-FFMPEG-9.1-001.md`-be.
**Miért külön fájlban:** a módosítás eddig a #91 PR-ban volt. Az R1.14a szerint tervszöveg nem lehet PR-ban, ezért 2026-12-06-án kivettem onnan (2bc81b846). A #91-ben most csak a `scripts/dev/audit-ffmpeg-hwaccel.sh` változik.

## Alap
A tartalmi döntés már megvan: [dontesek-2026-11-27.md](dontesek-2026-11-27.md), C) pont. István ezt mondta: fő mérés az RTX A1000-en, kiegészítő mérés az RTX A4000-en, és „ezt a P3 munkáját végző szál írja be a terv R9-sorába”.

## A javasolt szöveg

**Jelenleg a `main`-en:**

> | R9 | Hardveres gyorsítás felmérése a 9.1-gyel (`scripts/dev/audit-ffmpeg-hwaccel.sh`), az NVDEC CUDA Array hatása a referenciagépen (RTX A1000). | Mérési jelentés a `docs/audit/` alatt; ha a fizikai mérés kimarad, sor a [`deferred-physical-tests.md`](../../development/deferred-physical-tests.md) listában (§2.14). |

**Javasolt:**

> | R9 | Hardveres gyorsítás felmérése a 9.1-gyel (`scripts/dev/audit-ffmpeg-hwaccel.sh`), a referenciagépen: fő mérés az RTX A1000-en (a gyengébb kártya, alsó korlát), kiegészítő mérés az RTX A4000-en (`CFA4_NVIDIA_GPU` választja a kártyát; tulajdonosi döntés, 2026-11-27). Az NVDEC CUDA Array mérése az F2f-fel együtt jön (D10: később). | Mérési jelentés a `docs/audit/` alatt; ha a fizikai mérés kimarad, sor a [`deferred-physical-tests.md`](../../development/deferred-physical-tests.md) listában (§2.14). |

Az átvételi feltétel (második oszlop) nem változik.

## Jóváhagyás után
Az R1.14a szerint a szöveg változatlanul kerül a `docs/plans/CFA4-FFMPEG-9.1-001.md`-be, egy csak ezt tartalmazó, külön PR-ban. Ezt a gazda olvasztja be, nem a szál (R1.7).
