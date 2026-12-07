# CFA4-DEV-CONTEXT-MODE-001 – CM1 jegyzőkönyv (kompatibilitás és biztonság, külső eszköz)

**Dátum:** 2026-11-28 · **Állapot:** CM1 RÉSZBEN KÉSZ (PASS/FAIL/NOT_RUN lent) · **Csak .md fájl, nem PR.** Terv: [CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md](CFA4-DEV-CONTEXT-MODE-001-ERTEKELES-FEJLESZTES.md)
Eldobható felhős munkamenet (R1), a CFA4 repóba semmi nem került; a donor csak ideiglenes mappában futott, külön `HOME`-mal, hálózat nélküli (`unshare -rn`) folyamatban.

## Pin (CM-L3)
| Elem | Érték |
|---|---|
| Csomag | `context-mode@2.2.4` (npm), licenc `Elastic-2.0` |
| npm integrity | `sha512-/1qxpxGH412BjqXIQAFxq6tUs7d2r6l114t88ByezIlB6GhvCncnrdCrtpXO+WSz4ZNuoySUgzZV/genvAJS9g==` |
| Tarball SHA-256 | `462366b21d631ad5a0da41b7af224c83164a1d87273f2a485f55807b3ecd79b5` |
| Forrás-klón | `80bbddd7875883bc1c50bbd2fe306387122e4cee` |
| Telepítési szkriptek | nincsenek (`scripts` üres a publikált csomagban) |

## Eredmények
| Ellenőrzés | Eredmény | Megjegyzés |
|---|---|---|
| Node-követelmény (G13) | **FAIL a konténer alapjában, megoldható** | Az alap Node v22.23.5 < 24.15. `npm install node@24` ideiglenes könyvtárba működött (v24.22.3), az npm elérhető |
| Működés hálózat nélkül | PASS | MCP-kézfogás, 9 eszköz listázva, `ctx_index` és `ctx_search` hálózat nélküli folyamatban sikerült |
| Magyar keresés (G11) | PASS (kis minta) | az ékezet nélküli „ellenorzes jovahagyas” megtalálta az ékezetes szöveget; 10 lekérdezéses készlet a CM3-ban még hátra van |
| Titokszűrés (G6) | **FAIL** | Szintetikus `ghp_…` token és 64 hex `CFA4_CONTROL_TOKEN` **szó szerint** bekerült az indexbe és a keresési válaszba. A donor nem szűr titkot |
| Fájlhozzáférés (G6) | **FAIL** | `~/.context-mode` 0755, `context.db` 0644 (a terv 0700/0600-at kér). Kezelhető `umask 077`-tel vagy védett `HOME`-mal, de alapból nem teljesül |
| Hálózati hívások (CM-L5) | NOT_RUN (részleges) | A csomagban vannak `fetch`, `http(s).request`, `git ls-remote`, `gh issue create`, `npm i -g` hívási helyek. A donor README szerint csak felhasználó által indítottak, ezt itt nem bizonyítottam. A hálózat nélküli működés csak azt mutatja, hogy a normál út nem igényli |
| Hook-ütközés (G5, `branch_owner_guard.py`) | NOT_RUN | Hook nem lett telepítve (a CFA4 beállításait nem módosítottam) |
| `ctx_execute` tiltása | NOT_RUN | Konfigurációs próba hátra van |
| Licenc (CM-L1/L3/L5) | PASS (eddig) | donor kód nem került a repóba; pin rögzítve; Gateway és fiók nem használt |

## Következtetés
- Az eszköz **használható, de a G6 miatt csak szigorú feltételekkel**: `umask 077`, és titkot tartalmazó kimenetet (környezeti változók, tokenek, `gh auth`, `.env`) **nem szabad indexelni**. Mivel saját titokszűrőt a donorba nem építhetünk (kódmódosítás nem megengedett a külső eszköznél), ez a feltétel kézi fegyelem, nem technikai kapu.
- Ez gyengíti a külső eszközös pilot értékét, és erősíti a CM5 (saját, titokszűrős Python-megvalósítás) esélyét. A döntés a CM4-ben van, a CM2–CM3 mérései után.
