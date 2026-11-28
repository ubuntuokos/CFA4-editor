# CFA4-SETTINGS-HW-006 – PTP/MTP-kamerák és telefonok felismerése

**Állapot:** FINAL 1.0 – a tulajdonos 2026-11-28-án jóváhagyta; a D1–D5 a javaslat szerint. A terv minden
további módosítása után a munka a tulajdonos újabb jóváhagyásáig áll
([`docs/coordination.md`](../coordination.md) §2.10).
**Dátum:** 2026-11-28 (véglegesítve 2026-11-28) · **Tulajdonos:** ubuntuokos
**Projekt:** „CFA4 hardver beállítása”.
**Előzmény:** a [`CFA4-SETTINGS-HW-005.md`](CFA4-SETTINGS-HW-005.md) D6 döntése („PTP/MTP-kamerák: nem
most, később külön terv”). A tulajdonos 2026-11-28-án kérte ezt a tervet.
**Feltétel:** a HW-005 G része (Kamerák és kártyaolvasók oldal), mert az itt felismert eszközök azon az
oldalon jelennek meg.

## 1. Kiinduló állapot

Az USB-n csatolt fényképezőgép, kamera vagy telefon nem cserélhető kötetként jelenik meg, hanem
protokollon szól. A fényképezőgépek többsége PTP-n, a telefonok MTP-n.

- **A HW-005 Kamerák oldala.** A kártyákat a csatolt kötetekből ismeri fel, a PTP/MTP-eszközöket nem látja.
- **GNOME-alapú asztalok** (GNOME, Cinnamon, MATE, Xfce gvfs-sel). A gvfs FUSE-on át fájlrendszerként csatolja ezeket az eszközöket ide:
  - `/run/user/<uid>/gvfs/gphoto2:host=…`
  - `/run/user/<uid>/gvfs/mtp:host=…`
  - Innen a fájlok a meglévő Médiaböngészővel is olvashatók.
- **KDE.** A KDE (kio-mtp, kio-camera) nem ad ilyen útvonalat.
- **Felismerés függőség nélkül.** A rendszer a `/sys/bus/usb/devices` alatt minden USB-eszközt leír:
  - gyártó- és termékazonosító, gyártó és termék neve, sorozatszám;
  - az interfészek osztálya: 06 = Still Image, vagyis PTP; MTP-nél az interfész neve „MTP”.
- **Hozzáférés.** A `/dev/bus/usb/<busz>/<eszköz>` csomópont jogosultsága mutatja meg, hogy a felhasználó hozzáfér-e. Ezt a terjesztés udev-szabályai adják, például a libgphoto2 és a libmtp csomagjai.
- **A CFA4 helyzete.** Nincs gphoto2- vagy libmtp-függősége. A hardverleltár (`hardware.inventory`) a `cfa4-route` csomagban a sysfs-ből olvas.

## 2. Hatókör

- **R1 – Felismerés a sysfs-ből**, Rustban, új függőség nélkül.
  - Új `cfa4-cli serve` hívás: `devices.usbCameras`. A hardverleltár mellé kerül, ugyanúgy, mint a `hardware.inventory`.
  - Eszközönként visszaadja: protokoll (PTP / MTP), gyártó, termék, azonosítók, sorozatszám, busz és eszközszám, hozzáfér-e a felhasználó.
- **R2 – Elérés a gvfs-csatoláson át**, ha van.
  - A Qt-oldal megkeresi az eszköz gvfs-útvonalát a `/run/user/<uid>/gvfs` alatt.
  - Ha megtalálja, a Beállítások fülön megjelenik a „Megnyitás a Médiaböngészőben” gomb, ugyanaz, mint a kártyáknál.
  - Ha nincs gvfs-útvonal, például KDE alatt, ezt egy megjegyzés mondja ki.
- **R3 – Megjelenítés a Kamerák és kártyaolvasók oldalon**, harmadik fajtaként: „USB-fényképezőgép / telefon (PTP/MTP)”.
  - *Adatok:* gyártó, termék, azonosítók, sorozatszám, busz.
  - *Képességek:* protokoll; elérhető-e fájlként (gvfs); hozzáfér-e a felhasználó.
  - *Diagnosztika:* időbélyeges napló.
- **R4 – Áttekintés.** A kamerasor számában a PTP/MTP-eszközök is benne vannak. Figyelmeztet, ha egy eszközhöz nincs hozzáférés.
- **R5 – Hiányzó hozzáférés.** Ha a felhasználó nem fér hozzá az eszközhöz, az oldal leírja, mi hiányzik: az udev-szabály, és melyik terjesztési csomag adja (libgphoto2, libmtp). A root-javítás a D4-től függ.

Nem része:
- saját PTP/MTP-protokollkezelés vagy libgphoto2/libmtp a CFA4-ben (D3);
- fájlok letöltése vagy importja a gvfs nélkül;
- tethering, vagyis a fényképezőgép vezérlése;
- új beállításkulcs: a felismerés nem igényel ilyet;
- root-művelet, ha a D4 = nem.

## 3. R1 – felismerés

- **Hol:** a `cfa4-route` hardverleltára mellett, új modulban. Csak a `/sys/bus/usb/devices` fájljait olvassa. Az olvasás gyökere paraméter, így a tesztek hamis sysfs-fával futnak.
- **Szabály:**
  - PTP az az eszköz, amelynek van 06-os osztályú interfésze (Still Image, 01/01).
  - MTP az az eszköz, amelynek interfészneve „MTP” (osztálya 06 vagy ff).
  - A hubokat és a többi eszközt kihagyja.
- **Hozzáférés:** a `/dev/bus/usb/BBB/DDD` olvasható és írható-e a futó felhasználónak (`access(2)`). Nem nyitja meg az eszközt.
- **Hibák:** sérült vagy hiányzó sysfs-fájl esetén az eszköz üres mezőkkel jelenik meg, és egy megjegyzés kerül a válaszba. Soha nem omlik össze (AGENTS.md §0).
- **Változás:** a Qt-oldal a Kamerák oldal megnyitásakor és az „Újrakeresés” gombra kérdez. Időzítős lekérdezés nincs.

## 4. R2 – gvfs-útvonal

- **Keresés:** a `/run/user/<uid>/gvfs/` mappái közül a `gphoto2:host=` és az `mtp:host=` kezdetűek.
- **Párosítás az eszközzel:**
  - a gvfs a host-részben az eszköz USB-buszát és -számát vagy a nevét adja (`usb:BBB,DDD`, illetve `<gyártó>_<termék>_<sorozatszám>`);
  - a párosítás e kettő bármelyikével történik, és ha nem egyértelmű, nem párosít.
- **Csak olvasás:** a CFA4 nem csatol és nem válaszol le semmit. Ha nincs útvonal, megjegyzés jelenik meg: „A rendszer nem csatolta fájlként; a GNOME-alapú asztalokon a fájlkezelő megnyitása csatolja.”

## 5. Sorrend és PR-ok

| PR | Tartalom | Root-művelet |
|---|---|---|
| J | R1: sysfs-felismerés, `devices.usbCameras` hívás, Rust-tesztek hamis sysfs-fával | nem |
| K | R2 + R3 + R4 + R5: Qt-oldal, gvfs-párosítás, Áttekintés; Python-tesztek; 32 nyelv | nem |
| L | csak ha D4 = igen: a root-oldalon „Kamera-hozzáférés” összetevő | igen, csak megerősítéssel |

A J és a K nem kockázatos a §2.9 szerint. Az L root-műveletet tartalmaz, ezért a §2.9 szerint kockázatos.

## 6. Bizonyíték és mérés

- **Rust-tesztek:** hamis sysfs-fával egy PTP-fényképezőgép, egy MTP-telefon, egy PTP-módú telefon, egy pendrive (nem számít), egy sérült bejegyzés, és egy eszköz hozzáférés nélkül.
- **Python-tesztek:**
  - a gvfs-párosítás hamis mappákkal;
  - a lista, a fülek és a Médiaböngésző-gomb;
  - a megjegyzés gvfs nélkül;
  - az Áttekintés figyelmeztetése.
- **Valódi eszközön** egy fényképezőgép és egy telefon ellenőrzése a deferred listába kerül ([`docs/development/deferred-physical-tests.md`](../development/deferred-physical-tests.md)). A felhős gépen nincs USB-eszköz; a gépadatokat a gépről olvasom, nem kérdezem.

## 7. Döntések (eldöntve 2026-11-28, a javaslat szerint)

| # | Kérdés | Döntés |
|---|---|---|
| D1 | A felismerés a sysfs-ből jöjjön, Rustban, új függőség nélkül? | Igen; minden asztalon működik, és nem nyitja meg az eszközt. |
| D2 | Az elérés első körben a gvfs-csatoláson át legyen, ha van? | Igen; nem kell hozzá új függőség, és a meglévő Médiaböngésző kezeli. |
| D3 | Kerüljön-e be most saját elérés (libgphoto2 / libmtp, LGPL, opcionális háttérként a `crates/platform`-ban), hogy KDE alatt és gvfs nélkül is lehessen importálni? | Nem most; külön terv, ha a gvfs nélküli import kell. Új C-függőség, és a tethering is oda tartozna. |
| D4 | Hiányzó hozzáférésnél a root-oldal telepíthesse-e az udev-szabályt adó csomagot (L PR)? | Nem most; az oldal csak megmondja, melyik csomag hiányzik. A terjesztések ezt többnyire alapból telepítik. |
| D5 | Az eszközök a Kamerák és kártyaolvasók oldalon jelenjenek meg, nem külön oldalon? | Igen; a felhasználónak mindegy, hogy kártyán vagy kábelen jön a felvétel. |
