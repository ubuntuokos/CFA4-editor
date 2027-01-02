# A tulajdonos referenciagépe

**Tulajdonos:** ubuntuokos · **Rögzítve:** 2026-11-02 (a tulajdonos adatai alapján) · **Frissítve:** 2026-12-05 (KDE Plasma 6.6.6 → 6.6.7, a tulajdonos közlése 2026-11-23; a gesztusterv 1.1 és az MG0 12.1/11. döntés szerint)

Ez a CFA4 fejlesztő- és referenciagépe. Minden ember és MI-munkamenet innen veszi a gép adatait,
ne kérdezze meg újra a tulajdonostól. Ha a gép változik, ezt a fájlt kell frissíteni.

| | |
|---|---|
| Gyártó, típus | Dell Inc. Precision Tower 7910 |
| Processzor | 2 × Intel Xeon E5-2696 v4 @ 2,20 GHz (2 × 22 mag, Hyper-Threadinggel 88 szál; Broadwell-EP, 2 NUMA-csomópont) |
| Memória | 512 GiB RAM (503,8 GiB használható) |
| GPU | NVIDIA RTX A1000 (csak monitorhoz) + NVIDIA RTX A4000 (csak számításra) |
| NVIDIA-meghajtó | 615.71.09, nyílt rendszermagmodul (`/proc/driver/nvidia/version`, 2026-11-28; [`nvdec-cuarray-measure-20261128T212118Z.md`](../audit/nvdec-cuarray-measure-20261128T212118Z.md)) |
| Hálózat | 2,5 GbE-s kártya, 10 GbE-s nincs (a tulajdonos közlése, 2026-11-11); a típus és a PTP-képesség (`ethtool -T`) a gépről olvasandó; ST 2110-mérésekhez számít |
| Operációs rendszer | Ubuntu Studio 26.04 (AMD64) |
| Asztali környezet | KDE Plasma 6.6.7, KDE Frameworks 6.24.0 |
| Grafikai platform | Wayland |
| Qt | 6.10.2 |
| Rendszermag | 7.0.0-43-generic (64 bit) |
| AI-modellek mappája (fejlesztés, teszt) | `/opt/AI-modells/CFA4`; modell máshova nem tölthető le (`AGENTS.md` R4.8; tulajdonosi döntés, 2027-01-02) |

## Tesztmodellek helye (tulajdonosi döntés, 2027-01-02)

A tulajdonos gépén a tesztekhez, mérésekhez és próbákhoz a fejlesztői szálak **minden MI-modellt** az
`/opt/AI-modells/CFA4/<modell-azonosító>/` mappába töltenek (az írásmód `AI-modells`).

- Máshova (home-mappa, `/tmp`, repó, `~/.cache`, Hugging Face- vagy Ollama-gyorsítótár) modell nem kerülhet.
  Az eszközök gyorsítótárát is ide kell állítani (pl. `HF_HOME=/opt/AI-modells/CFA4/.hf`, `TORCH_HOME=/opt/AI-modells/CFA4/.torch`).
- Letöltés előtt meg kell nézni, megvan-e már a modell az `/opt/AI-modells` alatt. A `CFA4` mappán kívüli
  tartalom a tulajdonosé: csak olvasható, nem mozgatható, nem törölhető.
- A modellt olvasó tesztek erre a mappára mutatnak (pl. `CFA4_YUNET_MODEL=/opt/AI-modells/CFA4/<modell-azonosító>/<fájl>`).
- A licencre és a letöltés jóváhagyására vonatkozó szabály (R4.7) változatlan. A GitHub runnerein futó CI-t ez nem érinti.

## Tesztmodellek helye (tulajdonosi döntés, István, 2027-01-02)

A tesztekhez és mérésekhez szükséges **minden AI-modellt** ezen a gépen kizárólag a
`/opt/AI-modells/CFA4` mappába szabad letölteni vagy átalakítani (az írásmód `AI-modells`, ne javítsd).
Máshova nem kerülhet modell: sem a `~/.cache`, sem a `~/.local/share`, sem a munkafa `target/models`
mappájába, sem a home-ban nyitott új mappába. Ez minden fejlesztői szálra vonatkozik, a segédletöltésekre
(Hugging Face, PyTorch) is.

A letöltés vagy a teszt futtatása **előtt**, ugyanabban a shellben:

```sh
export CFA4_MODELS_DIR=/opt/AI-modells/CFA4
export HF_HOME=/opt/AI-modells/CFA4/huggingface
export TORCH_HOME=/opt/AI-modells/CFA4/torch
```

- A `CFA4_MODELS_DIR` alatt modellenként egy almappa van (`<modell-azonosító>/`). A többi tesztváltozó
  (`CFA4_PIPER_MODELS_DIR`, `CFA4_PIPER_MODEL`, `CFA4_YUNET_MODEL`, `CFA4_KOKORO_DIR`,
  `CFA4_TEST_LLM_MODEL_DIR`) is ezen a mappán belülre mutat.
- A tesztalkalmazás modelltáraként (Beállítások) ugyanezt a mappát kell választani. A beépített beszéd-,
  hang- és arcmodellek letöltője ma még az adatkönyvtárba (`<adatkönyvtár>/models`) ír, ezért a
  tesztalkalmazásban ne indíts ilyen letöltést, amíg ez nincs átállítva.
- Ha a mappa nem írható vagy nincs elég hely, ne tölts máshova: jelezd a tulajdonosnak.
- A már máshol lévő, korábban letöltött modelleket a tulajdonos kérése nélkül nem töröljük és nem mozgatjuk.

## Mérési következmények

- **Minimumgép-mérés:** a gép sokszorosa a minimális kliensgépnek, ezért minimumra vonatkozó
  mérés csak korlátozott futtatással érvényes (cgroup-korlát RAM-ra swap nélkül, kiválasztott
  magok egy NUMA-csomóponton). A meglévő minta: `CFA4-AI_modules` `scripts/dev/run-minspec.sh`
  (ADR-0006: „a fejlesztőgép 512 GB-os RAM-ja elfedné a memórianyomásból eredő hibákat”).
- **Magonkénti teljesítmény:** a Broadwell-magok egyenként gyengébbek egy mai asztali vagy laptop
  CPU magjainál, így egy kevés magra korlátozott mérés a biztonságos (lassabb) irányba téved.
- **Hyper-Threading:** a 88 szálas gépen a `taskset -c 0-7` nyolc külön fizikai magot ad, nem
  4 magot / 8 szálat. A HT-párokat az `lscpu -e` mutatja.
- **CPU-only mérés:** mindkét NVIDIA kártyát el kell rejteni (és `--hw off`), különben a GPU-s út fut.
- **GPU-mérés:** a számítási kártya az RTX A4000; az RTX A1000 a kijelzőt hajtja. A korábbi
  RTX A1000-es auditok (R0, F7, F9) bizonyítékai érvényesek maradnak.
- Minden mérési jegyzőkönyv rögzítse az `lscpu` kimenetét, a rögzített magokat és a terhelést
  ([`VISION.md`](../../VISION.md) 2.5, [`docs/performance.md`](../performance.md)).
- A tulajdonos döntésével kihagyott fizikai teszteket a
  [`deferred-physical-tests.md`](deferred-physical-tests.md) lista tartja számon (2026-11-22).

## Teszt-AI-modellek helye (tulajdonosi döntés, 2027-01-02)

A fejlesztői és tesztelő munkamenetek a tesztek AI-modelljeit kizárólag a `/opt/AI-modells/CFA4` mappába töltik le (az `AI-modells` írásmód a tulajdonosé, nem javítandó). Más letöltési hely nincs. Részletek: [`docs/testing.md`](../testing.md) §6.
