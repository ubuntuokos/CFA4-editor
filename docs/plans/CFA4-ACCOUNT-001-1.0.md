# CFA4-ACCOUNT-001 – a `cfa4-account` segédprogram terve

> **Állapot:** JÓVÁHAGYVA – végleges (ACCOUNT-001-1.0). Horváth István 2026-12-07-én 06:08-kor (Europe/Budapest) jóváhagyta: „jóváhagyom véglegesítsd és különszál gondoskodjon a megvalósításokról”. A 0.1 tartalma változatlan; a változások: ez az állapotsor, a 11. fejezet és a fájlnév. A 11. fejezet kérdéseire nem érkezett külön válasz; a jóváhagyás a terv szövegére szól, tehát a benne megfogalmazott javaslatok (nevek, `test-root` feature, A2.1–A2.3 Broker nélkül, trait mögött) a jóváhagyott terv részei. Ahol a terv „[nyitott]” vagy „[ellenőrizendő]”, azt a megvalósítás előtt a megvalósító szál tisztázza, és eltérésnél megáll (R1.2).
> **Kérés:** István 2026-12-07-én: „a cfa4-account tervet készítsd el”. Ez a [FIOK-1.0 terv](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-FIOK-1.0.md) 2. fejezetének (B változat) részletes kidolgozása; a döntések (C-1–C-5) abban vannak (a FIOK-1.0-t István 2026-12-07-én jóváhagyta; C-4: a felhasználó a saját regisztrációjával dolgozik).
> **Alap (a tárolóból, `main`, 2026-12-07):** `apps/cfa4-fetch/src/main.rs` (egy kérés stdin-en, önlezárás, JSON-soros események, kilépési kódok), `crates/fetch-client` (a motor oldala: `Request`, `Event`, `locate()`, `run()`), `crates/sandbox` (`ProcessKind`, `Profile`, `Network::{Loopback, Outbound}`), SETTINGS-MENU-001:172–190 (Secret Broker). Amit nem néztem meg, az „[ellenőrizendő]”.

## 1. Mit csinál, és mit nem
**Csinál:** a felhasználó szolgáltatói fiókjába belépést hajt végre hivatalos úton (OAuth 2.0 engedélyezési kód PKCE-vel, vagy device code), a kapott tokent a titoktárba írja, frissíti és visszavonja. Egy kérés, egy folyamat, mint a `cfa4-fetch`.
**Nem csinál:** nem tölt le és nem hívja a szolgáltatás tartalmi API-ját (az a `cfa4-fetch` dolga); nem indít programot (a böngészőt a GUI nyitja meg); nem tárol jelszót vagy sütit; nem hagy tokent stdout-on, stderr-en, naplóban, argumentumban vagy környezeti változóban; háttérben nem fut.

## 2. Felépítés (a `cfa4-fetch` mintájára)
| Elem | Hely | Réteg | Mire |
|---|---|---|---|
| `cfa4-account-client` | `crates/account-client` | L3 (mint a `fetch-client`) | `Request`, `Event`, ellenőrzés (`validate`), `locate()`, `run()`; a motor és a segédprogram közös típusai; hálózati kód nincs |
| `cfa4-account` | `apps/cfa4-account` | alkalmazás | a belépés végrehajtása; `ureq` + rustls itt van, a motorban nincs |
| `ProcessKind::Account` | `crates/sandbox` | L1 | új folyamattípus profillal (3. fejezet); csak a saját soraimat adom hozzá (R1.10) |
| `("account-client", 3)` | `xtask` LAYERS | – | rétegezés (`cargo xtask layers`) |
| `"account-client"` | `apps/cfa4-cli` `NOT_CODECS` | – | különben a kodek-katalógus teszt elbukik (az F1-ben is így volt) |

Az `Account` kind név és a crate-nevek javaslatok [nyitott].

## 3. Önlezárás (sandbox-profil `Account`)
- **Olvas:** a rendszer (`SYSTEM_READ`) és a TLS-gyökerek; semmi más.
- **Ír:** csak a titoktár Unix-socketjének útvonala (a broker eléréséhez); nincs fájlírás.
- **Hálózat:** `Network::Outbound { ports: [443] }` (connect igen, bind nem). **A loopback-figyelőt a folyamat a lezárás ELŐTT köti le** (`127.0.0.1:0`, véletlen port), utána zár; az `accept()` a már megnyitott socketen nem kér új Landlock-jogot. Így a lezárt folyamat nem tud új portot nyitni.
- **Programindítás:** nincs (`execve` tiltva, seccomp). Ezért a böngészőt **nem a segédprogram, hanem a GUI nyitja** (lásd 4. fejezet, `open_url` esemény).
- Védelem nélkül (régi kernel, Landlock hiánya) a program nem lép be, kivéve a felhasználó kifejezett `--unprotected` kapcsolóját, a `cfa4-fetch` D4-szabálya szerint.
- Ellenőrizendő: Landlock ABI ≥ 4 a referenciagépen (Ubuntu 26.04 kernel); a Unix-socket elérés Landlock-szabálya a broker socketjára [ellenőrizendő].

## 4. Protokoll
**Hívás:** `cfa4-account [--unprotected] [--tag TAG] < request.json`. Egy kérés legfeljebb 1 MiB. Kilépési kód: 0 siker, 1 hiba, 2 hibás kérés/argumentum, 3 az önlezárás nem sikerült, 4 a felhasználó megszakította vagy lejárt az idő.

**Kérés (`Request`, `#[serde(deny_unknown_fields)]`):**
- `op`: `login` | `refresh` | `revoke`
- `provider`: azonosító (a leíróé)
- `method`: `oauth2_pkce` | `device_code` (login-nál)
- `endpoints`: `authorize_url` / `device_authorization_url`, `token_url`, `revoke_url` (https, nincs userinfo, nincs nem 443-as port)
- `allowed_hosts`: a leíró host-engedélylistája; **a segédprogram minden URL-t ellenőriz ellene, nem bízik a hívóban**
- `client_id` (a felhasználó saját alkalmazásáé, a `preferences.json`-ból; nem titok); `client_secret_ref` (opcionális SecretRef, ha a szolgáltató a felhasználó saját alkalmazásához kliens-titkot ad; a titok értéke nem szerepel a kérésben); `scopes` (legszűkebb, számában korlátos)
- `secret_ref`: a titoktárban a token helye (SecretRef); a token értéke **soha** nem szerepel a kérésben
- `timeout_s` (alapértelmezés 120, legfeljebb 900)

**Események (stdout, JSON-sorok, `Event`):**
- `open_url { url }`: a GUI nyissa meg a rendszerböngészőben (csak https, host az `allowed_hosts`-ban; a GUI is újra ellenőrzi)
- `device_code { user_code, verification_uri, expires_in }`
- `waiting`, `progress`
- `done { account_label?, scopes, expires_utc }`: csak nem titkos adat
- `error { code, message }`: a `code` zárt lista (`denied`, `timeout`, `state_mismatch`, `provider_error`, `no_secret_store`, `refused_by_policy`, `invalid_response`, …); az üzenetben **nincs** választörzs, token, kód vagy `client_id`

**Egyszeri tesztelhető tulajdonság:** a teljes stdout/stderr bármely lefutásban nem tartalmazhatja a token, a `code`, a `code_verifier` és a `state` értékét (teszt, 7. fejezet).

## 5. Folyamatok részletesen
### 5.1 `oauth2_pkce`
1. `127.0.0.1:0` figyelő lekötése, majd önlezárás (3. fejezet). A `redirect_uri` = `http://127.0.0.1:<port>/cb`.
2. `code_verifier`: 64 véletlen bájt a rendszerforrásból (`getrandom`), base64url (RFC 7636: 43–128 karakter); `code_challenge` = S256. `state`: 32 véletlen bájt. A véletlenforrás hibája = hiba, nem gyenge tartalék.
3. `open_url` esemény az engedélyezési címmel (`response_type=code`, `client_id`, `redirect_uri`, `scope`, `state`, `code_challenge`, `code_challenge_method=S256`).
4. Várakozás **egyetlen** bejövő kapcsolatra, `timeout_s` időkorláttal. Szigorú értelmezés: legfeljebb 8 KiB kérésfej, 32 fejléc; csak `GET /cb?...`; a `Host` fejléc pontosan `127.0.0.1:<port>` (DNS-rebinding ellen); a `state` állandó idejű összehasonlítással egyezik; `error=` esetén `denied`. Bármi más: 400-as válasz, a kapcsolat zárása, és ha még van idő, a várakozás folytatódik (egy hibás kapcsolat nem öli meg a folyamatot, de a `state`-hibás igen: `state_mismatch`, azonnali leállás).
5. Fix, rövid, statikus HTML-válasz („visszatérhet a CFA4-be”), a kapcsolat zárása, a figyelő megszüntetése.
6. A kód beváltása a `token_url`-en (POST, `application/x-www-form-urlencoded`, `code_verifier`; **átirányítás nélkül**, rustls, a válasz legfeljebb 64 KiB, JSON). Csak `token_type: bearer` elfogadott; `access_token` kötelező; `refresh_token`, `expires_in`, `scope` opcionális, mind korlátos hosszal.
7. Titoktárba írás (6. fejezet), majd `done`.

### 5.2 `device_code` (RFC 8628)
Az eszközkód kérése, `device_code` esemény a felhasználónak, lekérdezés legalább az előírt `interval` szerint (`slow_down` esetén megnövelve; `authorization_pending` folytat; `access_denied`, `expired_token` megállít), összesen legfeljebb `timeout_s`. Bejövő port nincs, így a lezárás ebben az üzemmódban még szigorúbb.

### 5.3 `refresh` és `revoke`
`refresh`: a frissítő tokent a titoktárból olvassa (fájlleírón), a `token_url`-en cseréli, az új értékeket visszaírja; a régi felülírása akkor, ha a csere sikerült. `revoke`: a `revoke_url` hívása, ha van, majd a titok törlése a titoktárból; a törlés akkor is megtörténik, ha a szolgáltató visszavonási hívása hibázik (a helyi állapot mindig tisztul).

## 6. Titoktár (Secret Broker)
- A segédprogram a brokert a Unix-socketen éri el; a hívót a broker `SO_PEERCRED`-del azonosítja (SETTINGS-MENU:181–187); a titkot egyszerre egyet ír/olvas, fájlleírón. **Tartalék nincs**: ha a titoktár nem elérhető, `no_secret_store` hiba, a token elvész (nem tárolódik máshol), és a felhasználó a Beállításokban a titoktár telepítéséhez jut.
- A memóriában a token a lehető legrövidebb ideig él, és a használat után nullázódik (`zeroize`, MIT/Apache [ellenőrizendő a licencsor és a cargo-deny]); a core dump tiltott a folyamatra (`RLIMIT_CORE = 0`, biztonságos burkolón át, `unsafe` nélkül, R2.3).
- **A `cfa4-fetch` a tokent maga kéri a brokertől**, jóváhagyott kéréshez, egyszerre egyet: ehhez a `fetch` profil kap egy új, opcionális `secret_socket` mezőt (A4, külön, jóváhagyott lépés). A token így sosem megy át a motoron vagy a GUI-n.
- **[ellenőrizendő/nyitott] A broker tényleges protokollja és kódja** a tárolóban nincs meg, amit ellenőriztem (FA3-forrásra hivatkozik a SETTINGS-MENU, a SETTINGS-HW-003 külön projektnek nevezi). Amíg nincs, az A2 a broker-ügyfelet egy `SecretStore` trait mögé teszi, és a gyakorlati belépés blokkolt (FIOK C-2).

## 7. Tesztek
- **Egységtesztek (logika trait mögött):** `Transport`/`SecretStore` trait hamis megvalósítással; PKCE-számítás ismert tesztvektorral (RFC 7636 B melléklet); `state`-összehasonlítás; a kérésfej-értelmező hostile bemenettel (túl hosszú sor, túl sok fejléc, hiányzó `Host`, kettős `state`, nem UTF-8, `\r\n` csempészet); a válaszok méretkorlátja; a device-code állapotgép (`pending`, `slow_down`, `denied`, `expired`).
- **Kérés-validáció:** minden host az `allowed_hosts`-ban; http, userinfo, nem 443 port, IP-literál, túl sok `scope` elutasítva.
- **„Nincs titok a kimenetben” teszt:** hamis szolgáltatóval teljes belépés, majd a teljes stdout/stderr átvizsgálása a titkokra.
- **Végpontok közötti teszt** a futtatható programmal és helyi hamis szolgáltatóval. A programnak hamis TLS-gyökér kell; a termékben ez **nem** lehet kapcsoló. Javaslat: a tesztben a gyökeret egy Cargo-feature (`test-root`, alapból ki, csak a tesztcél kapcsolja be) adja; a kiadási építés nem tartalmazza [nyitott: D-A3, jóváhagyás kell].
- **Önlezárás-teszt:** a lezárt folyamat nem tud új portot kötni és programot indítani (a `cfa4-fetch` tesztjeinek mintájára).
- **Valódi szolgáltató:** csak kézi, jelölt futtatás (A4), egy F2-ben jóváhagyott, belépéses leíróval; a CI-ben nincs külső hálózat.
- Minden hibajavításhoz regressziós teszt (R2.6); teszten kívül nincs `unwrap`/`expect`/`panic` (R2.2); minden bemeneti szám korlátos (R2.4); a szálak `catch_unwind` alatt (R2.5).

## 8. Fenyegetések és ellenintézkedések
| Fenyegetés | Ellenintézkedés |
|---|---|
| Másik helyi folyamat elfogja a kódot a loopbacken | PKCE (a kód verifier nélkül használhatatlan); a port a lezárás előtt lekötve |
| Hamis visszairányítás (CSRF) | `state`, állandó idejű összehasonlítás, azonnali leállás eltéréskor |
| DNS-rebinding a figyelőre | a `Host` fejléc szigorú ellenőrzése, csak `127.0.0.1` kötés |
| Rosszindulatú leíró más hostra irányít | az URL-ek hostjai az `allowed_hosts`-ban; https, 443; átirányítás nincs |
| Token kiszivárgása | csak a titoktár; nincs napló/argumentum/környezet; kimeneti átvizsgálás teszt; core dump tiltva; nullázás |
| A GUI-ból/MCP-ből háttérben indított belépés | a belépés csak a GUI jóváhagyó ablakából; headless CLI/MCP-ből elutasítva (fő terv 5.3) |
| Szolgáltatói válasz mint támadás | méret-, hossz- és típuskorlát, szigorú JSON-értelmezés, ismeretlen mezők figyelmen kívül, `token_type` ellenőrzés |
| Kliens-titok a nyílt forrású kódban | nem lehet; a felhasználó a saját alkalmazás-regisztrációjával dolgozik (István, 2026-12-07; FIOK-1.0 3. fejezet): a `client_id` az övé, a kliens-titok (ha van) a titoktárban |

## 9. Megvalósítási lépések (csak jóváhagyás után)
| Lépés | Tartalom | Átvételi feltétel |
|---|---|---|
| A2.1 | `crates/account-client` típusok és `validate`, `ProcessKind::Account` profil, LAYERS és `NOT_CODECS` sor | `cargo xtask ci` zöld; validációs tesztek |
| A2.2 | PKCE mag (ellenőrzések, véletlen, kérésfej-értelmező) trait mögött | egységtesztek, RFC-tesztvektor |
| A2.3 | device code állapotgép | egységtesztek |
| A2.4 | `SecretStore` trait és a broker-ügyfél (ha a protokoll ismert; különben csak a trait) | tesztek hamis tárral |
| A2.5 | `apps/cfa4-account` főprogram, önlezárás, események, végpontok közötti teszt hamis szolgáltatóval | e2e, önlezárás- és „nincs titok” tesztek zöldek |
| A2.5b | csomagolás: `package.sh` (build, install, strip), `nfpm.yaml`, flatpak és bundle, `deb-contents-check.sh`, `test_install.py`; a hálózati függőségek megjelennek a `THIRD-PARTY-LICENSES.txt`-ben és az SBOM-ban | `deb-contents-check` és `test_install` zöld; `cargo deny` zöld; az A2.5 része, nem új projekt |
| A2.6 | dokumentáció (README, `docs/architecture.md`, SECURITY-001 D5 bővítés), render-leltár frissítés | doc-ellenőrzések zöldek |

Mindegyik lépés külön commit, külön vagy egy PR a gazdának (R1.6: egy téma); a teljes validáció a `cfa4-full-validation` címkével, GitHubon (a projekt hosszú futásokra hozott döntése).

## 10. Nyitott pontok
- A Secret Broker protokollja és kódja (6. fejezet), SecretRef típusa.
- Névjavaslatok (`cfa4-account`, `Account` kind); a `test-root` feature (D-A3).
- Szolgáltatónként: van-e hivatalos belépési út, kell-e kliensregisztráció (F2 feladata); a Dailymotion hitelesítési módját [ellenőrizendő].
- Fordítás (A3, A4; István jóváhagyta 2026-12-19): a Qt minden `ErrorCode`-hoz (`denied`, `timeout`, `no_secret_store` …) fordított üzenetet rendel, az új szövegek mind a 32 teljes katalógusban (`i18n/*.tsv`, plusz brit eltérésnél `en-gb.tsv`) 100%-on megvannak ugyanabban a PR-ban (`test_i18n_complete.py` és `test_qt_translations.py`); a program csak kódot küld.
- A Qt6 oldal (Beállítások ▸ Fiókok és tokenek) és a jóváhagyó ablak új sora külön terv/lépés (A3, A4), nem része ennek.

## 11. Döntések (István, 2026-12-07)
1. A terv jóváhagyva, a FIOK-1.0-ban eldöntött C-1–C-5-tel együtt (C-4: a felhasználó a saját regisztrációjával dolgozik).
2. Nevek: `cfa4-account`, `cfa4-account-client`, `ProcessKind::Account`.
3. A `test-root` Cargo-feature elfogadva a végpontok közötti teszthez (a kiadási építés nem tartalmazza).
4. Az A2.1–A2.3 a Broker nélkül, trait mögött indulhat; az A2.4 a Broker-protokoll ismeretében; a gyakorlati belépés a Broker elkészültéig blokkolt.
5. A megvalósítást külön szál végzi, a koordinátor indítja (István).

## 12. Változásnapló
| Dátum | Változás |
|---|---|
| 2026-12-19 | A2.5b csomagolási lépés a 9. fejezetben; a 10. fejezetben a hibaüzenetek fordítása (A3, A4). István jóváhagyta. |
