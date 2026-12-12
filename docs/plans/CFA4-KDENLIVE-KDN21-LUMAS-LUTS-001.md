# KDN-21 — CC0 lumák és LUT-ok eszközként (W2) — döntési jegyzet

*2026-11-28, tervezet jóváhagyásra, nincs PR.*

## Mi van a Kdenlive-forkban (fagyasztott, 2026-11-22)

| Mit | Hol | Mennyi | Licenc (REUSE.toml) |
|---|---|---|---|
| Luma-maszkok (szürkeárnyalatos PGM, P5) | `data/lumas/PAL/` (720×576) és `data/lumas/HD/` (1920×1080) | 18+19 fájl; PAL **7,2 MB**, HD **~36 MB** | CC0-1.0, Massimo Stella |
| Kreatív LUT-ok (`.cube`, 16³) | `data/luts/` | 4 fájl (BLUE_TINT, CINEMATIC, GREEN_TINT, TEAL_ORANGE), ~2 MB | CC0-1.0 |

Mindkettő CC0, tehát GPL-kompatibilis és bármilyen módon szállítható; a repó szabálya szerint minden fájlhoz `.attribution` oldalfájl és `ATTRIBUTION.md`-bejegyzés kell (`cargo xtask assets`). A `.cube` a kapu szerint eszköz; a `.pgm` nem szerepel az eszközkiterjesztések között, de a licenc és a szerző megőrzése miatt ugyanígy kezelném.

## Amit a CFA4 már tud

- A Lumetri a `builtin:<id>` LUT-okat kódból generálja (kamera-log → Rec. 709), és külső `.cube` fájlt is betölt; a **mellékelt kreatív LUT-ok** nincsenek.
- A gradient/luma-átmenetek (`gradient_wipe`) matte-képet kapnak paraméterként; **szállított luma-készlet** nincs.

## A döntés (egy)

A luma-készlet mérete miatt kell a tulajdonos döntése, mert a repó és a kiadási csomag méretét érinti:

- **A (ajánlott): 4 LUT + a PAL luma-készlet (kb. 9 MB) a repóban és a csomagban.** A PAL-maszkok szürkeárnyalatosak és sima átmenetek, a használatkor tetszőleges felbontásra méretezhetők (HD-ban sincs látható különbség); az egészet kb. 9 MB-ért kapja a felhasználó, internet nélkül is.
- **B: csak a 4 LUT most (2 MB), a lumák külön letölthető csomagként.** Kisebb a repó, de a luma-átmenetek letöltés nélkül nem működnek.
- **C: LUT + PAL + HD (kb. 45 MB).** Nincs méretezés, de a HD-készlet felesleges a PAL mellett.

## Teendő az A választása után (kb. 6–10 ó, a terv szerint)

1. A fájlok az `assets/lumas/` és `assets/luts/` alá, fájlonként `.attribution` (szerző, forrás: a fork SHA-ja, CC0-1.0) és `ATTRIBUTION.md`-bejegyzés; `cargo xtask assets` zöld.
2. A 4 LUT a Lumetri „Creative Look” listájába `builtin:`-szerű azonosítóval (tesztelve: betöltés, a LUT mérete, azonos kimenet a külső `.cube` betöltésével).
3. A luma-készlet a gradient-átmenet beépített matte-listájába (PGM-olvasó, méretezés; teszt: minden fájl beolvasható, a szürkeérték-tartomány ép).
4. `docs/control-protocol.md`: a lista-parancsok leírása; a kiadási csomag mérete a `docs/audit/` megfelelő sorában.

Nem része: a „átmenet-előnézetek” (miniatűrök) — azok a Qt-felület feladata, külön szelet.
