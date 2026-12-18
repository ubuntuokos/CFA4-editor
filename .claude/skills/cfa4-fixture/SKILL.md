---
name: cfa4-fixture
description: CFA4 tesztminták generálása ffmpeggel a target/fixtures alá; soha nem commitolva. Csak kérésre.
disable-model-invocation: true
argument-hint: <mit kell tesztelni>
---

# Tesztminta (fixture) készítése

Szabályforrás: `CLAUDE.md` („Test fixtures”), `docs/testing.md`.

1. **Soha ne commitolj médiafájlt.** A minták a `target/fixtures/<crate>/` alá kerülnek (a testkit gyökerét a `CFA4_FIXTURES_DIR` írja felül; a lejátszási tesztek külön `$CFA4_FIXTURES/playback` könyvtárat használnak, `docs/testing.md`), az első használatkor generálva.
2. **A parancssori `ffmpeg` itt teszt-oracle és mintagenerátor**, nem a termék része. A termék engedélyezett FFmpeg-használata a `cfa4-ffmpeg` backenden át megy, azt ez a skill nem érinti (`docs/rules/platform.md`). A generálás parancsa kerüljön a tesztbe vagy egy segédszkriptbe, hogy bárki újra előállíthassa.
3. Kicsi, determinisztikus minta: rövid hossz, rögzített méret és `-r`, `lavfi` források (`testsrc2`, `sine`), rögzített magok; ha külső mintakészletet kell használni, a `manifest` SHA-256-ját kövesd (`docs/testing.md`).
4. Minden vizsgált sorhoz egy **PASS** és egy **FAIL** eset, és sérült (csonkolt, bitflippelt) bemenet is: hibát várunk, nem összeomlást (`docs/rules/never-crash.md` §0).
5. Hiányzó ffmpeg esetén használd a `let ff = cfa4_testkit::require_ffmpeg!();` makrót (`require_ffprobe!`, `require_oracles!`): helyben kihagy, `CFA4_REQUIRE_ORACLES=1` mellett (CI) hibázik, így nem lehet hibásan zöld.
