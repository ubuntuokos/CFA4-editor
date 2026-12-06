> **FIGYELEM (2026-12-06): ez a felmérés részben ELAVULT.** István 2026-11-27-i döntései felülírják: az EC-jelölt MQ-3 FAIL, csak minta; a „donor-átvétel a VFX-5 szerint” (1. pont, 4./1.) **nem érvényes**, a Z2 kulcsolók saját kóddal készülnek, VFX-1 és VFX-5 után (lásd `VFX-1-BESOROLAS-VFX-5-SORREND-JAVASLAT-2026-11-27.md`). A Z2-0 mérés (3. pont) lefutott, referenciaként érvényes (`Z2-0-DONOR-KULCSOLO-MERES-2026-11-27.md`). A 2. pont blokkoló-táblázata (VFX-1, VFX-5, render F3/F4, Z3 előfeltételek) változatlanul érvényes. A régi „Z2-TERVSZOVEG-JAVITAS” elavult, nem hagyandó jóvá.

# Z2 és Z3 előfeltétel-felmérés – javaslat jóváhagyásra

**Dátum:** 2026-11-27 · **Állapot:** JAVASLAT (md, nem PR; kód csak jóváhagyás után) · **Alap:** zöldháttér/AI-mattolás terv (Z0–Z3, S4 szabály), VFX-001 (VFX-1 előzetes leltár a main-en), a donor tárolójának olvasása (olvasásra, a CFA4 tárolóba semmi nem kerül).

## 1. A fő megállapítás: a Z2 kulcsolói igényeit a donor már lefedi
A terv S4 szabálya szerint új kulcsolót nem építünk a VFX-katalógus és a VFX-5 nélkül, „lehet, hogy a despill vagy a clean-plate kulcsoló ott már szerepel”. A donor effekt-regiszterének olvasása (`crates/effects`, MIT OR Apache-2.0, a forrás szerint nyilvános viselkedésleírásokból írva) ezt **megerősíti**:

| Z2 igény | A donorban már van (effekt-azonosító) | A CFA4-ben ma |
|---|---|---|
| Teljes képernyőszín-kulcsoló, despill, vágás-visszagörgetés, külső/belső maszk, cseremód, él-színkorrekció | `ec.keying.keylight` („Screen Color Key”, nézetek: forrás, matte, állapot, végeredmény) | Ultra Key (colour-difference), Color Key |
| Despill / spill-elnyomás | `ec.key.spill` (Spill Suppressor), `ec.key.advancedspill`, a Screen Color Key saját despillje | az Ultra Key spill-elnyomása, külön effekt nincs |
| Clean plate (referencia-háttér különbség) | `ec.key.differencematte` (Difference Matte egy másik réteg ellen) | nincs |
| Garbage matte (maszkból matte, élbecsléssel és szennyezés-mentesítéssel) | `ec.key.innerouter` (Inner/Outer Key), a Screen Color Key belső/külső maszkja | Track Matte Key, maszkok |
| Matte-tisztítás, élfinomítás | `ec.key.keycleaner`, `ec.matte.simplechoker`, `ec.matte.mattechoker`, `ec.matte.refinesoft`, `ec.matte.refinehard` (vezetett szűrő) | Edge Thin (Z1a) |
| Egyéb kulcsolók | `ec.key.linearcolor`, `colorkey`, `luma`, `colordifference`, `colorrange`, `extract`, `screen`, `unmult` | Luma/Color-alapú effektek részben |

Minden donor-kulcsoló lebegőpontos (`float: true`) és CPU-n fut (`gpu: false`), ami összefér a CPU-referencia és az MQ-1 szabályával (az F2-ben mért 32 bpc-s viselkedés).

**Következmény a Z2-re:** a Z2 megvalósítása nem új kulcsoló írása, hanem a meglévő donor-effektek átvétele a VFX-5 sorrendje szerint (P0 → P1 → P2), `ec.*`-aliassal és a CFA4-azonosító felülírása nélkül, golden-nel az F0V-harnessen. A despill/clean-plate/garbage-matte „hiánylista-sorok” a VFX-katalógusban ezért „donor-átvétel” sorok, nem fejlesztési sorok.

## 2. Mi blokkolja még a Z2 és a Z3 indulását

| Fázis | Blokkoló | Állás |
|---|---|---|
| Z2 (átvétel) | VFX-1 effekt-szintű besorolás (PASS / BLOCKED / REFERENCE_ONLY): a main-en lévő leltár `PRELIMINARY`, az effekt-szintű besorolás nincs kész | nyitott; az `F0-capability-gap-matrix.csv` sorain, a render-terv F1/F2 keretében |
| Z2 (átvétel) | VFX-5 sorrend (VFX-1 és render F3/F4 után) | nyitott |
| Z2 (átvétel) | render F3 (render-gráf) és F4 (GPU/CPU referencia) | nyitott |
| Z3 (egységes munkafolyamat, felhasználói választás) | Z2, az AI-réteg kapui (Model Manager, ADR 0008), az AI-matte backendek (BMV2, RVM) licenc-kapui | nyitott; a repóban nincs `models/` |

A render-terv F3/F4 fázisa D1 (döntési jegyzőkönyv) után indulhat; a D1 a jelöltenkénti egyetlen döntés, amelyhez az F2 eredményei kellenek (az EC-jelölt MQ-döntése még a tiéd).

## 3. Mi indulhat blokkolás nélkül (javaslat, jóváhagyásra)
**Z2-0: a donor kulcsolóinak mérése a Z0 szintetikus anyagán.** A Z0 mérés a CFA4 kulcsolóit (Ultra, Color) mérte a procedurális `key_synth` anyagon, ismert igazságú mattával. Ugyanezt a mérőt és anyagot lehet a donor kulcsolóira (Screen Color Key, Color Difference Key, Difference Matte, Spill Suppressor, Refine Soft Matte) futtatni, izolált harnessel a CFA4 tárolón kívül, ahogyan az MQ-1 mérés ment. Kimenet: összehasonlító táblázat (szintetikus számok) arról, mit ad a donor a CFA4-hez képest a matte-hibán, a kiömlés-maradékon és az élminőségen. Ez adja a VFX-5 sorrendjének tényalapját („mit érdemes először átvenni”), nem döntés és nem átvétel; a CFA4 tárolóba semmi nem kerül.

## 4. Döntés kell tőled
1. **A Z2 átfogalmazása** a 1. pont szerint: „donor-átvétel a VFX-5 szerint”, nem új kulcsolók fejlesztése (javaslatom: igen; ezzel a tervszöveg Z2 sora módosul, ezért a megfelelő jóváhagyás után külön md-ben hozom a szövegjavítást).
2. **A Z2-0 elindítása** a 3. pont szerint (javaslatom: igen, külső kód a repóba nem kerül).
3. **Az EC-jelölt MQ-3 olvasata** (szigorú vagy hatókörre szűkített, lásd az MQ-eredmény dokumentumot): ez befolyásolja, hogy a donor-átvétel egyáltalán folytatódik-e.

## 5. Mit nem ellenőriztem
Nem futtattam a donor kulcsolóit, a besorolás a regiszter és a forráskommentek olvasásán alapul; a donor effektjeinek tényleges minősége mérés nélkül nem állítható. Azt sem néztem meg, hogy a donor effektjei a CFA4 `Buf`/`Image` típusaira hogyan képezhetők (a VFX-001 T2 „kép és matte” család és a Frame ABI viszonya).
