---
name: cfa4-terv
description: CFA4 terv írása jóváhagyásra (hely, állapotsor, döntési tábla, md-fájl, PR csak jóváhagyás után). Csak kérésre.
disable-model-invocation: true
argument-hint: <a terv tárgya>
---

# CFA4 terv írása

A terv a **saját projekteden** belüli munka (`docs/coordination.md` §2.8, §2.10): fejlesztés csak jóváhagyott terven indul, és a terv módosítása megállítja a munkát a jóváhagyásig.

1. **Hely és név:** `docs/plans/CFA4-<TÉMA>-<SORSZÁM>[-<változat>].md` (§2.11). Előtte nézd meg, van-e már ilyen terv (`ls docs/plans`, nyitott PR-ok fájljai), ne írj duplikátumot.
2. **Állapotsor** az elején: `TERVEZET` / `JÓVÁHAGYVA – FINAL (név, dátum)` / `SZÜNETEL` / `LEZÁRVA`. Jóváhagyás után a fájlnév és az állapotsor is `FINAL` jelölést kap, az állapotsor a jóváhagyó nevét és a dátumot is.
3. **Felépítés:** összefoglaló, források, jelenlegi állapot (a repóból ellenőrizve, nem emlékezetből), ütközések és hiányok, szakaszok **elfogadási feltétellel**, döntési tábla (`D1…`, kérdés + javaslat), változásnapló.
4. **Döntések:** csak a tulajdonos döntheti el a cél- vagy hatókör-kérdéseket. Javaslattal együtt kérdezd, és a választ írd a táblába.
5. **Jóváhagyásra md-fájl megy, nem PR** (tulajdonosi döntés, 2026-11-29, §2.11): commitold a saját ágadra, másold a projekt fájljai közé (`/mnt/project-files/`), és **csatold a válaszhoz**. Soha ne csak GitHub-linket adj.
6. **PR csak jóváhagyás után** nyílik; a leírása a fájlra mutat, és tartalmazza a `Munkamenet:` sort.
7. Nem megtalált anyagot ne találj ki: ha egy forrás nincs a repóban, írd le, hol kerested, és kérd el.
