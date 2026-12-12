# CFA4-HUNGARIAN-TRANSLATION-ENGINE-001 – P0 jelentés, 2. rész (runtime-mérés, konverzió), 1.0

> **Állapot:** JÓVÁHAGYVA, VÉGLEGES (István, 2026-12-11), a 7. pont öt következő lépésével együtt. R1.14a szerint a jóváhagyás után került változatlan tartalommal a `docs/plans/` mappába; a 6. pont sora ugyanebben a PR-ban bekerült a `docs/development/deferred-physical-tests.md`-be.
> **Alap:** HTE 1.1 terv, P0 1. rész ([`CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-1-JELENTES.md`](CFA4-HUNGARIAN-TRANSLATION-ENGINE-001-P0-1-JELENTES.md)); István jóváhagyta a letöltést és a mérési környezetet (2026-12-11).
> **Fontos korlát:** a mérés **nem a referenciagépen** futott, hanem egy felhős konténerben (4 vCPU, Intel Xeon 2,1 GHz, 15 GiB RAM, GPU nélkül). Ez előzetes (tájékoztató) mérés; a referenciagépes mérés (`docs/development/reference-machine.md`) külön, kihagyott fizikai tesztként jegyzendő (lásd 6. pont).

## 1. Mit csináltam
Három P1 modell közvetlenül a Hugging Face-ről, a rögzített revíziókkal; a repón kívüli, elszigetelt Python-környezetben (nem a CFA4 `.venv`-je, nem része a repónak, nem CFA4-függőség). Pickle súly betöltése csak `torch.load(weights_only=True)`-val; konverzió safetensorsre; majd CTranslate2 int8 modell; CPU-s próbafordítás 4 szállal. Környezet: torch 2.15.0+cpu, transformers 5.27.1, ctranslate2 4.9.2, sentencepiece 0.2.3, safetensors 0.8.0.

## 2. Rögzített források (a nyilvántartás `weights` mezőihez)

| Modell | Revízió | Eredeti `pytorch_model.bin` | sha256 | Licenc (modellkártya) |
|---|---|---|---|---|
| NYTK/translation-marianmt-en-hu | 6499e728… | 483 945 859 B | 571ff381258b7a404e88b94ca8ac121f7056b42e49fcbd5c7aca7176a30d79f8 | GPL-3.0 |
| Helsinki-NLP/opus-mt-hu-en | cdf0ec88… | 307 000 101 B | 4bab7fefab6114362456b0e217131b9de7f463173ea4564b71626ae0f30d7d46 | Apache-2.0 |
| NYTK/translation-m2m100-1.2B-multi12-hungarian | e611597e… | 4 958 260 352 B | 4061ae72094d7e6107777d1f77302f3b9ecb03108607420e86ba79437c7b64b3 | MIT |

A konvertált `model.safetensors` sha256: Marian 8741bad23baa67e73056a46b60d8071858fdd26140841cb7cb80d2662bf3633e, OPUS hu→en fc2cde44b6930505d97640309beed50478ad2680ce516bc867a23ced1e793353, M2M100 ad4bea24a4b8158c354ea849c8eb44244309b75ec4192142b9d55778fc02fca0. A CT2 int8 méret: Marian 235 MiB, OPUS 76 MiB, M2M100 1,2 GiB. A tanítóadat-licenc (négy licencmező közül a `dataset`) a modellkártyákból nem derül ki egyértelműen (a Marian-kártya OPUS-alkorpuszokat említ): a nyilvántartásba rögzítés előtt tételesen vizsgálandó.

## 3. Mérés (CPU, 4 szál, CTranslate2 int8, beam 4)

| Modell | Betöltés | Mondat/mp-késés | RSS betöltés után | RSS csúcs | Minőség (kézi pillantás) |
|---|---|---|---|---|---|
| OPUS hu→en | 0,15 s | 0,12 s/mondat (4 mondat) | 118 MiB | 150 MiB | Érthető, rövid mondatoknál jó; az „éjszaka renderelj” tagmondatot elhagyta |
| M2M100 multi12 en→hu | 1,6 s | 0,55 s/mondat (8 mondat, batch) | 1255 MiB | 2289 MiB | Többnyire jó magyar; hibák: „keyframe” → „billentyűzet”, „color grading” → „színbesorolás”, „viewer” → „néző”, ragozás/udvariassági forma ingadozik |
| NYTK Marian en→hu | 0,34 s | (értelmetlen, 4,5 s/mondat a végtelen ismétlés miatt) | 275 MiB | 861 MiB | **Használhatatlan kimenet** (lásd 4. pont) |

A számok egy 4–8 mondatos mintán alapulnak: nagyságrendi tájékoztatók, nem benchmarkok (a T2 korpusz külön feladat). A mérés alatt nem futott CFA4 lejátszás/render, ezért AC-26 (képkocka-idő) ebből nem igazolható.

## 4. Lelet: a NYTK Marian EN→HU nem ad érvényes kimenetet
A kimenet ismétlődő, jelentés nélküli szavak sorozata, mind a CTranslate2 int8 úton, mind a sima transformers fp32 úton (transformers 5.27.1). Kizárt okok: a súlybetöltés (nincs hiányzó vagy felesleges kulcs; a beágyazás tenzor azonos az eredetivel), a pontosság (fp16 és fp32 egyaránt hibás), a tokenizálás (a spm-darabok és a `vocab.json` azonosítói megegyeznek), az int8 kvantálás. Nyitott hipotézisek: (a) a transformers 5.x Marian-megvalósítása eltér a modell tanítási környezetétől (a modell transformers 4.15-tel készült; pozíció- vagy beágyazás-skálázás), (b) a modellhez a natív MarianNMT (Marian-dev) futtató vagy más generálási beállítás kell. Egy ellenpróba a transformers 4.46 alatt a függőségek hiánya miatt nem futott le. **Következmény:** a HTE 1.1 P2-első kapuban az EN→HU modell AC-04-hez egyelőre az M2M100 multi12 (en→hu) a működő jelölt, a Marian addig nem tekinthető validáltnak. A kivizsgálás a P0 következő lépése.

## 5. Megállapítások a tervhez (nem tervmódosítás, jóváhagyást kér)
1. **Konverziós lépés kötelező:** mindhárom modell pickle; a `weights_only` + safetensors/CT2 konverzió működik (az M2M100 5 GB-os betöltéséhez `mmap=True` kellett, különben a 15 GiB-os gép memóriája kifogyott). A konvertálás elszigetelt workerben fusson, felhasználói jóváhagyással, és a konvertált fájl saját sha256-ot kap az eredetire hivatkozással.
2. **Runtime-jelölt:** a CTranslate2 (int8, CPU) a három közül kettőnél gyors és kis memóriájú, ezért a D5 szerinti felügyelt worker első jelöltje. A CTranslate2 licence (MIT) és a Python-függőségei a GPL-3 kompatibilitási vizsgálatra várnak; Rust-oldali (candle/ONNX) összevetés nem készült.
3. **Minőség:** az M2M100 multi12 szakkifejezéseket tévesztett (keyframe, color grading, viewer). Ez megerősíti a HTE glossary-/TM-réteg szükségességét, és azt, hogy a magyar minőségértékelést emberi felelősnek kell végeznie (N5).

## 6. Kihagyott fizikai teszt (R1.15) – javasolt sor a `docs/development/deferred-physical-tests.md`-be
Mit kell mérni: a három modell CPU-only és RAM-korlátozott futása a referenciagépen, közben a CFA4 lejátszás- és render-képkocka-idő változatlanságának ellenőrzése. Parancs: a `bench.py`-hoz hasonló mérőszkript a `docs/development/reference-machine.md` korlátozási szabályai szerint (cgroup, rögzített magok, a két NVIDIA kártya elrejtve). Helyettesítő eredmény: ez a jelentés (felhős konténer, 4 vCPU, 15 GiB). Ok: a referenciagép ebből a környezetből nem érhető el. A sor a jóváhagyás után bekerült a listába (ez a PR).

## 7. Következő lépések (jóváhagyva)
1. A Marian-hiba kivizsgálása (transformers 4.x ellenpróba; a modell GitHub-repójának, `nytud/machine-translation`, futtatási leírása; szükség esetén a Marian natív futtatója külön folyamatban).
2. Nyelvfelismerő modell licenc- és mérési vizsgálata (jelölt: fastText `lid`).
3. Nyílt licencű benchmark-korpusz kiválasztása (rögzített commit + sha256).
4. A CTranslate2 és függőségeinek licencvizsgálata (`cargo deny`-szabályok és `docs/licensing.md` szerint) a worker-döntés előtt.
5. A P0 záró jelentés és a P1 kapu: a runtime-döntés (D5 keretén belül) jóváhagyása.
