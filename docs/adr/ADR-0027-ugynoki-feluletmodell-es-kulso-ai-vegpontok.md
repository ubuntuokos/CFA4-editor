# ADR 0027 – Ügynöki felületmodell és külső AI-végpontok

**Dátum:** 2027-01-01 · **Állapot:** JÓVÁHAGYVA (István, 2027-01-01, döntési kártya: „Jóváhagyva”) · **Terv:** [`CFA4-AG-UI-INTEGRATION-001.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-AG-UI-INTEGRATION-001.md) (FINAL 1.3; 13. fejezet; az F6 belépési feltétele) ·
**Érintett rész:** `CFA4-AI_modules` (`cfa4-agent-ui`, `cfa4-provider`, `cfa4-provider-host`, `ai` séma), `CFA4-editor` (parancsok, homokozó-profil, Qt6, `VISION.md`). `CFA4-sdk` nem változik. Ez az ADR kódot nem változtat.

## Háttér

Az F1 és az F5 megépítette a felületmodellt és a helyi AI-végpontokat. Az F6 az első lépés, amelyben a CFA4 MI-adatot küldhet a gépen kívülre. A `VISION.md` §8 ezt a kérdést nyitva hagyta; a tulajdonos 2026-12-29-én eldöntötte (D1: igen, kivételesen, kifejezett hozzájárulással).

## Döntés

1. **Felületmodell.** Az ügynöki felület adat, nem kód: A2UI 1.0 szemantika CFA4 Rust-típusokkal, statikus komponenskatalógussal, méret- és mélységkorlátokkal. Az AG-UI 1.0 vékony adapter, nem orchestrator. A generált felület gombja soha nem jóváhagyás.
2. **Külön folyamat.** Hálózati AI-kapcsolatot csak a `cfa4-provider-host` nyit, homokozóban. A motor és a helyi modellfuttató nem nyit kifelé kapcsolatot (CFA4-SECURITY-001 D5). A host nem próbál újra és nem követ átirányítást.
3. **Kimenő hálózat (a D5 bővítése).** A `cfa4-provider-host` a gépen kívülre is kapcsolódhat, de:
   - csak a felhasználó által felvett, külsőnek jelölt végpontra, és csak érvényes hozzájárulással induló kérésnél;
   - csak HTTPS-en, tanúsítvány-ellenőrzéssel; titkosítatlan HTTP csak loopback címre;
   - a kifelé engedő homokozó-profil külön indítás: a helyi kérésekhez indított host továbbra is csak loopbackot ér el.
   A Landlock portot korlátoz, gépnevet nem: a célállomás-listát maga a host tartatja be.
4. **A VISION §8 döntése.** Felhős AI-szolgáltató kivételesen, kifejezett hozzájárulással használható; alapból kikapcsolva. A hozzájárulás `project_uuid` + végpont + adatosztály szerint szól, `human_only` parancs (ADR 0026), visszavonható, auditált. Titok, kulcs, projekten kívüli fájl (A0) soha; kép, videó, hang (A3) nem küldhető. Az adatosztályt a küldő oldal a forrásból állapítja meg; kétség esetén a magasabb érvényes. Külső modell soha nem választódik ki magától, helyi feladat hozzájárulás nélkül nem vált át külsőre.
5. **Átjáró.** A végpont osztályát a célállomás adja, nem a cím. A nem nyilatkozott helyi végpont (például a felhasználó által futtatott FCC) átjáró, és külsőnek számít. FCC-kód nem kerül a CFA4-be.
6. **Kulcsok.** A kulcs csak a `cfa4-secret-broker`-ben van; a beállításban hivatkozás. A host a kulcsot lezárt `memfd`-kölcsönként kapja. Titoktár nélkül külső végpont nem használható.
7. **Tárolás.** A hozzájárulás és a felhasználás a PostgreSQL `ai` sémájában tartós (új migrációs lépés a séma gazdájánál). PostgreSQL nélkül nincs külső küldés.

## Következmények

- Új függőség kell a TLS-hez (`rustls` és a rendszer tanúsítványtára); a licencet és a `cargo deny` eredményt az F6 PR rögzíti.
- A homokozó `providerHost` profilja bővül a külső esetre (TCP 443 és a végpontok portjai, névfeloldás).
- A `VISION.md` §2.3 és §8 az AI-szolgáltatókra vonatkozó döntéssel frissül (ugyanabban a PR-ban, mint ez az ADR).
- Ha a felhasználó egy továbbító szervert hamisan helyinek jelöl, a CFA4 ezt nem észleli. A felület ezt kimondja.

## Nem része

Kép, videó és hang külső küldése; böngésző- és gépvezérlés; az FCC telepítése vagy kezelése; NVIDIA-specifikus végpontkód (az a NVIDIA-BUILD terv F11 pontja).
