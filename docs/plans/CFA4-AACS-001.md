# CFA4-AACS-001 — AACS (Blu-ray másolásvédelem): különterv, döntés a jogi tisztázás után

Állapot: **jóváhagyva** (István, 2026-12-12: „jóváhagyom véglegesítsd”). A jogi tisztázás eredménye szerint nincs GPL-3-kompatibilis AACS-licenc, ezért az AACS **kikerül a nyilvános repóból**: A + B irány, C és D kizárva, plugin API nélkül. A [CFA4-BLURAY-001.md](CFA4-BLURAY-001.md) authoringja **titkosítatlan** lemezt ír. A terv nem PR, hanem külön .md (állandó szabály).
Dátum: 2026-11-27. Forrás: `specs/bluray/AACS_Spec_BD_Prerecorded_Final_0_953.txt` (AACS Blu-ray Pre-recorded Book, 0.953 Final, 2012-10-26; **nem kerül a repóba**).

## Rövidítések (első említéskor kifejtve)

| Rövidítés | Jelentése |
|---|---|
| AACS | Advanced Access Content System, a Blu-ray másolásvédelme |
| AACS LA | AACS Licensing Administrator LLC, az AACS licencelője |
| BDMV | Blu-ray Disc Movie, a Blu-ray alkalmazásformátum és mappaszerkezet |
| MKB | Media Key Block, a médiakulcs-blokk |
| CPS | Content Protection System, a tartalomvédelmi egység (kulcshoz kötött fájlcsoport) |
| AES-128-CBC | Advanced Encryption Standard, 128 bites kulcs, Cipher Block Chaining üzemmód |
| DMCA | Digital Millennium Copyright Act (USA) |
| InfoSoc | az EU információs társadalmi szerzői jogi irányelve (2001/29/EK) |
| Szjt. | a magyar szerzői jogi törvény |
| ADR | Architecture Decision Record, építészeti döntési jegyzék |


## 1. Mit mond maga a specifikáció (jogi alap)

- „Implementation of this specification requires a license from AACS LA LLC” (licensing@aacsla.com). A dokumentum szerint semmilyen IP-jog nem száll át a szövegen keresztül.
- A rendszer kulcsokra épül (eszközkulcsok, a MKB, tanúsítványok, a lejátszó-visszavonási lista); ezeket az AACS LA adja licenc alapján. **Kulcs nélkül** sem titkosítani, sem szabályosan lejátszani nem lehet.
- Következmény: a CFA4 nem kaphat kulcsot nyílt forráskódú, GPL-3 alatt terjesztett programba (a licenc rendszerint titoktartást és megfelelőségi/robusztussági szabályokat ír elő, amelyek a nyílt forráskóddal ellentétesek lehetnek). **Ezt jogilag István vizsgálja.**

## 2. Jogi kérdések (István és jogász felé; nem jogi tanács, csak a kérdéslista)

1. **AACS LA adopter licenc:** kapható-e olyan licenc (Authoring/Content Provider vagy más), amely nyílt forráskódú, ingyenes, GPL-3 programban használható? Mik a robusztussági/megfelelőségi szabályai, díj, titoktartás, kulcskezelés?
2. **Másolásvédelem megkerülése (anti-circumvention):** az USA DMCA §1201, az EU InfoSoc irányelv 6. cikke (és a magyar átültetés, Szjt.) a hatékony műszaki intézkedés megkerülését tilthatja. A **titkosítás írása** és a **visszafejtés** más-más kérdés; a visszafejtés (kulcs nélkül, vagy kulcskinyerés) kerülendő.
3. **Szabadalmak:** AACS-hez kapcsolódó szabadalmak (AACS LA licenc fedezi a licencelt termékeket), a H.264/AAC-ra már fennálló szabadalmi kérdéssel párhuzamosan (`docs/licensing.md`).
4. **Terjesztés:** ha a program képes AACS-sel írni, az az Ubuntu-csomagolást (Universe), a letöltést és a donációs modellt hogyan érinti?
5. **Területi hatály:** hol használják/hol fejlesztik a programot (EU/HU, USA), mely jogrendek számítanak?

## 3. Lehetséges irányok (a jogi döntés után, István választ)

| Irány | Tartalom | Jogi/műszaki kockázat |
|---|---|---|
| **A) Nem csinálunk AACS-t** (jelenlegi állás, ajánlott kiindulás) | A CFA4 titkosítatlan BDMV-t ír; a doksi kimondja, hogy az önálló lejátszók többsége nem játssza le, számítógépes lejátszók igen. Az AACS-lemez **felismerése és jelzése** (nem olvasása) megengedett: a `.bdmv`-elemző csak a titkosítatlan szerkezetet kezeli. | Legkisebb. |
| **B) Felismerés + jelentés** (A-ra épül) | Az importnál, ha a lemez AACS-védett (`AACS/` mappa, `Unit_Key_RO.inf`), a program ezt jelzi („védett lemez, nem importálható”) és nem próbálja olvasni. A titkosítatlan lemezt/mappát olvassa. | Kicsi; nem kell kulcs, nincs megkerülés. |
| **C) Licencelt írás** (csak ha az 1. kérdés pozitív) | Az AACS LA licenc és kulcsok birtokában a szabályos titkosítás (AES-128 aligned unit titkosítás, MKB, Content Certificate, `Unit_Key_RO.inf`) megírása. A kulcsokat nem a nyílt forrású repó tartalmazza (titokkezelés külön tervben, `environment.secrets` jellegű megoldás, nem commit). | Nagy: licencfeltételek, titoktartás, robusztusság; **külön ADR és István döntése**. |
| **D) Visszafejtés/kulcskinyerés** | **Soha**: a másolásvédelem megkerülése a tervből ki van zárva (tulajdonosi szabály: a CFA4 nem fejti vissza a védelmet). Az `oxideav-bluray` AACS-jellegű részét sem vesszük át. | Elfogadhatatlan. |

## 4. Technikai vázlat — csak a C irányhoz, csak a döntés után

(Nem indul.) A specifikációból kiolvasható szerkezet, amely a BDMV mellé kerülne:
- `AACS/` mappa: `MKB_RO.inf` (Media Key Block), `Unit_Key_RO.inf` (CPS-egységek kulcsai), `Content000.cer` (Content Certificate), `ContentHash000.tbl` (hash-tábla), `ContentRevocation.lst`, `AACSID.bin`/ID-k; mind a licencelt kulcsanyagon alapul.
- CPS-egységek: a `.m2ts` aligned unit-jainak (6144 bájt) titkosítása AES-128-CBC-vel, a 16 bájtos fejléc nyitva marad (a pontos mezőkiosztás a specifikációban; a lépés a CFA4-BLURAY-001 B1 utáni bővítés lenne).
- A `STREAM` fájlok hashelése a Content Certificate-hez.
A részletes terv csak akkor készül, ha a C irány jóváhagyott.

## 5. Mi marad érvényben addig

- A Blu-ray authoring (CFA4-BLURAY-001) titkosítatlan: ez **nem akadály** a B1–B5 fázisoknak.
- Az `oxideav-bluray` átvétele (MIT) az AACS-rész nélkül jóváhagyott; a `bdinfo-rs-core` (LGPL) csak referencia.
- A `specs/bluray/AACS_*` szöveg csak háttér-olvasás, kód és adatszerkezet nem kerül belőle a repóba jóváhagyás előtt.

## 6. Döntés (István, 2026-12-12) és a jóváhagyásra kért tartalom

Eldöntött: nincs AACS-kulcs, nincs AACS-titkosítás és nincs visszafejtés a nyilvános repóban; az AACS a nyilvános repóban zsákutca. A **C irány kizárva** (nincs licenc), a **D irány kizárva** (soha).

A megvalósítandó (jóváhagyás után, külön, kicsi PR): **B irány.** A Blu-ray-importnál, ha a lemezmappában `AACS/` mappa vagy `Unit_Key_RO.inf` van, a program ezt jelzi („AACS-védett lemez, nem importálható”), nem próbálja olvasni, nem keres kulcsot. A titkosítatlan lemez/mappa olvasható. Hozzá: hiba- és üzenetszöveg az `i18n/*.tsv`-be, teszt (AACS-mappa jelenléte → hibaüzenet, `Result`, nincs összeomlás).

Dokumentáció (ugyanebben a PR-ban): egy rövid bekezdés a `docs/licensing.md`-ben, hogy a CFA4 kizárólag titkosítatlan BDMV-t exportál, AACS-t nem ír és nem old fel, az okokkal (az AACS LA licenc robusztussági, megfelelőségi és titoktartási szabályai és a szabadalmi licenc nem egyeztethető a GPL-3-mal, 11. szakasz; a terjesztési csatornák kockázata), és hogy védett lemezhez a felhasználó a nyers BDMV-mappát külön, hivatalosan licencelt authoring-szoftverrel láthatja el.

Nem része ennek a tervnek: bővítmény-felület (plugin API) külső, felhasználó által szerzett AACS-könyvtárhoz (a `libaacs` mintájára). Ez külön döntés és külön terv lenne, jóváhagyás nélkül nem készül.

Jóváhagyva (2026-12-12): A + B, C és D kizárva, plugin API nélkül. A korábbi 3. kérdés (figyelmeztetés a titkosítatlan lemez lejátszhatóságáról a Qt6 export panelen) nyitva marad a megvalósító PR-ig, az ajánlás: egy mondat az export panelen.

Amíg nincs jóváhagyás: **nincs kód, nincs függőség, nincs AACS-kulcs a repóban.**

## Változásnapló

| Dátum | Változás |
|---|---|
| 2026-11-27 | Első változat: különterv, döntés a jogi tisztázás után. |
| 2026-12-12 | Jóváhagyva (István). `docs/licensing.md` bekezdés felvéve a B lépésbe (István javaslata). Jogi tisztázás (István): nincs GPL-3-kompatibilis licenc; B irány választva, C és D kizárva; 6. fejezet átírva. Jóváhagyásra vár. |
