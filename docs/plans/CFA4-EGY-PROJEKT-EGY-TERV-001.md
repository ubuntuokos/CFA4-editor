# CFA4-EGY-PROJEKT-EGY-TERV-001 – egy projekt, egy terv

**Állapot:** 1.1 – jóváhagyásra (R1.14a: jóváhagyás után kerül változatlanul a `docs/plans/`-ba)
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

## 3. Technikai kikényszerítés, napi tulajdonosi munka nélkül

- **Projektjegyzék:** `docs/plans/README.md` – projektenként egy sor: azonosító, tervfájl, állapot (fut / vár / lezárt), utolsó jóváhagyás dátuma.
- **CI-ellenőrzés (`cfa4-plan-index`, gyors, fordítás nélkül, a `cargo-check` kapuval együtt fut):** a PR elbukik, ha
  1. a `docs/plans/` gyökerébe olyan `.md` kerül, amely nincs a jegyzékben;
  2. egy új fájl neve egy már létező projektazonosítóval kezdődik (`<PROJEKT-ID>-…md`);
  3. a `docs/plans/<PROJEKT-ID>/` mappába `.md` kerül.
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
