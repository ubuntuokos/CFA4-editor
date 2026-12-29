# ADR 0018 – Rendszerszintű komponensek (root-segéd)

**Dátum:** 2026-11-28 (a tárolóba írva 2026-12-06) · **Állapot:** elfogadva (a tulajdonos, `ubuntuokos`,
2026-11-28, a [CFA4-SETTINGS-HW-003](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SETTINGS-HW-003.md) D1 döntése) ·
**Érintett rész:** új `apps/cfa4-system-helper`, `apps/cfa4-cli` (serve `system.*`), a Qt6 Beállítások
„Rendszerszintű beállítások (root)” oldala, `packaging/linux/org.cfa4.system-helper.policy`.

**Számozás:** a terv ezt ADR-0017-ként említi; az a szám időközben foglalt lett
([ADR-0017-context-budget](ADR-0017-context-budget.md)), ezért ez az ADR a 0018-as számot kapta. A tartalom a
terv 3. pontjával azonos.

## Döntés

1. A CFA4 (GUI, `cfa4-cli serve`, vezérlőcsatorna, MCP) **soha nem fut rootként**, és nem futtat tetszőleges
   root-parancsot.
2. Minden rendszerszintű változtatás egy úton megy: **ellenőrzés (root nélkül) → tervezet (root nélkül)
   → jóváhagyás a CFA4 ablakában → `pkexec` jelszókérés → végrehajtás a segédprogramban → utóellenőrzés**.
3. A segédprogram zárt igélistát (`status`, `check`, `plan`, `apply`, `disable`, `uninstall`) és zárt
   komponenslistát (`gpu-access`, `vaapi-drivers`, `npu-check`) fogad el. Paramétert csak a komponens saját,
   ellenőrzött mezőjeként kap: a felhasználót a `pkexec` által adott `PKEXEC_UID`-ból számolja, nem a hívótól
   veszi át. A futtatható parancsok is zárt táblából jönnek (`gpasswd -a|-d <felhasználó> render|video`,
   `apt-get install|remove` a VA-API csomagokra), abszolút úttal, tiszta környezettel.
4. Jóváhagyás nélkül semmi nem fut: ügynök (vezérlőcsatorna, MCP) is csak tervezetet kérhet. A végrehajtást
   a `pkexec` jelszókérése (`auth_admin`, megjegyzés nélkül, HW-003 D4) mindig a felhasználóhoz köti. Az `apply`
   rootként újra elkészíti a tervezetet, és csak akkor futtatja, ha az bájtra egyezik a jóváhagyottal, és
   annak SHA-256-ja egyezik a kapott kivonattal.
5. Minden komponensnek van visszavonása (`disable` a `gpu-access`-re, `uninstall` a `vaapi-drivers`-re), és a
   segédprogram csak azt vonja vissza, amit maga csinált (`/var/lib/cfa4/system-helper/state.json`). Hibánál a
   már elvégzett lépések visszagördülnek. Minden lépés a rendszernaplóba is kerül (`cfa4-system-helper`).
6. Gyártófüggetlenség: a keret bármely gyártó komponensét fogadja. Gyártóhoz kötött komponens (például a
   GPU Unlock) csak opcionális lehet, és semmilyen CFA4-funkció nem függhet tőle. A gyártói GPU-meghajtót a
   CFA4 nem telepíti.
7. Licenc: GPL-2.0-only komponenst (például a GPU Unlock) a CFA4 nem tartalmaz és nem terjeszt.
8. A `deck-udev-rule` komponens (CFA4-HW-CONTROL-SURFACES-001, AC-12, 2026-12-18, a tulajdonos jóváhagyásával)
   egyetlen fájlt ír: `/etc/udev/rules.d/71-cfa4-deck-adapters.rules`. A tartalma a segédprogramba fordításkor
   rögzített, a katalógusból generált fájl; a hívó útvonalat vagy tartalmat nem ad. Zárt belső lépések
   (`udev-rule install|remove`) és két `udevadm` parancs tartozik hozzá. Idegen fájlhoz és szimbolikus
   hivatkozáshoz nem nyúl. A Beállítások gyökéroldalán nem szerepel, a Vezérlők oldal használja
   ([`docs/control-surfaces-access.md`](../control-surfaces-access.md)).

9. A `secret-vault` komponens (D-SB2, 2026-12-22, a tulajdonos jóváhagyásával) opcionális LUKS2 +
   `systemd-creds` keményítés a Secret Brokerhez; a `cfa4-secret-broker` e nélkül is működik tiszta Rust
   `Argon2id` + `AES-256-GCM` vaulttal. Zárt, fordításkor rögzített útvonalakat és tartalmakat kezel
   (`/var/lib/cfa4/vault`, `/var/lib/cfa4/vault/mnt`, `/etc/cfa4/vault-cred` `0700`;
   `/etc/cfa4/vault-cred/vault.conf` `0600`; `/etc/systemd/system/cfa4-secret-vault.service` és
   `cfa4-secret-vault.target` `0644`), zárt lépésekkel (`secret-vault install|remove`,
   `systemctl daemon-reload`) és `uninstall` visszavonással. Idegen fájlhoz és szimbolikus hivatkozáshoz
   nem nyúl; eltávolításkor a meglévő titkosított képfájlt (`container.img`) és kulcsot (`vault.key.cred`)
   megőrzi.

10. A `postgresql` komponens (CFA4-DATA-PG-001 2.8 PG-V3, 2026-12-28, a tulajdonos jóváhagyásával) a feladatsor és
    az AI PostgreSQL-kiszolgálóját adja. Ha a gépen nincs PostgreSQL, a terv a terjesztett (Ubuntu `postgresql`
    csomag által megkívánt) főverziót és a `postgresql-<N>-pgvector` csomagot telepíti, majd lefuttatja a
    `cfa4-db-setup`-ot a jóváhagyó felhasználóra; ha van 18-as vagy újabb főverziójú kiszolgáló, semmit nem
    telepít (legfeljebb a `cfa4-db-setup` fut, ha a felhasználónak még nincs `db.toml`-ja); ha csak 18-nál
    régebbi van, nem nyúl hozzá (`DB_SERVER_TOO_OLD`). Zárt parancsok: `apt-get install` kizárólag
    `postgresql` és `postgresql-<N>-pgvector` (N ≥ 18) csomaggal, és `cfa4-db-setup --os-user <felhasználó>`
    (nem `root`, nem `postgres`). Adatbázis-kiszolgálót a segédprogram **soha nem távolít el és nem frissít**:
    nincs visszavonó igéje (`uninstall`/`disable` elutasítva). A Beállítások gyökéroldalán nem szerepel, azonosító
    alapján kérhető (`system.plan`/`system.apply`), mint a `deck-udev-rule`.

## Következmények

- Új bináris: `/usr/libexec/cfa4/cfa4-system-helper` (L6, `cfa4-route`-ot csak a sysfs-leltárhoz használja).
- Polkit-művelet: `org.cfa4.system-helper` (`/usr/share/polkit-1/actions/`), csak ezt az egy programot engedi.
- A tesztek hamis gyökéren (`--root`) futnak, valódi `gpasswd`/`apt-get` nélkül; a valódi `apply`/visszavonás
  a referenciagépen a tulajdonos ott adott megerősítésével történik (deferred-physical-tests).
