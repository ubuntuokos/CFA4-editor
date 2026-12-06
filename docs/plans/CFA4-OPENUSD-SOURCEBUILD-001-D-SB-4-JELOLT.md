# D-SB-4: Pixar aláíró kulcs jelölt (jóváhagyásra)

**Dátum:** 2026-11-27. **Státusz:** jelölt, **az elfogadás István döntése**. Nem módosítottam a `packaging/usd-version.env`-et (`CFA4_USD_SIGNATURE_VERIFIED=no` marad az elfogadásig).

## Jelölt
- **Fiók:** GitHub `pixar-oss` (a címke tagger sora: `pixar-oss <pixar-oss@users.noreply.github.com>`).
- **Kulcs:** `ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIN0/sNQWlhXoYlVI+NcN91YwVL/Z2h1qV8vV0cDiJc8x`
- **Ujjlenyomat (SHA-256):** `SHA256:qwkmpTioL2use1ERFDXTRPH1ucQs7E2tRG+RjzQh+k8`

## Mit ellenőriztem (és hogyan)
1. **Az aláírás érvényes.** A v26.08, v26.11.0 és v26.11.1 címke SSH-aláírását (SSHSIG, névtér `git`, sha512) Pythonból ellenőriztem a `cryptography` Ed25519-ével az aláírásba ágyazott kulcs ellen: mindhárom érvényes. A `git tag -v` nem futott, mert a konténerben nincs `ssh-keygen`; ugyanezt az ellenőrzést végeztem el kézzel. Ez csak azt bizonyítja, hogy az aláírás a jelölt kulcsból jön, azt nem, hogy a kulcs Pixaré.
2. **Három aláírt címke, egy kulcs.** A 54 címkéből csak a v26.08, v26.11.0 és v26.11.1 annotált és aláírt; a többi (v26.05 és régebbiek) egyszerű (lightweight), aláírás nélkül. Mindhárom ugyanazt a kulcsot használja. A v26.11.0 és v26.11.1 commitja is SSH-aláírt, ugyanezzel a kulccsal; a v26.08 commitja nem aláírt.
3. **A GitHub is ezt mutatja.** A [v26.11.1 kiadási oldal](https://github.com/PixarAnimationStudios/OpenUSD/releases/tag/v26.11.1) szerint a címke és a commit is „Verified”, a fiók `pixar-oss`, az ujjlenyomat megegyezik a fentivel (az oldalt egy segédügynök olvasta le, a hover-szöveget nem látta). A kiadást `o2b3d` publikálta; a v26.11.1 commit szerzője is `o2b3d`, committere `pixar-oss`.

## Amit nem sikerült megállapítani
- **A `pixar-oss` fiók nyilvános kulcsai nem kérhetők le:** a munkamenet GitHub-hozzáférése a repóra szűkített, a `users/…/ssh_signing_keys` és `.keys` végpont tiltott. A „kulcs a fiók feltöltött kulcsa” állítást tehát csak a GitHub „Verified” jelzése támasztja alá, saját lekérdezés nem.
- **Hivatalos karbantartói státusz:** a repóban nincs `CODEOWNERS`, `MAINTAINERS` vagy `GOVERNANCE` fájl, a `SECURITY.md`/`CONTRIBUTING.md`/`README.md` nem említi az aláírást vagy a fiókot. A `pixar-oss` régóta a kiadási commitok szerzője/committere (a keresés egy 2019-es „Merge release v19.07” commitot is mutat, ezt nem ellenőriztem), de hogy ez a Pixar hivatalos kiadó-fiókja, azt a repó nem mondja ki.
- **Hivatalos közzétett ujjlenyomat:** nem találtam olyan Pixar-dokumentumot, amely ujjlenyomatot közöl; az egyetlen forrás a GitHub kiadási oldal saját megjelenítése.
- **Rövid előzmény:** az aláírás csak a három 2026-os kiadásban van meg, régebbi címkékkel nem vethető össze.

## Javaslat
Ez **gyenge-közepes bizonyíték**: konzisztens, érvényes aláírás, a GitHub által hitelesített fiók és ujjlenyomat, de független, Pixar által közzétett horgony nélkül. Javaslom elfogadni **„TOFU + GitHub Verified”** szinten, ezen megjegyzéssel, nem „hivatalosan hitelesített”-ként.
Ha elfogadod, a következő lépések: a kulcs és az ujjlenyomat bekerül a `packaging/` alá (allowed_signers fájl), a letöltő szkript a tag-aláírást is ellenőrzi, és `CFA4_USD_SIGNATURE_VERIFIED` értéke `tofu`-ra változik (a megnevezés a te döntésed).
Erősebb horgony: ha tudsz Pixar-kapcsolatot, vagy egy Pixar-dokumentumot, amely közli az ujjlenyomatot, azzal lezárható.
