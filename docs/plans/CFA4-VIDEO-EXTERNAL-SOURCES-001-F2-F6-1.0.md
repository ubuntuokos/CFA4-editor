# CFA4-VIDEO-EXTERNAL-SOURCES-001 – F2–F6 megvalósítási terv

> **Kanonikus példány: [CFA4-Plans `CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md); ez a másolat nem érvényes** (a CFA4-Plans a legfrissebben elfogadott; István, 2026-12-25, a Plans #406 átvitel után; CFA4-PLANS-DUPLIKACIO-001 10. fejezet). A szöveg alatta változatlan.

> **Állapot:** JÓVÁHAGYVA – végleges (F2–F6-1.0). Horváth István 2026-12-07-én 04:45-kor (Europe/Budapest) jóváhagyta: „F2–F6 megvalósítási terv jóváhagyom és véglegesítsd azután mehet a fejlesztés”. A tervezet 0.1 tartalma változatlan; csak ez az állapotsor, a 9. fejezet és a fájlnév változott.
> **A jóváhagyás hatálya:** a tervre és a 2. fejezet sorrendjére szól. Az F2 szolgáltatóválasztása (K-1) **nincs eldöntve**, ezért az F2 csak az István által megnevezett szolgáltatókkal indul; az F6 a PG-4 kapujáig blokkolt.
> **Miért van rá szükség:** István 2026-12-07-én az F2–F6 fázisokat engedélyezte („f2-f5 mehet”, „f6 is”). Az engedély a fázisok indítására szól. Az F1 mintájára (F1 terv, E-1–E-3) minden fázis kódja előtt van egy jóváhagyott, a valós tárolóállapotra írt terv, és a fő terv E-2 pontja kifejezetten előírja az F3 újraírását. Ez a fájl ezt a tervet adja; **amíg nem hagyod jóvá, kódot nem írok** (R1.2a).
> **Forrás:** `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` (8. fejezet, 5. fejezet, 10. fejezet) és a tároló mai állapota (`main`, 2026-12-07). Amit nem néztem meg, azt „[ellenőrizendő]” jelöli.

## 1. Ami már megvan (tények)
- **F0** (#37) és **F1 terv** beolvasztva. **F1 kód: PR #172**, Ready for review, Gazda: #223; a blokkoló teljes validáció zöld volt, a `main`-nel kétszer is ütközött (render-leltár), mindkétszer beolvasztottam. **Amíg a #172 nincs a `main`-en, az F2-n kívül egyik fázis sem indulhat** (R1.5: új ág friss `main`-ből; nyitott PR ágára nem építek; az F4–F6 az F1 típusait használja).
- **`cfa4-fetch` és `crates/fetch-client` (L3) létezik** (`apps/cfa4-fetch/src/main.rs` 309 sor, `crates/fetch-client/src/lib.rs` 409 sor, README: a motor nem nyit hálózatot, a letöltés `ureq`+rustls-szel csak a `cfa4-fetch`-ben, a `fetch` sandbox-profillal önlezárva; `Request`/`FileSpec`: https, méret, SHA-256). A fő terv 5.1–5.7 ezt még „új programnak” írja: ezért kell az F3 újraírása.
- **`crates/sandbox`** (`linux.rs`, `profile.rs`, `probe.rs`) létezik; hogy a `fetch` profilt a `cfa4-fetch` ma már alkalmazza-e: [ellenőrizendő] (a fő terv szerint az F3 belépési kapuja).
- **PG-4 belépési kapuja** (DATA-PG terv, 457. sor): „Qt 6 átállás és egui-eltávolítás kész (P2); PG-3 kész”. Az egui ma még a tárolóban van (CLAUDE.md), tehát **az F6 kapuja nem teljesül**.

## 2. Javasolt sorrend és kapuk
| Fázis | Mi | Kapu (fő terv 8. fejezet) | Ebben a tervben |
|---|---|---|---|
| F2 | Jogi kapu | F0 ✓ | Indítható most, kód nélkül; **a döntés a tiéd** (3. fejezet) |
| F3 | `cfa4-fetch` bővítés, KDN-18-mag | F1 beolvasztva; SECURITY B-fázisok | Az újraírt terv a 4. fejezet; kód csak jóváhagyás után |
| F4 | S0 Qt6-import (SRT/VTT/átirat/oEmbed-JSON fájlból) | F1 beolvasztva | 5. fejezet; hálózat nélkül, ezért ez az első kódos fázis |
| F5 | S1 és engedélyes letöltés | F2 ≥1 leíróval, F3, F4 | 6. fejezet; **nulla leírónál nem indul** |
| F6 | `mi.external_ref` | PG-4 kész | **Blokkolt**, 7. fejezet |

Javasolt végrehajtás: #172 beolvasztása → F4 és F3 terv-jóváhagyás → F4 kód → F3 kód → F2 döntések → F5 → (PG-4 után) F6. Az F2 a kód-fázisokkal párhuzamosan haladhat, mert nem kód.

## 3. F2 – Jogi kapu (nem kód)
- Szolgáltatónként (oEmbed-metaadat és/vagy letöltés) egy leíró jelölt, a fő terv 4.5 mezőivel: `tos_source`, `tos_date`, `tos_quote`, `tos_permits`, `legal_gate`, GDPR-értékelés (`author_name`, napló), licencszöveg.
- **Én nem döntök jogi kérdésben.** Elvégezhetem az ÁSZF-szövegek begyűjtését és idézését (forrás, dátum, szó szerinti idézet), de a „megengedi-e” és a `legal_gate` bejegyzés a tulajdonosé. YouTube-letöltés nincs (1.3). A tiltólista (6. fejezet) és az S2-kizárás érvényes.
- Kimenet: döntési bejegyzés szolgáltatónként; **nulla leíró is érvényes kimenet**, és az F5-öt akkor nem indítjuk.
- **Kérdés (K-1):** melyik szolgáltatókat vizsgáljam meg elsőként? Javaslatom: a nyílt, kifejezetten oEmbed-et kínáló szolgáltatók közül kettőt-hármat, a te listád szerint; én nem nevezek meg olyat, amelynek az ÁSZF-jét nem olvastam el.

## 4. F3 – újraírt terv (E-2)
- **Cél:** a meglévő `cfa4-fetch`-et és `fetch-client`-et bővíteni, nem újat írni: szolgáltatóleíró-alapú host-engedélylista (5.2), három kapcsolószint és kill-switch (5.4), korlátok (5.5), titokkezelés (5.6), napló (5.7), jóváhagyó ablak (5.3, Qt6).
- **Első lépés (felmérés, kód nélkül):** a valós `cfa4-fetch` és `fetch-client` összevetése az 5.1–5.7 pontokkal: mi van meg, mi hiányzik (host-lista, kapcsolók, napló, a `fetch` profil tényleges alkalmazása). Az eredmény egy eltérési táblázat; a fő terv 5. fejezete csak ennek alapján módosul, külön jóváhagyással.
- **Speech-letöltés (V-12):** a fő terv szerint át kell költöztetni; a README szerint már a `cfa4-fetch`-en megy. Ellenőrizendő, hogy a motor crate-jeiben nincs-e `ureq`.
- **Nyitott tény:** a Hugging Face átirányítási hostjai (fő terv 12.): valódi szolgáltatással futó, kézi, jelölt teszt állapítja meg.
- **Átvételi feltétel:** a fő terv 8. fejezetének F3 sora, a valós állapotra igazítva.

## 5. F4 – S0 Qt6-import
- Importpanel a `python/cfa4_qt/`-ban (R5.7), SRT, VTT, átirat-JSON, oEmbed-JSON **fájlból**; `ExternalRecord` `UserFile` eredettel, az F1 `repair_external` szabályaival (csak engedélyezett mezők, https-URL).
- Parancsok a motorban (minden parancs; id, címke, menüút, paraméterek), `cfa4-cli serve` felett, automation-id minden widgethez; fordítások az `i18n/*.tsv`-be (R5.8, R1.10: csak a saját sorok).
- Tesztek: Qt6 valódi motoros teszt, hálózat nélkül; hibás/ellenséges bemenet (R2.4) regressziós tesztekkel.
- **Bemeneti korlátok** (DP-17, Horváth István, 2026-12-13 20:43; ellenőrizve a `main` `05dcbbb` kódján, `crates/engine/src/external_import.rs`): egy fájl legfeljebb 32 MiB (`MAX_FILE_BYTES = 32 << 20`, 27–28. sor); egy átirat legfeljebb 2 000 000 szó (`MAX_WORDS`, 30. sor); legfeljebb 256 beszélő (`MAX_SPEAKERS`, 32. sor); egy szó `start` és `end` ideje 0 és 10⁶ másodperc között, a határokat beleértve (`MAX_SECONDS = 1.0e6`, 34. és 137. sor). oEmbed-JSON csak `version == "1.0"` és érvényes `type` mellett fogadható el; az érvényes `type` a kódban `photo`, `video`, `link` vagy `rich` (114–120. sor).
- **Ütközés-jelzés:** a Qt GUI nem blokkoló tesztjei ma pirosak (egui-paritás); az F4 új tesztjei ezektől függetlenek legyenek.

## 6. F5 – S1 és engedélyes letöltés
- Az F2 leírói élesben a három kapcsolóval és jóváhagyó ablakkal; a letöltés a KDN-18-on át, hash-ellenőrzéssel, helyi importtal. AC-1–AC-16 PASS, plusz kézi futás valódi szolgáltatással (jelölt, nem CI).
- **Nem indul**, amíg nincs F2-leíró. Ha az F2 nulla leírót ad, az F5 üres kimenettel zárul, és ezt jelentem.
- **Első F2-leíró:** `data/external-providers/download-wikimedia-commons.toml` (`download:wikimedia-commons`, István, 2026-12-22; F2 szolgáltatólista 6. fejezet).
- **DP-6 letöltési mód (István, 2026-12-13):** a méret a HEAD-válasz kötelező `Content-Length`-jéből jön (ha nincs, nincs letöltés; ennél nagyobb nem lehet), a SHA-256 a futás eredménye, a szolgáltatói `sha1` letöltés után összevetendő.
- **Wikimedia Commons feltételek (F5-ben kódban, István, 2026-12-22):**
  1. A `User-Agent` kötelező kapcsolattartási adata: `https://github.com/ubuntuokos/CFA4-editor` (üres vagy általános UA-val nincs kérés).
  2. Soros kérések (egyszerre egy).
  3. Licenc-engedélylista (`extmetadata`): **CC0, Public Domain, CC BY, CC BY-SA**; a szerző kötelezően kiolvasható. **NC, ND és fair use tiltva**, az elutasítás naplózva.
  4. `ShareAlike` licencnél az `ExternalRecord` ShareAlike-jelzést és a licenc nevét kapja, ami a felületen látszik.
- **Kötelező tesztek:** hiányzó `Content-Length`, nem engedett licenc, hiányzó szerző, ShareAlike-jelzés, eltérő `sha1`.

## 7. F6 – `mi.external_ref`
- Belépési kapu: PG-4 (Qt6-átállás, egui-eltávolítás, PG-3 kész). **Ma nem teljesül, ezért az F6 nem indul.** Ha a kapu más sorrendet engedne, az a DATA-PG terv módosítása, nem ez a projekt dönti el (R1.3).
- Tartalom a fő terv 4.7 és 7. fejezete szerint; ezt a tervet a kapu teljesülésekor frissítem.

## 8. Kockázatok és ütközések
- A #172 ütközik a `main`-nel, ha mások render-leltárat érintő PR-ja beolvad; mindig a `main` beolvasztásával oldom meg (átírás nélkül).
- `xtask/src/main.rs` LAYERS: lehetséges ütközés a nyitott PR #20-szal [ellenőrizendő]; ütközésnél nem dolgozom az érintett soron (R1.4).
- A szolgáltatói ÁSZF-ek változnak: 365 napos elévülés (4.5).

## 9. Döntések (István, 2026-12-07)
1. A terv és a sorrend (#172 → F4 → F3 → F2 döntések → F5; F6 a PG-4 után) jóváhagyva.
2. **K-1 nyitott:** a szolgáltatók listáját István még nem adta meg; nélküle az F2 nem indul, és az F5 sem.
3. Az F3 kód nélküli felmérése (4. fejezet, első lépés) a jóváhagyással indítható; a felmérés eredménye (eltérési táblázat) külön md-fájl, és a fő terv 5. fejezete csak külön jóváhagyással módosul.

4. (2026-12-19) A leírók szövegének nyelve az (a) változat; a felhasználó nem adhat saját leírót; a leírók a csomag `share` könyvtárából jönnek (10. fejezet).

## 10. Fordítás és csomagolás (István jóváhagyta, 2026-12-19)
Forrás: `/mnt/project-files/external-sources/CFA4-VIDEO-EXTERNAL-SOURCES-001-NYELV-CSOMAGOLAS-ELLENORZES-2026-12-19.md` (N-1, N-2/1, N-3, C-1, C-3).

**10.1 Fordítás (N-1, N-2/1).** Minden Qt-t érintő lépés (F3.5, F4-Qt, F5 importpanel és szolgáltatóválasztó, F6) átvételi feltétele:
- az új `tr()`/`fmt()`/`N_()` szövegek **mind a 32 teljes katalógusban** (`i18n/<nyelv>.tsv`, plusz brit eltérésnél `en-gb.tsv`) **100%-on** megvannak ugyanabban a PR-ban (`python/tests/test_i18n_complete.py` kapuval: 100%, nincs 98%-os engedmény, angol forrásmásolat elutasítva, helyőrző- és brit helyesírás-ellenőrzés, az `i18n/required/baseline-missing.json` küszöb csak csökkenhet; István döntése, 2026-12-21);
- csak a saját sorok, a fájl végére (R1.10);
- a motor soha nem ad angol mondatot a felhasználónak szánt mezőben: a „mi hagyja el a gépet” és hasonló mezők **kódok** (`url`, `ip`, `user_agent`), a Qt fordított mondatot mutat (az F3.5-ben megvalósítva).

**10.2 Leírók nyelve (N-3, döntés: a).** A leíró TOML mezői (`licence_note`, `setup_note`, ÁSZF-forrás) angolul, a szolgáltató szavaival (idézet, mint a `legal_gate` anyaga); a körülöttük lévő felirat fordított. Nincs `licence_note.<nyelv>` változat (jogi szöveg fordítása jogi kockázat).

**10.3 `cfa4-fetch` csomagolása, Flatpak-hálózat és TLS/CA (C-1).** A `cfa4-fetch` a main-en benne van a csomagban (`package.sh`, `nfpm.yaml`, flatpak és bundle, `scripts/release/verify_cfa4_packages.py`, `test_install.py`).
- **Flatpak hálózati engedély (István döntése, 2026-12-21):** mindkét Flatpak manifest (`packaging/linux/flatpak/io.github.ubuntuokos.cfa4.yml` és `io.github.ubuntuokos.cfa4.bundle.yml`) megkapja a `--share=network` engedélyt, hogy a felhasználó által bekapcsolt és kérésenként jóváhagyott, saját sandboxban futó `cfa4-fetch` működjön Flatpak alatt is (a hálózat alapértelmezés szerint továbbra is KI, host-szintű fájlrendszer-elérés továbbra sincs).
- **Csomagolt TLS/CA-ellátás (AppImage és Flatpak):** a `cfa4-fetch` `rustls` + `RootCerts::PlatformVerifier` hitelesítést használ (`apps/cfa4-fetch/src/main.rs`), és a sandbox profil a `SSL_CERT_FILE` / `SSL_CERT_DIR` útvonalakat olvasható `tls_roots`-ként átengedi. **AppImage** alatt a futtató host rendszer CA-tanúsítványtárát (`/etc/ssl/certs`, ill. `SSL_CERT_FILE`/`SSL_CERT_DIR`) használja, az AppImage nem csomagol külön elavuló CA-köteget és az `AppRun` nem írja felül a host CA-változóit. **Flatpak** alatt az `org.freedesktop.Platform` futtatókörnyezet `/etc/ssl/certs` CA-tárát (valamint opcionális `SSL_CERT_FILE`/`SSL_CERT_DIR` beállítást) használja.
- **Átvételi feltétel (F3, F5):** a `scripts/release/verify_cfa4_packages.py` (mind a 4 csomagformátumra: `.deb`, AppImage, Flatpak, `tar.gz`) és a `packaging/linux/test_install.py` tartalmazza és ellenőrzi a `cfa4-fetch`-et és a leírókat; AppImage és Flatpak alatt HTTPS TLS/CA-ellenőrzéssel igazolt.

**10.4 Leírók terjesztése (C-3, F5 előfeltétele).**
1. Telepítés: deb `/usr/share/cfa4/external-providers/`, flatpak `/app/share/cfa4/external-providers/`.
2. Keresés: a futó program melletti `../share/cfa4/external-providers/`; fejlesztéshez felülírás a `CFA4_EXTERNAL_PROVIDERS` környezeti változóval (a `CFA4_FETCH` mintájára); PATH-keresés nincs.
3. Csomaglépések: `package.sh`, `nfpm.yaml`, flatpak és bundle, `scripts/release/verify_cfa4_packages.py`, `test_install.py`.
4. A 365 napos ÁSZF-elévülés a csomagban is él: a régi kiadás leírója „ÁSZF-ellenőrzés esedékes” állapotba kerül, ez látszik a Beállításokban.
5. **Döntés:** a felhasználó **nem adhat** saját szolgáltatói leírót (a jogi kapu megkerülése lenne); a leírók csak a csomag `share` könyvtárából jönnek.
6. Licenc/SBOM (C-4): az új programok függőségei a teljes workspace `cargo metadata`-ból automatikusan bekerülnek; a tényleges megjelenést az F5 átvételénél ellenőrzöm, `cargo deny` zöld.

## 11. Változásnapló
| Dátum | Változás |
|---|---|
| 2026-12-19 | 10. fejezet (Fordítás és csomagolás) és a 9. fejezet kiegészítése: István jóváhagyta az N-3 (a) és C-3 (nincs felhasználói leíró) döntést és a javaslatokat. |
| 2026-12-21 | §10.1 egységesítve a 100%-os `test_i18n_complete.py` kapura; §10.3–10.4 frissítve (`--share=network` Flatpakban, `scripts/release/verify_cfa4_packages.py`, TLS/CA AppImage és Flatpak alatt; István, 2026-12-21). |
| 2026-12-22 | 6. fejezet kiegészítése: első F2-leíró (Wikimedia Commons), DP-6 letöltési mód és a Wikimedia Commons F5-feltételei (István, 2026-12-22). |
