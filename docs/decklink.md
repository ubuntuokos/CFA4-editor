# DeckLink I/O: licenc, telepítés, tesztkörnyezet

**Terv:** [CFA4-DECKLINK-001 FINAL 1.0](plans/CFA4-DECKLINK-001-FINAL-1.0.md), F0.2 és F0.7. **Állapot:** F0.2 kész (ez a szakasz); az F0.7 külön commitban ugyanebbe a fájlba kerül.
**Jelölés:** *Ellenőrizve* = nyilvános forrásból megnéztem; *Ellenőrizendő* = a referenciagépen vagy a Blackmagic hivatalos anyagából kell megerősíteni, addig nem épül rá döntés.

## 1. Licenc és telepítés (F0.2)

### 1.1 Mi a zárt és mi a nyílt

| Elem | Licenc | CFA4 viselkedése |
| --- | --- | --- |
| Desktop Video (illesztőprogram-modulok, `libDeckLinkAPI.so`, `libDeckLinkPreviewAPI.so`) | zárt, a Blackmagictől | a CFA4 **nem szállítja, nem tölti le, nem telepíti**; a felhasználó telepíti ([`licensing.md`](licensing.md) 4. pont, D1) |
| DeckLink SDK fejlécek (`DeckLinkAPI.h` és társai) | a fejléc a Blackmagic SDK-licencére (EULA) hivatkozik | lásd 1.2 |
| `cfa4-io-host` (a CFA4 saját kódja) | GPL-3.0-or-later + a GPL-3 7. pont szerinti kiegészítő engedély a futtatókönyvtár linkelésére | külön folyamat |

### 1.2 A fejlécek terjesztése (döntési javaslat)

*Ellenőrizve (nyilvános forrásokból):* a Debian által csomagolt `DeckLinkAPI.h` (2021-es változat) fejléce szerint a terjesztés akkor megengedett, ha a szoftver a Blackmagictől származik, és csak a Blackmagic SDK-licenc (EULA) alatt; a szerzői jogi közleményeknek minden példányban meg kell maradniuk. A régebbi (2014-es) fejlécváltozatok MIT-szerű szöveget tartalmaznak, EULA-hivatkozás nélkül (Qt és Chromium példányok). Az FFmpeg fejlesztői listáján (2019) egy hozzászóló azt idézte a Blackmagictől, hogy az EULA az SDK-hoz való hozzáférést szabályozza, az SDK terjesztését tiltja, a vele épített alkalmazásokra pedig megengedőbb feltételek vonatkoznak; ez másodkézből való állítás, nem a licencszöveg.

*Következtetés (R0.1, a szűkebb olvasat):* a fejlécek **nem kerülnek a repóba**. Amíg a hatályos EULA-szöveget a tulajdonos vagy egy jogi átnézés nem hagyja jóvá a vendorálásra, a build a `CFA4_DECKLINK_SDK_DIR` környezeti változóval a helyben letöltött SDK-ra mutat. A `decklink` cargo-feature nélkül a workspace fejlécek nélkül is fordul (a CI ezt építi). A tulajdonosi lépés: a letöltött SDK EULA-jának átnézése és döntés a vendorálásról (nyitott, nem blokkolja az F1a-t).

### 1.3 Célverzió és kompatibilitás

| Kérdés | Állapot |
| --- | --- |
| Desktop Video célverzió | a terv 16.x; a pontos kiadás és az Ubuntu 26.04 támogatása *ellenőrizendő* a Blackmagic letöltőoldaláról és a csomag README-jéből. A keresés nem talált nyilvános 16.x kiadási jegyzetet. |
| Ubuntu 26.04, kernel 7.0 és DKMS | *Ellenőrizendő a referenciagépen* (Ubuntu Studio 26.04): a Blackmagic modulja DKMS-sel épül; a nyilvános fórumszálak szerint a modul új kerneleknél többször nem épült (pl. 6.1, 6.14), és a Blackmagic a hivatalos tesztelést régi Ubuntu-kiadásokon jelezte. Feltételezés, hogy egy 7.0-s kernelen a modul egy kiadást késhet. |
| Kernelfrissítés utáni eltűnés | kockázat a tervben: a CFA4 felismeri, hogy nincs eszköz, érthető üzenetet ad, **nem nyúl a driverhez** |
| Eszközcsomópontok | *Ellenőrizendő:* `/dev/blackmagic/io*` (újabb) és `/dev/blackmagic*` (régebbi); a `ioHost` sandbox-profil (READY-V7) `capture_devices` listája mindkettőt kell tudjon felsorolni |

### 1.4 Telepítési együttélés

1. A Desktop Video telepítése a felhasználó feladata (a Blackmagic csomagjából); a CFA4 telepítője nem érint hozzá.
2. A CFA4 az indításkor `dlopen`-nel keresi a `libDeckLinkAPI.so`-t **az `ioHost` folyamatban**; ha hiányzik, az eszközlista üres és az ok („Desktop Video nincs telepítve", „a modul nem töltődött be") a Beállítások ▸ Biztonság és az I/O panel szövegében látszik. A szerkesztő folyamatába a könyvtár soha nem töltődik.
3. Flatpak: a Desktop Video illesztőprogramja és a `/dev/blackmagic*` csomópontok a gazdarendszeren vannak. A sandboxolt futtatás csak akkor lát DeckLink-et, ha a csomag megkapja a `--device=all` jogot és a gazda `libDeckLinkAPI.so`-ját; ezt *ellenőrizendő* a csomagolás fázisában (F7/F8), addig a DeckLink támogatott módja a natív csomag.
4. Együttélés az ST 2110-zal: az IP-kártyák (D13) a DeckLink SDK-n át is kezelhetők, de az ST 2110 területe nem igényel Blackmagic szoftvert, és nem függhet tőle.
5. Egy kártyát egyszerre egy folyamat használ: a Desktop Video Setup vagy más alkalmazás foglalhatja az eszközt, ilyenkor `device_busy` jellegű hibát jelzünk (az adapterprotokoll `device_busy` kódja), nem veszünk át semmit erőszakkal.

### 1.5 Nyitott, tulajdonosi lépések az F0.2-ből

| # | Mit | Kinek | Blokkol-e |
| --- | --- | --- | --- |
| 1 | A letöltött SDK EULA-jának átnézése, döntés a fejlécek vendorálásáról | tulajdonos | nem (F1a), az F1b-től a feature-es build előtt kell |
| 2 | A Desktop Video 16.x kiadás és az Ubuntu 26.04 / kernel 7.0 DKMS-build ellenőrzése a referenciagépen | tulajdonos (hardver) | nem (F1a), az F1b-t igen |
