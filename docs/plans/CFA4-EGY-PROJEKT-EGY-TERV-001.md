# CFA4-EGY-PROJEKT-EGY-TERV-001 – egy projekt, egy terv

**Állapot:** FINAL 1.4 – jóváhagyva, Horváth István, 2026-12-13 22:17 (Europe/Budapest), szó szerint: „Jóváhagyom véglegesítsd és mehet”. Az R1.14c szövege a 21:16-os mondat, változatlan. (Az 1.2-t a tulajdonos 2026-12-12-én hagyta jóvá.)
**Tulajdonosi választás:** D3 = (b), 2026-12-11
**Forrás:** `ubuntuokos/CFA4-editor`, `main` @ 8a8d5a2 (2026-12-11)

## 1. A probléma számokban

- A `docs/plans/` mappában **238 tervfájl** van; az elmúlt 30 napban **373 tervfájl-hozzáadás** történt.
- Egy projekt sok fájlra szakad. Példa, a `CFA4-CONTROL-SURFACE` (18 fájl):
  - `…-GESTURE-001-1.1.md` és mellette `…-GESTURE-001-1.1-VALTOZASOK.md`
  - szakaszonként külön terv és külön validáció: `MG7-EVDEV-TERV`, `MG7-VALIDACIO`, `MG8-TERV`, `MG8-VALIDACIO`, `MG9-TERV`, `MG9-VALIDACIO`, `MG10-TERV`, `MG10-VALIDACIO`
- Ugyanez máshol is: `LIVE-STUDIO` 4 fájl, `VVC` 5, `FFMPEG` 6, `AI` 7, `SETTINGS` 10.
- Következmény: nem látszik, melyik a projekt érvényes terve, mi a legutóbbi döntés, és mi van készen. Ellenőrizni nem lehet.

## 2. Javasolt szabály (az `AGENTS.md` 1. részébe, R1.14 mellé)

- **R1.14b** Egy projektnek **egy tervfájlja** van: `docs/plans/<PROJEKT-ID>.md`. Minden szakasz (F0, MG7, S2…), szakaszterv, validáció, jelentés és tervmódosítás ennek a fájlnak egy fejezete; a változások a fájl végi „Változásnapló” fejezetbe kerülnek. Új tervfájl csak új projekthez készül, és csak a tulajdonos jóváhagyásával. [CI: `cfa4-plan-index`]
  - Ez NEM jelenti, hogy egy új szakasz, validáció, jelentés vagy módosítás új fájlt kaphat, akkor sem, ha hosszú: a projekt tervfájljában új fejezet lesz.
  - Ez NEM jelenti, hogy egy feladatrész „új projektnek” nevezhető, hogy saját fájlt kapjon: projekt az, amit a tulajdonos annak jóváhagyott.
  - Ez NEM jelenti, hogy gépi adat (mérés, JSON-séma) nem lehet külön fájl: az a `docs/plans/<PROJEKT-ID>/` mappába kerül, szöveges terv nélkül.
- **R1.14a kiegészítése:** a jóváhagyásra adott Markdown a projekt tervfájljának teljes új változata (a módosított fejezetekkel és a változásnapló új sorával), nem külön fájl.
- **R1.14c** (tulajdonosi döntés, 2026-12-13) Túlbonyolítás elleni védelem: A terv benyújtása előtt vizsgáld felül az eddigi javaslataidat a befektetett idő, energia és a várható eredmény szempontjából. Tartsd meg azokat az elemeket, amik érdemben hozzájárulnak a cél eléréséhez és egyszerűsítsd vagy hagyd el azokat, amik aránytalanul sok munkával járnak az általuk nyújtott többletértékhez képest. [kézi]
  - Ez NEM jelenti, hogy a cél eléréséhez érdemben hozzájáruló elem elhagyható.

## 3. Technikai kikényszerítés, napi tulajdonosi munka nélkül

- **Projektjegyzék:** `docs/plans/README.md` – projektenként egy sor: azonosító, tervfájl, állapot (fut / vár / lezárt), utolsó jóváhagyás dátuma.
- **CI-ellenőrzés (`cfa4-plan-index`, gyors, fordítás nélkül, a `cargo-check` kapuval együtt fut):** a PR elbukik, ha
  1. a `docs/plans/` gyökerébe olyan fájl vagy mappa kerül, amely nem egy jegyzett projekt tervfájlja (`<PROJEKT-ID>.md`) vagy adatmappája (`<PROJEKT-ID>/`), és nincs az összevonandó fájlok között. Ez minden új szakasz-, validáció- vagy jelentésfájlt elbuktat, akkor is, ha a neve egy meglévő projektazonosítóval kezdődik;
  2. a `docs/plans/<PROJEKT-ID>/` mappába `.md` kerül, vagy egy még összevonandó mappába új `.md` kerül;
  3. az összevonandó fájlok listája bővül, vagy a jegyzék hibás (ismeretlen állapot, kétszer jegyzett projekt, hiányzó tervfájl a nem összevonandó projektnél, nem létező összevonandó fájl).
- A jegyzékbe új projektsort csak a tulajdonos jóváhagyásával lehet felvenni (R1.14b); a PR leírásában a jóváhagyás idézete kötelező, ezt a gazda nézi meg a beolvasztásnál.

## 4. A meglévő 238 fájl (D3b)

- Minden projekt saját munkamenete akkor vonja össze a projekt fájljait, amikor legközelebb a tervéhez nyúl: az első tervmódosítása maga az összevonás (egy fájl, fejezetekkel, változásnaplóval), és ebben a PR-ban más nem változik.
- Amíg egy projekt nincs összevonva, a jegyzékben „összevonandó” állapotú, a régi fájljai felsorolva; új fájlt ekkor sem kaphat.
- A szétszakadt projektek fájljai így projektenként egy tervfájlba olvadnak össze. A tartalom nem változik, csak egy fájlba és fejezetekbe kerül; a régi fájlok törlődnek. Az összevonás után a CFA4 szabályai szerint nem marad nyoma a régi felosztásnak.
- A hivatkozások (más tervekben, ADR-ekben, kódban) az új fejezetekre mutatnak.

## 5. Döntési pontok

- **D1 – A szabály szövege.** *Javaslat:* az R1.14b és az R1.14a kiegészítése a 2. pont szerint.
- **D2 – Kikényszerítés.** *Javaslat:* projektjegyzék + `cfa4-plan-index` CI-ellenőrzés a 3. pont szerint, kötelező kapuként.
- **D3 – A meglévő fájlok összevonása: (b)**, a 4. pont szerint. A CI 2. ellenőrzése az összevonásig is minden új fájlra érvényes; a már meglévő fájlok addig maradhatnak.
- **D4 – Sorrend.** *Javaslat:* előbb a szabály, a jegyzék és a CI (D1–D2) egy PR-ban; utána az összevonás projektenként, a projektek saját ütemében (D3b).

## 6. Szakaszok és elfogadási feltételek

- **1. szakasz – bevezetés (D1–D2), egy PR.** Elfogadható, ha:
  1. az `AGENTS.md` tartalmazza az R1.14b-t és az R1.14a kiegészítését, és a szabályregiszter tesztje (`test_agent_rules_parity.py`) zöld;
  2. a `docs/plans/README.md` minden `docs/plans/` alatti fájlt egy projekthez rendel, és a `scripts/ci/check_plan_index.py --base origin/main` hibátlan;
  3. a `cfa4-plan-index` lépés a `cargo-check` kapu része, és a `test_plan_index.py` tesztjei igazolják, hogy egy új szakaszfájl, egy projektmappába tett Markdown és a lista bővítése elbukik;
  4. a teljes validáció (`full-validation-gate`) zöld, és a CodeRabbit-ellenőrzésnek nincs nyitott észrevétele.
- **2. szakasz – összevonás projektenként (D3b), projektenként egy PR.** Egy projekt összevonása elfogadható, ha:
  1. a projektnek egyetlen `docs/plans/<PROJEKT-ID>.md` fájlja van, fejezetekkel és a végén Változásnaplóval, és a régi fájljai törölve vannak;
  2. a projekt sorai lekerültek az összevonandó fájlok listájáról, az állapota már nem „összevonandó”, és a `cfa4-plan-index` hibátlan;
  3. a régi fájlokra mutató hivatkozások (`git grep` a régi fájlnevekre a repóban) az új fejezetekre mutatnak, és nem maradt találat;
  4. a PR-ban a projekt tervén kívül más nem változik.
- **A projekt lezárható**, ha az összevonandó fájlok listája üres.

## Változásnapló

| Változat | Dátum | Változás | Jóváhagyás |
|---|---|---|---|
| 1.0 | 2026-12-11 | Első javaslat (D1–D4). | – |
| 1.1 | 2026-12-11 | D3 = (b): összevonás projektenként, a projekt saját ütemében. | Tulajdonos, 2026-12-11 („jóváhagyom és véglegesítsd”) |
| 1.2 | 2026-12-12 | 6. pont: szakaszonkénti elfogadási feltételek; Változásnapló; a 3. pont CI-leírása a megvalósított ellenőrzéshez igazítva (CodeRabbit-észrevételek a #522-n). | Tulajdonos, 2026-12-12 („jóváhagyom véglegesítsd”) |
| 1.3 | 2026-12-13 | R1.14c a 2. pont végén: túlbonyolítás elleni védelem. A szabály szövege a tulajdonos mondata, változatlan. Az `AGENTS.md` azonos sora a nyitott #486 miatt kimarad. | Horváth István, 2026-12-13 21:16 (Europe/Budapest) |
| 1.4 | 2026-12-13 | Véglegesítés. Az R1.14c szövege nem változott. | Horváth István, 2026-12-13 22:17 („Jóváhagyom véglegesítsd és mehet”) |
