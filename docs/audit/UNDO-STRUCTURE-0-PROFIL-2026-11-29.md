# UNDO-STRUCTURE-SHARING 0. lépés – profil (2026-11-29)

**Állapot:** FINAL, jóváhagyta István (2026-11-29). Terv: `plans/CFA4-UNDO-STRUCTURE-SHARING-001-FINAL-1.0.md`. Csak mérés, a repóban nem változtattam semmit.

**Gép:** felhős tároló, 4 mag. **Kód:** a #2035 ág (`bbd0b540`, `group_base` javítással), `--release`, `cfa4-engine` közvetlenül (`Session`, demo projekt, egy sáv, `timeline.place items` ugyanazzal a médiaelemmel). A mérőprogram a munkamenet scratchpadjén van, nem része a repónak. Nem referenciagép: a mérést ott meg kell ismételni (AGENTS.md).

| N klip | `timeline.place items` összesen | ms/klip | üres `Session::edit` | üres `edit_sequence` (N klipes sávon) | `Sequence::check` |
|---|---|---|---|---|---|
| 200 | 22 ms | 0,11 | 0,005 ms | 0,40 ms | ~0 |
| 1000 | 783 ms | 0,78 | 0,007 ms | 2,2 ms | 0,003 ms |
| 2000 | 2 393 ms | 1,20 | 0,009 ms | 3,7 ms | 0,006 ms |

Egy `timeline.place` egy másik sávra (a nagy sáv érintetlen): 0,40 / 2,2 / 3,7 ms, vagyis ugyanannyi, mint az üres `edit_sequence`.

**Megállapítások**
1. Release-ben a 2000 klipes tömeges place **2,4 s**, nem 11 s (az a dev-build). A növekedés négyzetes: klipenként 0,11 → 0,78 → 1,2 ms.
2. Az üres `Session::edit` olcsó (5–9 µs), mert a szekvencia megosztott marad. Az `edit_sequence` ára a szekvencia mély klónjával arányos: **≈ 1,8 µs/klip**, és ez egy érintetlen sáv melletti szerkesztésnél is megvan (a teljes szekvencia klónozódik).
3. `Sequence::check()` elhanyagolható (6 µs): a korábbi gyanúm erre nem igazolódott.
4. A korábbi egyszerű-klipes mérés (223 µs/2000 klip) **alulbecslés volt ~16×**: a valódi klipek (effektek, nevek stb.) nehezebbek. Ezzel a szekvencia-klón valóban a fő költség, ami a B megközelítést (megosztott sáv/klip) erősíti, az A0-t pedig a tömeges útra elégnek mutatja.
5. Nem választottam szét: az edit-algebra (átfedés-keresés) saját költségét és a `p.clone()` pillanatkép részét a 3,7 ms-on belül. Az A0 utáni újramérés megmutatja, mi marad.

**Küszöb (D2: ≤ 1 s a 2000 klipes place, ≤ 5 ms egy szerkesztés 10 000 klipen):** jelenleg 2,4 s, és 10 000 klipen az egy szerkesztés ≈ 18 ms (lineáris extrapoláció, nem mért) → mindkettő nem teljesül.

**Következő lépés a terv szerint:** A0 (tranzakciós csoport, a 4 plusz pillanatkép megszüntetése), de ehhez a #2035 beolvasztása kell (egy PR = egy téma), és a fejlesztés az István által jóváhagyott terv szerint indulhat. Mivel az egyedi szerkesztés 10 000 klipen a küszöb fölött marad, valószínű, hogy B is kell.
