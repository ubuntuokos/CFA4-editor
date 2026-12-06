---
name: cfa4-pr-atadas
description: CFA4 PR átadása a gazdának: Munkamenet-sor, CodeRabbit kell/nem kell, Ready for review, Gazda issue. Csak kérésre.
disable-model-invocation: true
argument-hint: <PR száma>
---

# CFA4 PR átadása

Szabályforrás: `docs/coordination.md` §2 (ha eltér, az a mérvadó). **Soha ne olvassz be PR-t.**

1. **Egy PR = egy téma**, a saját, a munkamenethez rendelt ágon. Más PR-jához, ágához ne nyúlj.
2. **PR-leírás:** `Munkamenet: https://claude.ai/code/session_…` sor; a leírás mondja ki, hogy a PR kész; minden commit végén `Claude-Session:` sor.
3. **CodeRabbit** (§2.9): `git diff --name-only --no-renames origin/main...HEAD`. Kockázatos, ha érinti: `crates/platform/`, `deny.toml`, `.semgrep/`, `crates/codecs/`, `crates/ffmpeg/`, `crates/gstreamer/`, kodek- vagy konténer-crate-et, a kötelező kapu-workflowkat, vagy a szabályfájlokat (`AGENTS.md`, `CLAUDE.md`, `docs/coordination.md`, `.coderabbit.yaml`, `.claude/`). A teljes, mérvadó lista a §2.9-ben van.
   - kockázatos: PR-megjegyzés `@coderabbitai review`, leírásba „CodeRabbit: kell”; a `CodeRabbit` check legyen `success` **az aktuális fej-commiton, a legutóbbi review-kérés után** (javítás után kérj új review-t, a régi vagy a kérés előtti siker nem számít), minden szálra válasz vagy javítás;
   - egyébként: leírásba „CodeRabbit: nem kell”, review-t ne kérj.
4. **Kapuk:** a `cfa4-ci-runner` alügynökkel futtasd (`cargo xtask ci` + tesztek); a PR-bizonyíték a szűretlen kapunapló.
5. **Jelöld „Ready for review”-nak** (a PR eleve piszkozatként nyílik).
6. **Gazda issue:** `Gazda: …` címmel, felsorolva a beolvasztandó PR-okat és a sorrendet; az ütközéseket és a megjegyzéseket ide írd. Más projekttel való átfedést (§2.8) a PR leírásában vagy megjegyzésében is jelezz, és az érintett részen ne dolgozz tovább.
7. Munka végén ne maradjon PR nélküli vagy ideiglenes (`tmp/`, `ci-debug/`) ág.
