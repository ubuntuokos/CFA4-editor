# BacklotHub – tervfájl (backlothub)

Egy projekt, egy tervfájl (R1.14b). A BacklotHub korábbi tervei, G1/G2 jelentései és jegyzőkönyvei a [`backlothub/`](backlothub/) mappában vannak, és az összevonandó fájlok listáján maradnak, amíg fejezetként be nem kerülnek ide. Tulajdonosi döntés: István, 2026-12-19 („jóváhagyom”, a „Tervfájl + jegyzőkönyvek” döntéskártyán).

## 1. Áttekintés

- Modulok: `python/cfa4_backlothub/` (audit, termelés, struktúra, workflow, feladat, műszerfal, keresés); felület: `cfa4-backlothub-qt`.
- Beolvasztott lépcsők: 1–3 (audit, produkció, struktúra), 4 (Workflow Engine mag), 5 (Task Management), 6 (Production Dashboard), 7 (Search).
- A 8. lépcső (Asset) kapuja zárva: REV-05 A/V-szinkron és CFA4-MIN mérés, valamint FS-1 és MS-1 a `main`-ben.
- A CFA4-MIN végső mérés minden jegyzőkönyvnél nyitva; a mérések helyettesítő gépen készültek.

## 2. Mérési jegyzőkönyvek

Még a mappában (összevonandó): [`backlothub/CFA4-BACKLOTHUB-WF-6-MERES-2026-12-08.md`](backlothub/CFA4-BACKLOTHUB-WF-6-MERES-2026-12-08.md), [`TM-8`](backlothub/CFA4-BACKLOTHUB-TM-8-MERES-2026-12-11.md).

### 2.1 DB-4 (6. lépcső, Production Dashboard)

## Production Dashboard DB-4: PERF-05 mérés (2026-12-12), JÓVÁHAGYÁSRA

**Állapot:** jóváhagyásra vár; R1.14a szerint jóváhagyás után kerül a `docs/plans/backlothub/` mappába.
**Szkript:** `scripts/dev/dashboard-measure.py` (6. lépcső PR). **Gép:** felhős konténer, 4 vCPU, a CFA4-MIN **helyettesítője**; a végső mérés nyitva (K1). Eldobható PostgreSQL-klaszter, a valódi `backlot.dashboard.*` parancsokon át.

**Profil:** S: 500 snitt, L: 5 000 snitt (NYITOTT #9; egy produkció, 1 sorozat, 10 jelenet), snittenként 3 feladat (animáció, kompozit, hang), harmaduk kész, a határidők ±20 napon szórnak; mellette 51 kis produkció, így az áttekintés 52 aktív produkciót listáz. Feladatok: S 1500, L 15000. Minden mérés 5 ismétlés.

| Csempe (medián / max, ms) | S | L |
|---|---|---|
| Áttekintés (52 produkció) | 4.7 / 9.5 | 23.9 / 27.3 |
| Produkció státusza | 1.8 / 3.7 | 1.9 / 4.7 |
| Mérföldkövek | 1.3 / 1.6 | 1.8 / 2.1 |
| Mátrix (típus × állapot) | 4.5 / 5.0 | 29.1 / 33.2 |
| Lejárt feladatok | 3.4 / 3.8 | 23.6 / 25.4 |
| Hamarosan esedékes | 4.0 / 5.3 | 9.1 / 11.1 |
| Saját feladatok | 5.4 / 6.1 | 28.8 / 29.3 |
| Készültség | 5.1 / 5.8 | 20.8 / 23.6 |
| Legutóbbi változások | 4.2 / 4.7 | 3.7 / 5.9 |
| Mátrix sorozatonként | 5.9 / 6.1 | 40.0 / 42.6 |
| **Összes csempe egyben (`summary`)** | **30.5 / 33.1** | **114.6 / 131.7** |
| Változásjelzés (`changed`) | 0.6 / 0.7 | 0.7 / 1.3 |

**PERF-05 (frissítés ≤ 2 s):** teljesül mindkét profilon, nagy ráhagyással: az összes csempe együtt ~30 ms (S) és ~115 ms (L). Az L-ben a méretnövekedés (10×) ~4×-es időt hoz, nem lineárisat. A változásjelzés egy sor olvasása (< 1 ms), ezért az időzített frissítés változatlan adatnál nem számol újra. Összesítő tábla vagy materializált nézet **nem kell** (G2-06 6.), a terv szerint csak mért hiány esetén jönne.

**Mérésből tanult hiba, javítva.** Az első változatban a „lejárt feladatok” csempe a nézetet `task.id IN (SELECT id FROM task_overdue ...)` alakban használta, és ~700 ms-ig lassult már 1 500 feladatnál is (rossz terv). A javított változat a nézetből közvetlenül olvas (3–4 ms). A teszt a nézet és a feladatlista „lejárt” szűrőjének egyezését őrzi.

**Nem mért / korlátok:** (1) a teljes L-profil (≈ 630 500 elem, ≈ 1,9 millió feladat, 52 nagy produkció) nem készült el itt; ez a CFA4-MIN gépre marad, és a `tasks.matrix`, `entities.progress`, `production.overview` a legérzékenyebb rá; (2) hideg lemezgyorsítótár; (3) a Qt-felület rajzolási ideje; (4) párhuzamos felhasználók.

**Nyitott (István egyeztetett idejében, CFA4-MIN gépen):** a fenti (1)–(4) mérése `scripts/dev/run-minspec.sh` alatt.

### 2.2 SE-3 (7. lépcső, Search)

## BacklotHub 7. lépcső (Search) – SE-3 mérési jegyzőkönyv (jóváhagyásra)

Dátum: 2026-12-13 · Szkript: `scripts/dev/search-measure.py --profile S|L` · Cél: PERF-04 (keresés és összetett szűrés egy produkción belül ≤ 500 ms).

**Gép:** helyettesítő (felhős konténer, 4 CPU), NEM a CFA4-MIN; a CFA4-MIN végső mérés nyitva (ugyanúgy, mint a TM-8 és DB-4 jegyzőkönyvnél).
**Fixture:** egy produkció, 1 sorozat, 10 jelenet, S: 500 / L: 5 000 felvétel, felvételenként 3 feladat magyar címmel (S: 1 500, L: 15 000 feladat), minden tizedik feladathoz megjegyzés, 52 produkció összesen; `ANALYZE` a feltöltés után. Az L profil a G2-01 „L” méreténél kisebb (a 630 500 elemes teljes L-profil CFA4-MIN-re marad).

| Keresés | S közép (ms) | L közép (ms) | L max (ms) |
|---|---|---|---|
| szöveg, gyakori szó („vízesés”) | 31 | 136 | 182 |
| szöveg ékezet nélkül („vizesesnel”) | 38 | 95 | 118 |
| elütés („kompzit”) | 18 | 96 | 102 |
| kódelőtag („SH003_00”) | 16 | 111 | 119 |
| rövid szöveg („03_”) | 5 | 12 | 13 |
| minden típus + típusonkénti darabszám | 49 | 248 | 357 |
| csak szűrő (lejárt feladatok) | 5 | 12 | 13 |
| szűrő + szöveg + dátumköz | 13 | 103 | 109 |
| mély oldal (2 000. találattól) | 15 | 175 | 183 |
| mentett keresés futtatása | 21 | 71 | 75 |
| kapcsolódók (elem) | 8 | 6 | 11 |

**Eredmény:** minden keresés a PERF-04 határán belül van a helyettesítő gépen (legrosszabb: 357 ms L-profilon, minden típusra + darabszám). A CFA4-MIN-en (kevesebb mag) a „minden típus + darabszám” keresés a határhoz közelít; ott kell újramérni.

**Tanulság a mérésből:** a statisztika (`ANALYZE`) a feltöltés után kötelező; elavult statisztikával a tagság-féléilletés ismételt lapolvasásra váltott (450–1 000 ms). Éles használatban az autovacuum ezt végzi.

**Nyitott:** CFA4-MIN mérés; a teljes L (630 500 elem) méret.

## Mérési útmutató: REV-05 és CFA4-MIN (8. és 13. lépcső kapu), 2026-12-24

**Cél:** a 8. és 13. lépcső mérési kapujának (5–13. lépcső terv, K1/K2) lezárása. Ez az útmutató és a `v1-bench.sh` csak előkészítés; **semmi nem futott István gépén**. A szkript a felhős gépen szintaxis- és fixture-szinten volt kipróbálva; a motoros rész (`engine`) a CFA4-editor fordítását igényli, azt itt nem futtattam.

### Előfeltétel (egyszer)
- A CFA4-editor klón friss `main`-nel (alap helye: `~/CFA4-editor`, felülírható: `CFA4_EDITOR_DIR`), `cargo` és `ffmpeg`, `bc`, `taskset` telepítve. A Qt-felülethez a `.venv` a `docs/development/linux.md` szerint.
- A szkript: `/mnt/project-files/backlothub/v1-bench.sh` (másold ki, pl. `~/cfa4-bench/`; a szkriptet `bash v1-bench.sh …` formában indítsd).
- Kimenet: `~/cfa4-bench/` (`BENCH_DIR`); **nem kerül repóba**.

### 1. CFA4-MIN mérés (≈ 15–20 perc, gombnyomásra)
```
bash v1-bench.sh info        # gép- és magkiosztás-adatok
bash v1-bench.sh fixtures    # 1080p/720p proxyk, A/V-klipek (néhány perc)
bash v1-bench.sh decode      # ffmpeg dekódolás a CFA4-MIN magokon
bash v1-bench.sh engine      # CFA4-motor: h264-1080, seek-storm, stack3 (10 s-os)
bash v1-bench.sh engine-long # 10 perces h264-1080 (REV-01: 0 eldobott kocka), külön, ~12 perc
```
(`bash v1-bench.sh all` az első négyet + avsync-et futtatja.)

**Mit csinál a CFA4-MIN korlát:** az 0. NUMA-csomópont első 4 fizikai magja a HT-párjaikkal (4 mag / 8 szál, `taskset`), 16 GB memóriakorlát és swap nélkül (`systemd-run --user`), mindkét GPU elrejtve (`CUDA_VISIBLE_DEVICES`, szoftveres GL), a motor `--cpu` módban. István gépén (E5-2696 v4, magonként gyengébb egy mai klienscpunál) ez konzervatív: ha itt megfelel, a valódi minimumgépen is.
Ha a szkript a magokat nem tudja kijelölni, vagy a `systemd-run` nem érhető el, a kimenetben **FIGYELEM** sor jelzi; ezt a jegyzőkönyvben rögzíteni kell.

**Terhelés:** mérés közben ne fusson más nehéz folyamat (a 88 szálból a többi szabad marad, de a memória-sávszélesség osztott).

#### Elfogadási szempontok (a V1 jegyzőkönyv és az NFR alapján)
| Követelmény | Forgatókönyv | Elvárás |
|---|---|---|
| REV-01 | `h264-1080`, 10 perc | 0 eldobott kocka |
| REV-04 | `seek-storm` | ugrás ≤ 250 ms (p95) |
| REV-07 | 720p összehasonlító proxy (ffmpeg-tartalék a `decode` kimenetében; kétfolyamos motorforgatókönyv nincs, ezt nem mérjük külön) | tartalék 2 adatfolyamra |
| Referencia | `stack3` | tájékoztató (a felhőben nem tartotta); nem kapu |

### 2. REV-05: A/V-szinkron (±1 kocka)
A motorban nincs automatikus A/V-szinkronmérő (`bench_playback` képet mér, hangot nem). Ezért két rész van, és **a második emberi ítélet, nem műszeres mérés**:

1. **Statikus ellenőrzés** (`bash v1-bench.sh avsync`): a tesztklipekben (24 fps, másodpercenként villanás + 1 kHz csippantás; a hang −2, −1, 0, +1, +2 kockával eltolva; MKV + PCM, hogy az eltolás pontos legyen) a hang/kép kezdőidő-különbsége a fájlnevek szerinti legyen (±1 ms). Ez a fixture helyességét igazolja, nem a lejátszót.
2. **Kézi lejátszási próba:** nyisd meg a klipeket egyenként a CFA4 Qt-előnézetében (`.venv/bin/cfa4-qt`, lejátszás ≥ 20 s, a valós hangkimeneten), és a `30-avsync.txt` táblájába írd: *jó / rossz / nem tudom*. Értékelés:
   - `sync_0f`: **jó** kell legyen.
   - `sync_±2f` (±83 ms): **rossznak** kell hallatszania; ha ezt sem veszed észre, a próba nem elég érzékeny.
   - `sync_±1f` (±42 ms): a határ, tájékoztató. Ha `sync_0f` rossz, vagy a ±2 kocka nem észrevehető → REV-05 **nem lezárható** ezzel a módszerrel.
3. Ha a lejátszó a 0 kockás klipet is elcsúszottnak mutatja, jegyezd fel a becsült irányt (hang késik/siet) és a gép hangkimenetét (kijelző HDMI-hangja, USB, analóg: a kimenet késése is számít).

**Fontos:** a V1 jegyzőkönyv szerint (István, 2026-11-22) a REV-05 végleges lezárása a V2-ben, a Review G5 kapunál, valódi eszközön történik. Ez a próba a 8. lépcső kapujához **előzetes** szinkron-ellenőrzés; a G5 pontos (műszeres) mérését nem pótolja. Ha ez ütközik az 5–13. terv K1 pontjával (a kapu a 8. lépcső előtt), azt István dönti el.

### 3. Eredmény rögzítése
1. A `~/cfa4-bench/eredmeny-<időbélyeg>/` mappa tartalma (`00-info.md`, `10-decode.txt`, `20-engine.txt/json`, `21-engine-10perc.*`, `30-avsync.txt`) kerül a jegyzőkönyvbe **szűretlenül** (R6.3).
2. Jegyzőkönyv: új fejezet a BacklotHub tervfájlba (`docs/plans/backlothub.md`, R1.14b), előbb jóváhagyásra md fájlként, PR csak jóváhagyás után. Szerkezet: gép (00-info), módszer és eltérések (pl. nincs memóriakorlát), eredménytábla a fenti szempontokkal, REV-05 tábla, következtetés (kapu lezárva / nyitva).
3. Küldd el nekem az eredménymappát (vagy illeszd be a kimeneteket) — a jegyzőkönyv-fejezetet megírom jóváhagyásra.

### Ismert korlátok
- A motoros mérés a `bench_playback` saját H.264 fixture-ével fut (nem pontosan a javasolt proxyprofil); a `decode` az ffmpeg-fixture-ökkel az, ami a proxyprofilt méri.
- A 4K és GPU-s mérés nem része (CPU-only a cél).
- A kapu többi feltétele (FS-1, MS-1/MS-2, AL-1, EF-R1 a `main`-ben) a mérésektől független; a 2026-12-24-i állapot szerint ezek nincsenek meg, így a mérés lezárása önmagában nem indítja a 8. lépcsőt.

A `v1-bench.sh` mérőszkript a projekt fájlmappájában (`backlothub/v1-bench.sh`) van; repóba nem kerül (R6.4: mérési eszköz, nem termékkód).

## Változásnapló

| Dátum | Változás | Jóváhagyta |
|---|---|---|
| 2026-12-19 | A tervfájl létrehozva; a DB-4 és SE-3 mérési jegyzőkönyv fejezetként beemelve, változatlan tartalommal. | István |
| 2026-12-24 | Új fejezet: mérési útmutató a REV-05 és CFA4-MIN méréshez (8. és 13. lépcső kapu). | István |
