# CFA4-VIDEO-EXTERNAL-SOURCES-001 – szolgáltatói fiókok és belépés a CFA4-ből

> **Állapot:** JÓVÁHAGYVA – végleges (FIOK-1.0). Horváth István 2026-12-07-én 05:52-kor (Europe/Budapest) jóváhagyta: „a tervet jóváhagyom és véglegesítsd”, és ugyanakkor döntött a C-4-ről: „a felhasználó a saját regisztrációjával dolgozzon”. A 0.1 többi tartalma változatlan; a változások: ez az állapotsor, a kliensregisztráció (3. és 4. fejezet), a C-4 sor és a 9. fejezet. A C-1 (Secret Broker) a tervszöveg javaslata szerint része a jóváhagyott tervnek.
> **Hatás a jóváhagyott terveken:** a fő terv 4.5, 5.6 és az F2–F6 terv előszűrése ennek megfelelően módosul; a módosítást külön lépésként (A1) viszem át, a jelenlegi F1 PR-t (#172) nem érinti. A V-3 és a V-10 marad.
> **Alap:** István 2026-12-07-én: „a fiók követelmény nem kizáró ok. a felhasználónak kell rendelkeznie a fiókkal, nekünk pedig biztosítani kell, hogy a CFA4-ből be tudjon lépni a fiókjába”; „ha fiók kezeléshez alkalmazás kell, akkor tervezd meg”. Ezt a döntést nem nyitom újra (R0.2).
> **Mi változik a jóváhagyott terveken:** a fő terv 4.5 (nincs auth-mező), 5.6 (v1.0-ban nincs titok) és az F2–F6 terv előszűrése („bejelentkezés kizár”) **módosul**, ezért ez tervmódosítás (R1.2). A V-3 (nincs saját fizetős kulcs) és a V-10 (cookie-alapú hozzáférés tiltott) **marad**.
> **Források:** `CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` (4.5, 5.1–5.7, 6.), `CFA4-SETTINGS-MENU-001.md` (172–190, „Fiókok és tokenek”, Secret Broker), a Dailymotion-ellenőrzés (F2 lista, 2.). Amit nem néztem meg, az „[ellenőrizendő]”.

## 1. Alapelvek
1. **Csak hivatalos belépési út.** A felhasználó a szolgáltató saját oldalán, a rendszerböngészőben lép be; a CFA4 sosem kéri el és sosem tárolja a jelszót, és nem vesz át munkamenet-sütit (az a tiltólista „cookie-alapú hozzáférés” kategóriája, V-10). Ahol nincs hivatalos út (OAuth 2.0 vagy hasonló), ott a szolgáltató kiesik.
2. **A felhasználó saját fiókja, saját joga.** A CFA4 nem hoz létre, nem oszt meg és nem gyűjt fiókot. A belépett fiók csak a felhasználó saját kéréseit hitelesíti, kérésenkénti jóváhagyással (5.3) és naplózással (5.7) mint eddig.
3. **A token titok.** Se `.fcproj`-ba, se naplóba, se argumentumba, se környezeti változóba, és sem a bridge, sem az MCP nem adhatja vissza.
4. **Alapból kikapcsolva.** A globális hálózati kapcsoló (`external.network.enabled`) a belépést is tiltja; a belépés nem indít háttérkérést.

## 2. Kell-e külön alkalmazás? Javaslat: igen, egy kicsi, `cfa4-account`
| Lehetőség | Előny | Hátrány |
|---|---|---|
| A) a belépés a `cfa4-fetch`-ben | nincs új program | a `fetch` sandbox-profil szándékosan szűk; a loopback-figyelő és a böngészőindítás nem illik bele, és a letöltő folyamat kapna token-írási jogot |
| **B) külön `cfa4-account` segédprogram** | saját, szűk sandbox-profil; a motor és a GUI sosem látja a tokent; a `cfa4-fetch` változatlan marad | új program (a `cfa4-fetch` mintájára) |
| C) a Qt6 GUI Python-folyamatában | kevés új kód | a token a GUI memóriájába kerülne; a GUI a legkevésbé szigorúan bezárt rész |

**Javaslat: B.** A GUI (Beállítások ▸ Fiókok és tokenek, a SETTINGS-MENU-001 oldala) csak parancsot küld, és állapotot kap vissza. Az engedélyezés a `cfa4-account`-ban megy; a tokent a titoktár adja a `cfa4-fetch`-nek egyszerre egy titokként fájlleírón (SETTINGS-MENU:181–187).

## 3. Belépési folyamatok (szolgáltatónként egy, a leíróban)
- **`oauth2_pkce` (alapértelmezett):** engedélyezési kód PKCE-vel; a visszairányítás `http://127.0.0.1:<véletlen port>` (RFC 8252). A figyelő csak loopbackre köt, egyszer fogad egyet, `state` és PKCE-ellenőrzéssel, 120 s időkorláttal; utána leáll.
- **`device_code`:** ha a szolgáltató kínálja (RFC 8628): a CFA4 kiírja a kódot és a címet, a felhasználó másik eszközön/böngészőben hagyja jóvá; nincs bejövő port.
- **Nincs:** jelszó- vagy sütiátvétel, beágyazott böngésző (a QtWebEngine sütije elérhető lenne; tilos), kézzel beillesztett munkamenet-token.
- **Kliensregisztráció (István döntése, 2026-12-07): a felhasználó a saját regisztrációjával dolgozik.** A projekt nem regisztrál alkalmazást a szolgáltatóknál, és semmilyen kliens-azonosító vagy -titok nincs a kódban (nyílt forrású GPL-kód, R3.4 szellemében sincs titkos rész). A felhasználó a saját szolgáltatói fiókjában hoz létre egy alkalmazást (fejlesztői hozzáférés), és a CFA4 Beállítások ▸ Fiókok és tokenek oldalán megadja a `client_id`-t (nem titok, a `preferences.json`-ba kerül), és ha a szolgáltató kliens-titkot is ad, azt (a titoktárba kerül, mint a token). A CFA4 szolgáltatónként leírja, mit és hol kell a felhasználónak létrehoznia (a leíró `setup_note` mezője, csak szöveg és hivatalos https-hivatkozás). Ahol a szolgáltatónál nincs ilyen önkiszolgáló regisztráció, a szolgáltató kiesik.
- **Frissítés és visszavonás:** a segédprogram a frissítő tokent a titoktárban tartja, lejáratkor csendben frissít (csak ha a hálózat be van kapcsolva és a felhasználó kérése folyamatban van); „Kilépés” törli a titkot, és ha a szolgáltatónak van visszavonási végpontja, azt is hívja.

## 4. Adatmodell és leíró (cfa4-external, L2)
- **Új, nem titkos leírómezők** (a 4.5 módosítása): `auth.method` (`none` | `oauth2_pkce` | `device_code`), `auth.authorize_url`, `auth.token_url`, `auth.revoke_url` (opcionális), `auth.scopes` (legszűkebb), `auth.setup_note` és `auth.setup_url` (a felhasználó saját alkalmazás-regisztrációjának leírása és hivatalos https-oldala); a `client_id` forrása mindig a felhasználó (nincs `public` változat). Minden URL https, host az `allowed_hosts`-ban. **Továbbra is elutasított:** `client_secret`, jelszó, API-kulcs, süti, bármely statikus titok a leíróban.
- **Fiókrekord** a `preferences.json`-ban (nem projektadat): `provider`, megjelenítendő név (a felhasználó dönt), `scopes`, `created_utc`, `status`. **Token nincs benne**, csak titokhivatkozás (SecretRef) a titoktárban. A `.fcproj`-ba fiók- és tokenadat nem kerül (studio.rs:13 elve).
- **Naplóba** (5.7) csak `authenticated: true/false` és a `provider` kerül; token, fejléc, a fiók azonosítója nem.

## 5. Felület és jóváhagyás
- **Beállítások ▸ Fiókok és tokenek** (SETTINGS-MENU-001): szolgáltatónként állapot (nincs belépve / belépve / lejárt), „Belépés”, „Kilépés”, „Újra engedélyezés”. Alapértelmezett fókusz mindenhol a „Mégse”.
- **Jóváhagyó ablak (5.3):** új sor: „belépett fiókkal: igen”, és mi hagyja el a gépet: a token mint `Authorization` fejléc a szolgáltató hostjának. A belépés maga is jóváhagyó ablakkal indul (hová megy a felhasználó, milyen jogokat kér az alkalmazás).
- **Headless CLI/MCP:** belépés nem indítható (nincs ablak, 5.3 szabály). A híd módban csak a GUI ablakából.

## 6. Biztonság
- A `cfa4-account` önlezárása a `cfa4-sandbox` új profiljával: kimenő hálózat csak a leíró hostjaira; bejövő csak a loopback-figyelő egy portja a belépés alatt; nincs fájlírás a token tárolóján kívül; nincs másik folyamat indítása a böngészőindítást végző szűk, külön kapun kívül.
- Fenyegetések: visszairányítás-eltérítés (a `state` és PKCE véd), rosszindulatú leíró másik hostra irányít (a validátor a hostokat az `allowed_hosts`-hoz köti), token kiszivárgása naplóba/argumentumba (tiltott mezők, teszt), tokenhasználat jóváhagyás nélkül (a `cfa4-fetch` csak jóváhagyott kéréshez kapja meg).
- GDPR: a fiók azonosítója és a belépési adat a gépen marad; a naplóba nem kerül; „Kilépés” mindent töröl.

## 7. Függőségek és ütközések (döntés kell)
| # | Kérdés | Javaslat |
|---|---|---|
| C-1 | A fő terv 5.6 a titkot a **Secret Service-be** (zbus) tenné; a SETTINGS-MENU-001:179 István 2026-10-26-i döntése szerint **a Secret Broker** (titkosított tár), mert a GNOME Keyring/KWallet könnyen visszafejthető, és „kulcstár-tartalék nincs” | A Secret Broker (az István-döntés, szakosodottabb). Ez a fő terv 5.6-jának módosítása |
| C-2 | A Secret Broker/titkosított tár a SETTINGS-HW-003 szerint külön projekt; hogy a tárolóban van-e már kódja: [ellenőrizendő] | Ha nincs, a belépés blokkolt a Broker elkészültéig (nincs tartalék); a nem hitelesített lekérések ettől függetlenül működnek |
| C-3 | A fő terv 4.5 és az F1 kód (PR #172) elutasítja az auth-mezőket | Az `auth` tábla külön, jóváhagyott változtatással kerül a validátorba, az F1 PR-t nem érinti |
| C-4 | A kliensregisztráció | **Eldöntve (István, 2026-12-07): a felhasználó a saját regisztrációjával dolgozik**; a projekt nem regisztrál. A Dailymotion önkiszolgáló regisztrációját és hitelesítési módját az F2-ben ellenőrzöm [ellenőrizendő] |
| C-5 | Új program (`cfa4-account`) és új sandbox-profil | Jóváhagyással; a `cfa4-fetch` mintája |

## 8. Fázisok
| Fázis | Tartalom | Kapu |
|---|---|---|
| A0 | Ennek a tervnek a jóváhagyása és a C-1–C-5 döntések | István |
| A1 | A leíró `auth` tábla a validátorban, tesztekkel (elutasítandók: titok, süti, jelszó) | A0; F1 beolvasztva |
| A2 | `cfa4-account` (PKCE + device code), helyi, hamis szolgáltatóval tesztelve; sandbox-profil | A0; C-2 |
| A3 | Qt6 „Fiókok és tokenek” oldal és belépő ablakok, valódi motoros teszt hálózat nélkül | A2; SETTINGS-MENU-001 |
| A4 | Beépítés a `cfa4-fetch`-be és a jóváhagyó ablakba; kézi, jelölt teszt egy valódi szolgáltatóval | A3; F3; F2-leíró belépéses szolgáltatóra |

Az A-fázisok az F3/F5 közé illeszkednek: a belépést igénylő szolgáltató leírója az A4 és az F2 `legal_gate` után kerülhet be.

## 9. Döntések (István, 2026-12-07)
1. A terv (külön `cfa4-account` program, hivatalos OAuth/device-code út, token csak a titoktárban) jóváhagyva.
2. **C-4:** a felhasználó a saját alkalmazás-regisztrációjával dolgozik (3. fejezet); a projekt nem kér regisztrációt.
3. **C-1** (Secret Broker az 5.6 helyett) a tervszöveg javaslata szerint része a jóváhagyott tervnek; a Broker kódjának megléte [ellenőrizendő], addig a belépés blokkolt (C-2).
4. A részletes `cfa4-account` terv (CFA4-ACCOUNT-001) külön dokumentum, jóváhagyás alatt.
