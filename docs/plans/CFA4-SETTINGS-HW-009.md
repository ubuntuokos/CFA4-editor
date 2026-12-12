# CFA4-SETTINGS-HW-009 — Kategória a Kijelzők, Tárolóeszközök és Kamerák beállításainak

- Állapot: **FINAL 1.0** — jóváhagyta István, 2026-12-12 („jóváhagyom véglegesítsd”)
- Dátum: 2026-12-08
- Tároló: `ubuntuokos/CFA4-editor`
- Előzmény: HW-004 (F) és HW-005 (I), mindkettő FINAL 1.0, a kód a `main`-ben

## 1. Miért kell

A HW-004 F és a HW-005 I három új motorkulcsot vett fel. Ezek eltérnek a tervtől, mert séma-kategória nélkül kerültek be:

| Kulcs | Oldal | Értékek |
| --- | --- | --- |
| `displays.fullscreenPlayback` | Kijelzők | `auto` vagy egy kijelző rendszerneve |
| `storage.lowSpaceGb` | Tárolóeszközök | 0–100 000 GB, 0 = automatikus |
| `cameras.onCardInserted` | Kamerák és kártyaolvasók | `nothing` / `notify` / `openMediaBrowser` |

Ennek a következményei:

- A `prefs.schema` nem írja le ezeket a kulcsokat. Így a vezérlőcsatorna és az MCP nem látja őket mezőként. Ez ütközik az „Everything is agent-drivable” elvvel.
- A három Qt-oldal szerepel a `QT_ONLY_PAGES` listában. Emiatt a „Visszaállítás alapértékre” gomb nem működik rajtuk.
- A Qt-oldalak saját kódból építik a mezőket, nem a sémából. Ez eltér a Hangeszközök és a Memória oldal mintájától: ott séma-kategória van, és mellette egyedi sor (`Row::Custom`).

István döntése (2026-12-08): a kategória nélküli megoldás **nincs rendben**.

## 2. Javasolt megoldás

A három oldal ugyanazt a mintát kapja, mint a Memória (`memory`) és a Hangeszközök (`audioHardware`).

1. **Motor (`crates/engine/src/settings.rs`):** három új `Category` a `hardware` csoportban, a meglévő hardveroldalak után:
   - `displays` („Displays”): `Row::Custom("displayDevices")` és `displays.fullscreenPlayback` (Choice; a lehetséges kijelzőket a Qt tölti fel).
   - `storage` („Storage Devices”): `Row::Custom("storageDevices")` és `storage.lowSpaceGb` (int, 0–100 000 GB).
   - `cameras` („Cameras & Card Readers”): `Row::Custom("cameraDevices")` és `cameras.onCardInserted` (Choice, három érték).

   Mindhárom mező `wired: true`, mert a Qt GUI-ban hatnak.
2. **Qt (`python/cfa4_qt/panels/`):**
   - A `displays`, `storage` és `cameras` kikerül a `QT_ONLY_PAGES` listából, így a Visszaállítás gomb működik.
   - Az eszközlistát és a Beállítások fület a Custom sor építi. A mező a sémából jön, ahogy a Memória oldalon (`memoryDevice`).
   - A Kijelzők választómezőjének elemei továbbra is a QScreen-ből jönnek.
   - A kategóriagombok száma nem változik, mert az oldalak eddig is megvoltak. Nem lesz dupla gomb.
3. **Tesztek:**
   - Az engine `display_and_storage_prefs_are_settable_and_clamped` tesztje és a kamerás párja azt ellenőrzi, hogy *van* kategória, a `group` értéke `hardware`, és a `prefs.schema` visszaadja a mezőket.
   - A Qt beállítás-tesztekben új eset: Visszaállítás után a mező az alapértéket mutatja.
4. **Dokumentáció:** `docs/settings-menu.md` és `docs/qt-parity.md` sor, továbbá a 32 nyelvű fordítás, ha új szöveg kell.

## 3. Egui

István korábbi döntése szerint a felület kizárólag Qt6, és az egui kódjához nem nyúlunk. Ezért ez a terv az egui-hoz nem ír kódot. A régi egui-ablak a kategórialistát automatikusan a sémából építi, így ott is megjelenhet a három oldal, de ennek a tervnek ez nem célja, és ehhez nem nyúl. Ugyanez a helyzet ma a Memória oldallal.

## 4. Szállítás

Egy PR, friss `main`-ből (`claude/project-thread-tk0q4d-hw009`), egy témával. Átvétel:

- `cargo xtask ci`, valamint az engine és a cli tesztjei zöldek;
- ruff, mypy és a Python-tesztek zöldek;
- a három oldalról új Qt-képernyőkép.

## 5. Jóváhagyás

- [x] A terv jóváhagyva (FINAL 1.0, István, 2026-12-12)
