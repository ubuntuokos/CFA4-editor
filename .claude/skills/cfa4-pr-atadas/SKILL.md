---
name: cfa4-pr-atadas
description: CFA4 PR átadása a gazdának: Munkamenet-sor, Ready for review, Gazda issue. Csak kérésre.
disable-model-invocation: true
argument-hint: <PR száma>
---

# CFA4 PR átadása

Szabályforrás: `docs/coordination.md` §2 (ha eltér, az a mérvadó). **Soha ne olvassz be PR-t.**

1. **Egy PR = egy téma**, a saját, a munkamenethez rendelt ágon. Más PR-jához, ágához ne nyúlj.
2. **PR-leírás:** `Munkamenet: https://claude.ai/code/session_…` sor; a leírás mondja ki, hogy a PR kész; minden commit végén `Claude-Session:` sor.
3. **Kapuk:** a `cfa4-ci-runner` alügynökkel futtasd (`cargo xtask ci` + tesztek); a PR-bizonyíték a szűretlen kapunapló.
4. **Jelöld „Ready for review”-nak** (a PR eleve piszkozatként nyílik).
5. **Gazda issue:** `Gazda: …` címmel, felsorolva a beolvasztandó PR-okat és a sorrendet; az ütközéseket és a megjegyzéseket ide írd. Más projekttel való átfedést (§2.8) a PR leírásában vagy megjegyzésében is jelezz, és az érintett részen ne dolgozz tovább.
6. Munka végén ne maradjon PR nélküli vagy ideiglenes (`tmp/`, `ci-debug/`) ág.
