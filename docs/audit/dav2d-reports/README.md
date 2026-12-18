# dav2d hibajelentések (beküldésre kész)

Hová: https://code.videolan.org/videolan/dav2d/-/issues (bejelentkezés kell; nekem nincs fiókom ott).

Mindhárom jelentéshez másold be a `common.txt` "Environment" blokkját is, és csatold a megnevezett fájlokat a `files/` mappából.

| Jelentés | Fájl(ok) |
|---|---|
| `01-ras-switch-frame.md` | `files/420-8bit-ras.ivf`, `files/420-8bit-ras.md5cmp.txt` |
| `02-422-chroma-inter.md` | `files/422-8bit.ivf`, `files/422-8bit.md5cmp.txt`, `files/422-10bit.ivf` |
| `03-444-chroma-inter.md` | `files/444-8bit.ivf`, `files/444-8bit.md5cmp.txt` |

Ellenőrizve 2026-11-14-én: dav2d 18641bb (CFA4 pin), AVM v1.0.0 (966a7d7) avmdec referenciával; egy- és többszálon, SIMD-del és anélkül (`--cpumask 0`) ugyanaz az eredmény.
