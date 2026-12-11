# Kdenlive-import: effekt-paraméter és átmenet bekötés (KDN-1 / KDN-20 maradék), VÉGLEGES terv (2026-12-08)

**Állapot: VÉGLEGESÍTVE, JÓVÁHAGYVA** (István 2026-12-08 06:08Z). Nem PR (R1.14a). Véglegesítés után mehet a fejlesztés.
**Alap:** `CFA4-KDENLIVE-EXECUTION-PLAN-001` W1; a kódban: `crates/interchange/src/mlt.rs` (`effects`, `table_effect`, `transitions`), `data/kdenlive-effect-map.csv` (KDN-20 tábla).

## 1. Mi van a mainben
- A közös MLT-mag és a Kdenlive-import: profil, sávok, klipek, rések, sebesség, színklipek, jelölők, csoportok, a Volume effekt kulcskockákkal (`volume()`).
- A KDN-20 tábla az effekteket **alapértelmezett beállításokkal** hozza be (`table_effect`: a CFA4 effekt neve a táblából, a paraméterek nem), és jelenti az átvételt.
- Az **átmenetek és kompozíciók** egyáltalán nincsenek bekötve (`transitions()` csak figyelmeztet: „not imported yet").

## 2. Mi hiányzik, és miért nem kezdtem el
**a) Átmenetek (luma/mix a sávtractorban).** A `test-mix.kdenlive` szerint a Kdenlive-mix a sáv saját tractorában él: két lejátszási lista (A klip az elsőn, a partner B a másodikon, a B kezdete az átfedés kezdete), és egy `luma`/`mix` átmenet `in…out` időközzel, `reverse` jelzővel. Ma a második lista klipjei a CFA4-sávon átfedésként kezelődnek, az átmenet elvész. A leképezés (CFA4 `Transition`: `from`, `to`, `start`, `duration`, `align`, `reverse`) szemantikája (melyik oldal a kimenő, mit jelent a `reverse`, a `kdenlive:mixcut` értéke) a mintákból nem egyértelmű, és valódi Kdenlive nélkül nem ellenőrizhető. Téves leképezés csendben rossz vágást adna, ezért a javasolt lépés: előbb **olvasott-érték teszt a mintákon** (a dokumentum szerinti elvárások, mint a `mlt_kdenlive.rs`-ben), és csak utána a kód.
**b) Effekt-paraméterek.** A tábla `params` oszlopa csak a Kdenlive-nevek listája; a CFA4 paraméterazonosítókra és az értéktartományokra (pl. Kdenlive 0…1 → CFA4 −1…1) nincs leképezés (a `panner` sorban van egy megjegyzés). 532 sorra egyszerre nem érdemes; a gyakori effektek kellenek.

## 3. Eldöntve (István elfogadta 2026-12-08)
- két külön PR, időrendben. (1) *Átmenetek:* előbb a minta-elvárások (md-ben a gazdának), majd a luma → CFA4 keresztátúsztatás (video) és mix → keresztkeverés (audio) bekötése, a többi (composite, qtblend) továbbra is csak figyelmeztetés. (2) *Paraméterek:* az első 10 leggyakoribb effekt (fényerő, kontraszt, telítettség, hangerő már kész, panner, vágás/crop, átméretezés/pozíció, blur, színhőmérséklet, fade) paraméter-térképpel, a többi alapértelmezéssel marad.
Becslés: (1) 6–12 óra, (2) 6–10 óra (a terv 25–45 órás felső korlátján belül).
