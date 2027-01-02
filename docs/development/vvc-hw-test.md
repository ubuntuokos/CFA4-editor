# Hardveres VVC-tesztcsomag (útmutató)

A csomag a CFA4-VVC-PLAN-001 VVC-05 munkacsomagjának hardveres tesztjeit (VVC-TEST-013 GPU-felismerés,
VVC-TEST-014 hardveres dekódolás, VVC-TEST-015 hardveres kódolás) futtatja. **Egyetlen szkript van, hardverfüggetlen**:
nem GPU-típus szerint ágazik, hanem megkérdezi a gépet, mit tud (driver, FFmpeg), és az eredményt rögzíti. A gyártó
csak azt dönti el, melyik FFmpeg hardveres utat próbálja.

## Futtatás (bármelyik gépen, ugyanígy)

```bash
bash scripts/dev/vvc-hw-test.sh                   # automatikus felismerés
bash scripts/dev/vvc-hw-test.sh --fixture x.266   # saját VVC-fájllal
```

Kell hozzá: `ffmpeg` (7.1 vagy újabb, `vvc` dekóderrel; ha van `libvvenc`, a tesztfájlt maga készíti, különben
`--fixture` kell), Intelen/AMD-n a `vainfo`, NVIDIA-n az `nvidia-smi`. Semmit nem telepít és nem tölt le.
Az eredmény: `target/audit/vvc-hw/<időbélyeg>/results.tsv`, a gép adataival (`metadata.txt`: `lscpu`, GPU, driver).

## Mi történik géptípusonként

| Gép | Út | Várt eredmény |
| --- | --- | --- |
| Intel Lunar Lake (Xe2-LPG) vagy Xe3 | VA-API, ha a driver listázza a `VAProfileVVCMain10`-et; QSV is | PASS, ha a hardveres kimenet bitazonos a CPU-dekódolással; hibás kimenet vagy elinduló, de elbukó dekódolás FAIL |
| Intel Arc Battlemage (B-sorozat) és más Intel/AMD, ahol a driver nem listázza | VA-API | NOT_SUPPORTED (nem hiba) |
| NVIDIA (RTX A-sorozat stb.) | CUDA/NVDEC | NOT_SUPPORTED; ha mégis működne, PASS (érdemes rögzíteni) |
| Nincs GPU / nincs `vainfo`, `nvidia-smi` | csak a CPU-dekódolás | a hardveres esetek SKIP, indoklással |

Hardveres kódolás (VVC-TEST-015): amíg az FFmpeg nem listáz hardveres VVC-kódolót, NOT_SUPPORTED.
A kimeneti állapotok: PASS, FAIL, NOT_SUPPORTED, SKIP. **Csak a FAIL ad nem nulla kilépési kódot.**

## Mit kell tenni az eredménnyel

A NOT_SUPPORTED és SKIP sorokat (és a gép adatait) a CFA4-VVC-PLAN-001 tervfájl végrehajtási állapotába kell
rögzíteni (R1.15); a G5 kapu „hardveres út PASS vagy indokolt NOT SUPPORTED” feltétele ezekből teljesül. A
hardveres út a routerben csak futásidejű PASS után kerülhet előre.

## A szkript önellenőrzése (GPU nélkül is fut)

```bash
bash scripts/dev/test-vvc-hw-test.sh
```

Hamis DRM-fával és csonk `ffmpeg`/`vainfo`/`nvidia-smi` programokkal igazolja a három géptípus és a „nincs GPU” eset
kiválasztását.
