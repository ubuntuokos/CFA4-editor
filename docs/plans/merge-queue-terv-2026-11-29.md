# Merge queue bevezetésének terve (JÓVÁHAGYVA 2026-11-29 11:10)

Dátum: 2026-11-29. **Állapot (11-29 13:58): JÓVÁHAGYVA és végrehajtás alatt.**
- Kész: `CFA4-video-editor` Free szervezet; teszt-tárolós próba sikeres (a `mq-teszt` #4 és #5 PR egy csoportban, ~3 perc alatt olvadt be, a `gate` a queue-ban egyszer futott); a repó átvitele a szervezetbe (István, 10:14); draft PR a `full-validation-gate` módosítással: `#2097` (nem szabad beolvasztani a queue szabály előtt).
- Beállítva és ellenőrizve (koordinátor, 11-29 13:58): `merge_queue` szabály a `main` rulesetben (Merge commit, ALLGREEN, max build 2, max merge 5, timeout 180 perc), auto-merge bekapcsolva, projekt repólista átállítva, Claude app és CodeRabbit telepítve.
- Hátra (merge queue végrehajtó szál az új repón): #2097 beolvasztása a queue-n át, `strict` kikapcsolása, gazda szkriptek/SKILL.

## 1. A cél

A `main` szigorú (naprakész ág kell), ezért egyszerre egy címkézett PR validálódik (~65 perc), a többi vár. Kell egy megoldás, ahol
1. a `main`-re **nem kerülhet** ütköző vagy nem validált változás, és
2. mégis van haladás: a validáció nem sorosan, PR-onként 65 perc.

## 2. Mi van most (a repóban ellenőrizve)

- **Szabálykészlet** (ruleset „main védelem", aktív, nincs bypass): kötelező státuszok `cargo-check` és `full-validation-gate`, **`strict_required_status_checks_policy: true`** (ez okozza a sorosságot), törlés- és force-push tiltás, PR kötelező (0 jóváhagyó). Engedélyezett merge-módok: merge, squash, rebase. Klasszikus branch protection nincs.
- **A workflow-k már `merge_group`-készek.** `ci-linux.yml` (a „manual full validation"), `pr-check.yml` és `cfa4-gate.yml` mind figyelik a `merge_group` eseményt, a drága jobok `if:` feltétele is tartalmazza (`workflow_dispatch` vagy `merge_group` vagy `cfa4-full-validation` címke), a `parity` job a `merge_group.base_sha`-t is kezeli. Az #719 már előkészítette. A kód tehát nem akadály.
- **A `full-validation-gate` most csak címkés PR-on vagy dispatch-en zöld**, címke nélkül a skipped job miatt piros. Ez a kapu a sorbaállás szempontjából probléma (lásd 4.2).
- **A tulajdonos fiók típusa: `User`** (nem szervezet). `docs/coordination.md` §3a is ezért írja: „a GitHub merge queue a személyes fiók alatti tárolóban nem érhető el". Itt van a lényeg: **a merge queue ma ezen a repón nem kapcsolható be**, a repót szervezetbe kell átvinni.
- A repó publikus (`private: false`), ez a szervezeti merge queue feltétele szempontjából kedvező.

## 3. Lehetőségek

### A) GitHub merge queue (ajánlott) — átvitel egy szervezetbe
Működés: a PR-t „enqueue"-zzuk, a GitHub a `main` tetejére (és az előtte sorban álló PR-ok tetejére) egy ideiglenes `gh-readonly-queue/main/...` ágat épít, **azon** futtatja a kötelező ellenőrzéseket (`merge_group` esemény), és csak zöld esetén fast-forwardolja a `main`-t. Nincs „naprakész ág kell" kényszer a PR-on, mert a validáció mindig az aktuális main + a sorban előtte állók tetején történik. A `main` így sosem kap nem validált kombinációt.

Haladás: a queue **csoportosít** (`max_entries_to_merge`, `min_entries_to_merge`): egy 65 perces validációval több PR olvad be (ez a gazda mostani köteg-PR-jának automatikus változata). Egy ütköző vagy hibás tagot kidob, a többit újraépíti.

Korlátok, amiket tudni kell:
- A hosted runner párhuzamosság véges (Free csomagon 20 egyidejű job). A `ci-linux.yml` kb. 19 jobot indít, ezért gyakorlatilag **egy teljes validáció fut egyszerre**; a nyereség a csoportosításból jön (N PR / 65 perc), nem a párhuzamos buildekből. Ha több egyidejű build kell: Team csomag vagy nagyobb/saját runner.
- Egy hibás tag miatt a csoport újraindul: a hibás PR kiesik, az utána állók újra validálódnak (+65 perc). Ezt a kis csoportméret és a korai, olcsó ellenőrzés csökkenti.
- A szervezet-átvitel visszafordítható, de nem triviális (lásd 5).

### B) Saját „vonat" a gazdával, szervezetváltás nélkül (átmeneti vagy tartalék)
Köteg-PR-ok **láncban, előre és párhuzamosan** (a 11-29 00:01-es kérés is ez): a köteg N+1 a köteg N tetejére épül, és mind validálódik egyszerre. Probléma: az N beolvadása merge committal új main-fejet ad, ezért N+1 a `strict` miatt újra elavul. Megoldás-jelölt: a `full-validation-gate` PR-eseményen **elfogadja a korábban teljesen validált fa-hash-t** (az update-branch merge commit fája azonos az N+1 már validált fájával, csak egy új SHA). Ez gyengébb garancia, egyedi kapu-logikát és karbantartást kér, és a gazda szerepét bonyolítja. Csak akkor érdemes, ha az átvitel nem járható.

### C) Kiegészítők (bármelyik mellé)
- **A 65 perc rövidítése:** teszt-szétosztás (sharding), a leglassabb jobok (`parity` 150, `rust-linux` 150, `python-qt6-linux` 120 perces timeouttal) szétvágása, cache. Ez minden modellben arányosan gyorsít.
- **`strict` kikapcsolása PR-on, a kapu ellenőrzés nélkül nem javasolt:** ütköző/nem validált kombináció kerülhetne a `main`-re, ami pont a kért garanciát sértené.

## 4. Ajánlott terv (A), lépésenként

### 4.1 Előkészítés (kockázatmentes, István teszi)
1. **Szervezet létrehozása** (Free elég a próbához), pl. egy ingyenes GitHub szervezet. A tulajdonos: István.
2. **Elérhetőség ellenőrzése átvitel nélkül:** a szervezetben egy egyszerű teszt-tároló, rajta egy ruleset „Require merge queue" szabállyal. Ha a beállítás elérhető, a publikus szervezeti tároló támogatja. Ezt kell megnézni *az átvitel előtt*, mert a feltételeket a GitHub változtathatja.
3. Átviteli ellenőrzőlista (5. szakasz) átnézése.

### 4.2 Workflow-módosítások (egy PR a jóváhagyás után; **terv itt nem PR**)
- `full-validation-gate`: PR-eseményen címke nélkül **ne bukjon** (jelezze: „a teljes validáció a merge queue-ban fut"), `merge_group` eseményen és címkés PR-on maradjon szigorú. Így a PR beállhat a sorba, és a main-re mégis csak validált csoport jut. Egy lépés a `needs` eredményeinek értelmezésében, ~10 sor Python.
- `concurrency`: a `cfa4-ci-${{ github.ref }}` `merge_group`-on ágonként egyedi, megfelelő; `cancel-in-progress: true` itt elfogadható, mert minden csoport külön ref.
- A `cfa4-full-validation` címke **opcionális korai ellenőrzés** lesz, nem feltétele a beolvasztásnak. A „címkét csak a gazda teszi fel" szabály így értelmét veszti, a címkézésért folyó versengés megszűnik.
- Tesztfuttatás: a `merge_group` esemény egy teszt-PR-on (nem a `main`-re) kipróbálható, miután a queue be van kapcsolva.

### 4.3 Ruleset-módosítás a szervezetben
- Új szabály: `merge_queue` (`merge_method: MERGE`, mert a projekt a merge committot használja, §3a.3; `grouping_strategy: ALLGREEN`; `max_entries_to_build` 1–2 a runner-limit miatt; `max_entries_to_merge` 5; `min_entries_to_merge` 1 és `min_entries_to_merge_wait_minutes` 5–10; `check_response_timeout_minutes` ≥ 180, mert a legnagyobb job timeoutja 150).
- A `cargo-check` és `full-validation-gate` kötelező marad.
- `strict_required_status_checks_policy`: a queue mellett a PR-on **ki lehet kapcsolni**, mert a naprakészséget a queue építése adja. Ezt csak a queue sikeres próbája után, külön lépésben.

### 4.4 Gazda-folyamat változása
- `docs/coordination.md` §3a (köteg-PR) a queue mellett opcionális tartalék lesz. A „gazda csak beolvaszt" szabály megmarad: a gazda **sorba állít (enqueue)**, a beolvasztást a queue végzi.
- **István jóváhagyása PR-onként/kötegenként marad**, a queue nem lép a jóváhagyás helyébe: csak jóváhagyott PR-t állítunk sorba.
- A `scripts/dev/gazda-pr-allapot.sh` kategóriái bővülnek a „sorban" állapottal.
- A „dev-szál nem olvaszt be" szabály marad: a queue csak a gazda sorba-állítása után mozdítja a `main`-t.

## 5. Átviteli ellenőrzőlista (szervezetbe vitel)
- A GitHub átirányítja a régi URL-eket (clone, web), de **a régi tulajdonos alatt új azonos nevű tároló létrehozása megszünteti az átirányítást**.
- Ellenőrizendő: a tárolóhoz kötött Actions-titkok és változók, deploy kulcsok, webhookok, CodeRabbit és Claude GitHub App telepítése a szervezetre, CodeQL-riasztások, Dependabot beállítások, Pages, Releases, a cfa4 hivatkozásai a `ubuntuokos/CinemaFundArchitecture4` névre (`docs`, szkriptek, `NOTICE`, AppImage frissítési URL-ek), a Gazda projekt tárolóhivatkozása és az automatizálások (`gh` hívások).
- A ruleset a tárolóval együtt költözik, de a `integration_id` (15368, GitHub Actions) és a szervezeti szabályok ellenőrzendők az átvitel után.
- Átviteli ablakban nincs nyitott köteg-validáció (a futó run-ok megszakadhatnak).
- **Visszaút:** a tároló visszaadható személyes fiókra, ekkor a queue megint nem elérhető.

## 6. Várt eredmény (becslés, nem mérés)
Most: 1 PR / ~65 perc. Queue-val 1 egyidejű build mellett csoportonként legfeljebb 5 PR / ~65–75 perc, vagyis kb. 3–5-szörös átbocsátás, ütközésmentesen. Hibás tag esetén a csoport +65 perc. A mérést az első 10 beolvasztás után érdemes rögzíteni.

## 7. Döntési pontok Istvánnak
1. **Szervezetbe vihetjük a repót?** (Ez a queue előfeltétele; ha nem, a B) marad, gyengébb garanciával.)
2. Free szervezet elég a próbához; Team csomag csak akkor kell, ha több egyidejű build kell.
3. Jóváhagyod, hogy a `full-validation-gate` PR-on címke nélkül ne bukjon (4.2)?
4. Csoportméret: javasolt 5, de lehet kisebb (pl. 3), ha kevesebb újraépítést akarsz.

## 8. Ütemezés jóváhagyás után
1. István: szervezet + teszt-tároló a queue elérhetőségének ellenőrzésére (~30 perc).
2. Egy PR: `full-validation-gate` módosítás + dokumentáció (§3a, `coordination.md`), előbb a jelenlegi tárolón (a viselkedés a címkés úton változatlan).
3. Átvitel a szervezetbe a 5. lista szerint.
4. Ruleset: queue szabály bekapcsolása, próba egy kis PR-ral, majd a többi.
5. `strict` PR-on kikapcsolása, ha a próba rendben volt.

## 9. Végrehajtási sorrend (jóváhagyva, 11-29)
A `full-validation-gate` módosítás után a PR címke nélkül zöld, ezért **csak a queue szabály után szabad beolvasztani**, különben validálatlan PR is beolvadhatna. Sorrend:
1. Teszt a `CFA4-video-editor/mq-teszt` tárolóban (ruleset: `merge_queue` + kötelező `gate`; a PR-ok #4/#5 a validációs próba). Eredmény: lásd a szál.
2. **István:** a repó átvitele a `CFA4-video-editor` szervezetbe (Settings, Danger Zone, Transfer). Utána: Claude GitHub App és CodeRabbit telepítése a szervezetre, ellenőrzőlista (5. szakasz).
3. **István:** a `main` ruleset-be `merge_queue` szabály (merge method MERGE, ALLGREEN, max build 2, max merge 5, check timeout >= 180 perc); a kötelező ellenőrzések maradnak (`cargo-check`, `full-validation-gate`); `strict` még bekapcsolva.
4. A kész **draft PR** (workflow-módosítás + `docs/coordination.md` §3b) kikerül a draftból, címkés validációval és a queue-n át olvad be.
5. `strict` kikapcsolása a PR-on, ha az első csoportos beolvasztás rendben volt.
6. `gazda` szkriptek/SKILL frissítése (sorba állítás, „sorban" állapot).
