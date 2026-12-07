# CFA4-VVC-02 – JVET konformancia jelentés

**Állapot:** a tulajdonos jóváhagyta, 2026-12-07.
**Eredeti:** a megszűnt tárolóban (PR #1652, gazda-issue #1653); a szöveg ott elveszett, ez a projekt-memória és a megőrzött nyers adatok (`/mnt/project-files/vvc-conformance/`) alapján készült.
**Kapcsolódik:** CFA4-VVC-PLAN-001 v1.2 (6. fejezet, G2), ADR 0013, CFA4-VVC-00-REPORT-2026-11-14.

## 1. Összefoglaló
A JVET FDIS_r1 készlet 283 bitfolyamán a CFA4 VVC-dekódolási útja (`cfa4_vvc::annexb_access_units` → `ExternalVvcDecoder` → `cfa4-vvc-decode`, VVdeC v3.2.1) a VTM-mel készült referencia-MD5-tel összevetve:

| Eredmény | Db | Megjegyzés |
|---|---|---|
| PASS (teljes kimenet bitpontos) | 245 | Main 10 és Main 10 Still Picture: 100% |
| PASS, csak luma (4:0:0) | 5 | A segéd 4:0:0-nál csak lumát ír; a luma MD5 egyezik |
| PASS, STILL_B elsőképes referencia | 2 | |
| Nem támogatott | 31 | 10 többrétegű, 21 4:2:2/4:4:4 SCC-eszközös (palette/ACT/IBC) |
| Hibás kép / összeomlás / időtúllépés | 0 | |

(Nyers CSV-k: `results-FDIS_r1-vvdec-3.2.1.csv`, `results-raw-rerun-2026-11-21.csv`; a CSV `md5_status` oszlopában 243 PASS + 5 PASS(luma) + 35 FAIL szerepel – a 35 a nyers összevetés, amelyből 4 a 2026-11-22-i mezős újrafuttatás és a STILL_B-kezelés után lett PASS; ezt a számolást a gazdának újra ellenőriznie kell, lásd 4.)

## 2. Módszer
- Korpusz: `www.itu.int/wftp3/av-arch/jvet-site/bitstream_exchange/VVC/FDIS_r1.zip`.
- Összevetés: a teljes kimeneti YUV MD5-je a bitfolyamhoz mellékelt `.yuv.md5`-tel (tartalom és kimeneti sorrend együtt).
- Mérőprogram és futtató: `vvc-conformance/harness/` (repón kívüli scratch crate, `run.py`).
- Gép: felhős konténer, 4 mag; nem a referenciagép.

## 3. Nyitott kérdés (field_seq_flag)
`field_seq_flag` esetén a mezők külön 720x240 képként érkeznek (a VTM összefésüli). Mérés: `results-fields-2026-11-22.csv`. Döntés kell: a CFA4 összefésüli-e a mezőket a dekódolás után, vagy a mezős tartalom kezelése a VVC-04 (szerkesztői integráció) része.

## 4. Amit az újraíráskor nem tudtam ellenőrizni
A fenti darabszámok a memóriajegyzetből származnak; a CSV-összesítés eltérő bontást ad (lásd 1.). A kód (`crates/vvc`, segéd, tesztek) nincs az új tárolóban, ezért a jelentést a kód visszaállítása után kell újrafuttatással igazolni.
