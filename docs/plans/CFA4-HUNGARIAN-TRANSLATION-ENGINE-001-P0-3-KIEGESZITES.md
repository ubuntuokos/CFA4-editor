# CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 – P0 jelentés, 3. rész (Marian-lelet, nyelvfelismerés), 1.0

> **Állapot:** JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-12). R1.14a szerint a jóváhagyás után került változatlan tartalommal a `docs/plans/` mappába. Kiegészíti a P0 2. részt ([`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-2-JELENTES.md)).

## 1. NYTK Marian EN→HU: a hiba forrása nem az én konverzióm
Három ellenpróba, mind értelmetlen, ismétlődő kimenetet adott ugyanarra a mondatra:
1. transformers 5.27.1, safetensors-ra konvertált súly, fp16 és fp32;
2. transformers 4.46.3 (a modell 4.15-tel készült; közelebbi verzió), safetensors súly, fp32;
3. transformers 4.46.3, **az eredeti, át nem konvertált `pytorch_model.bin`**, fp32.
Kizárt okok: a súlybetöltés (nincs hiányzó vagy felesleges kulcs), a konverzió, a pontosság, a tokenizálás (a spm-darabok és a `vocab.json` azonosítói egyeznek), a CTranslate2 int8 kvantálás, a transformers 5.x. Marad: a HF-ben közzétett NYTK Marian-súly és a HF Marian-implementáció nem illeszkedik (a modellkártya szerint a modell MarianNMT 1.10.23-mal, „transformer-big typed” környezetben készült).
**Javaslat:** a Marian EN→HU a HTE 1.1 első kapujából kikerül, amíg nincs bizonyítottan működő futtatási út; az AC-04 az M2M100 multi12 en→hu irányával teljesítendő. A kivizsgálás (a modell GitHub-repója, `nytud/machine-translation` futtatási leírása; natív Marian külön folyamatban) a P2-be kerül; a natív Marian nem-Rust komponens volna, ezért port-vs-keep indoklás és a referenciagépes lassulásmérés kellene hozzá (AGENTS R5.4).

## 2. Nyelvfelismerés: a fastText-jelölt nem használható alapértelmezettnek
A `facebook/fasttext-language-identification` licence **CC-BY-NC-4.0** (nem kereskedelmi), ezért alapértelmezett modellnek nem felel meg. Alternatívák, **még nem ellenőrizettek**: Lingua-rs (Rust, Apache-2.0 jelölt; magyar támogatás és `cargo deny`-megfelelés ellenőrzendő), vagy az M2M100-ból származtatott nyelvazonosítás. A döntés a P0 záró jelentésben.

## 3. Döntések (jóváhagyva)
1. A Marian EN→HU kikerül az első kapuból (AC-04 az M2M100-zal), a kivizsgálás P2-be kerül.
2. A nyelvfelismerésnél a fastText NC-jelölt elvetve; a Lingua-rs licencvizsgálata a következő P0-lépés.
