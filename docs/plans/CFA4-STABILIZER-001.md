# CFA4-STABILIZER-001 — Warp Stabilizer: a kész rész és a hiányok

Állapot: **JÓVÁHAGYVA (István, 2026-12-07)**. A §6 nyitott kérdésekre a javasolt válaszok érvényesek: S7 (valódi 3-D) az S4–S6 után, mérésre dönt; S6 megelőzi az S8-at; a Morph Cut arckövetése külön tervbe kerül az AI-tárolóban.
Dátum: 2026-12-07 · Tulajdonos, jóváhagyó: ubuntuokos (István)
Helyettesíti a régi tárolóban elveszett stabilizátor-tervet (a régi #1406/#1414/#1415 PR-ok az editorban nem léteznek).
Alap: a `CFA4-editor` `main` (8aaf8bb8) kódja, `docs/gaps.md` G18, `docs/roadmap.md` M5, az `ELLENORZES-CFA4-EDITOR-2026-12-06.md`.
Kapcsolódó: [OBJECT-MASK-PLAN-001](OBJECT-MASK-PLAN-001-2026-11-03.md) (a stabilizálás külön tervnek van kijelölve), [CFA4-CLASSIC-TRACKERS-001](CFA4-CLASSIC-TRACKERS-001.md).

## 1. Összefoglaló

A Warp Stabilizer effekt (`warp_stabilizer`, `crates/render/src/vfx/`) négy módszerrel kész: Position, Position-Scale-Rotation, Perspective és Subspace Warp. Ez a terv rögzíti, mi van meg (S1–S3c), és a hiányokat sorba állítja (S4–S8). Új kutatás nincs benne: minden lépés nyilvános cikkre épül, kódátvétel nélkül (R3.2, R4.6).

## 2. Ami kész (a commitokból és a kódból; a tesztek zöldjét nem futtattam)

| Lépés | Tartalom | Bizonyíték |
|---|---|---|
| Alap | 2-D stabilizátor: Shi–Tomasi + piramisos Lucas–Kanade + RANSAC hasonlósági illesztés (`crates/render/src/track.rs`), Gauss-simítás (Smoothness), Smooth Motion / No Motion, négy keretezés (Stabilize Only, Crop, Crop + Auto-scale, Synthesize Edges) | `crates/render/src/vfx/temporal.rs` |
| S1 | Az elemzés a médiagyorsítótár `Analysis` mappájában, a média ujjlenyomatával, a használt forrástartománnyal és az elemzési beállításokkal kulcsolva; sérült vagy elavult fájlt figyelmen kívül hagy | `151dd16f` (2026-11-20) |
| S2 | Valódi Perspective: kockánként RANSAC homográfia, a négy sarokpálya simítása, projektív vetítés (`crates/render/src/homography.rs`, `vfx/perspective.rs`) | `98739111` (2026-11-20) |
| S3a | Hosszú jegypontpályák (`trajectories.rs`, 400 célpont, megszakítható) | `43cf97bb` (2026-11-21) |
| S3b | Altér-simítás (`subspace.rs`, Liu és társai, ACM TOG 2011, csúszóablakkal) | `07c17a2b` (2026-11-21) |
| S3c | Háló-vetítés és a Subspace Warp módszer (`vfx/subspace_warp.rs`) | `42bc9cf0` (2026-11-21) |

Effekt-paraméterek (`crates/project/src/effect/vfx.rs`): Result, Smoothness, Method, Preserve Scale, Framing, Maximum Scale, Action-Safe Margin, Additional Scale, Detailed Analysis, Crop Less <-> Smooth More.

## 3. Hiányok (gaps.md G18 és a kód alapján)

1. A Subspace Warp elemzése **csak memóriában él** (`subspace_warp.rs` fejléc: „kept in memory only for now”); a másik három módszeré lemezen is. Újraindítás után újraelemez.
2. **Nincs rolling-shutter modell** (gaps G18). A Perspective valódi homográfia, de a záridő-torzulást nem javítja.
3. **Valódi 3-D stabilizálás hiányzik** (roadmap M5: „exact Warp Stabilizer (3-D)”).
4. A Morph Cutnak **nincs arckövetése** (gaps G18); ez inkább az AI-réteg (ADR 0008) és a Morph Cut témája, itt csak jelezzük a határt.
5. Nem ellenőriztem: a `Detailed Analysis` és a `Crop Less <-> Smooth More` paraméter mind a négy módszerben hat-e; teljesítménymérés a referenciagépen (R0.4) nincs a tervben.

## 4. Lépések

| ID | Lépés | Átvételi feltétel |
|---|---|---|
| S4 | A Subspace Warp elemzésének lemezre mentése, ugyanazzal a kulcsolással és hibatűréssel, mint S1 (trajektóriák és simított pályák; verziószámozott, korlátos formátum) | Újraindítás után nincs újraelemzés; hamis, csonka, túlméretes fájlra tesztelt elutasítás (R2.4); regressziós teszt |
| S5 | Elemzés-ellenőrzés és mérés: a `Detailed Analysis` és a `Crop Less` hatása módszerenként; elemzési és renderidő a referenciagépen (`docs/development/reference-machine.md`), 1080p és 2K | Mérési jegyzőkönyv; a hiányzó paraméterhatás vagy javítva, vagy a kezelőfelületen letiltva és dokumentálva |
| S6 | Rolling-shutter korrekció: kockán belüli, sávonként változó mozgásmodell (a „calibration-free rolling shutter removal”, Grundmann és társai, ICCP 2012 típusú homográfia-keverék), a Perspective és a Subspace Warp mellett bekapcsolható | Szintetikus fixture (ismert záridő-torzítás) visszaállítása mért hibahatáron belül; kikapcsolva a kimenet bájtra azonos a mostanival |
| S7 | Valódi 3-D út: kamerapálya-becslés (lényegi mátrix vagy kalibrálatlan strukturális becslés a jegypontpályákból), a pálya simítása és újravetítés | **Tulajdonosi döntés kell (lásd §6)**: a Subspace Warp már „3-D-tudatos” közelítés; a valódi 3-D költsége és haszna mérés után dönthető el |
| S8 | Qt 6 felület: az elemzés előrehaladása és megszakítása az Effect Controlsban, módszerválasztó súgó, a lemezes gyorsítótár állapota | A funkció `python/cfa4_qt/`-ban él (R5.7); automation-azonosítók; képernyőkép `--smoke --screenshot`-tal |

A sorrend S4 → S5 → S6 → S8; az S7 a döntés után. Minden lépés külön PR (R1.6), az S6–S7 előtt teljesítménykapu (R5.5).

## 5. Szabályok és licenc

- Rust, `Result`-alapú hibakezelés, nincs `unwrap`/`panic` (R2.1–R2.2); a bemenetből jövő számok ellenségesek (R2.4); háttérmunka `catch_unwind` alatt (R2.5).
- Az idő `cfa4_time::Tick` (R5.10). Új Qt-szöveg az `i18n/<nyelv>.tsv`-be (R5.8); közös fájlokban csak a saját sorok (R1.10).
- Kódot nem veszünk át; a cikkek egyenleteiből újraimplementálunk. OpenCV vagy külső stabilizátor kódja nem kerül be; licencük ellenőrzése nélkül semmit nem veszünk át (R3.1–R3.2).
- GPU: ha lesz GPU-út, csak gyártósemlegesen (R5.3).

## 6. Nyitott kérdések (a tulajdonosé)

1. Kell-e a valódi 3-D stabilizálás (S7), vagy elég a Subspace Warp? Javaslat: S4–S6 után, mérésre döntsünk.
2. Az S6 (rolling shutter) előzze-e meg az S8 felületet? Javaslat: igen.
3. A Morph Cut arckövetése külön tervbe kerüljön-e az AI-tárolóban (ADR 0008 F0 kapu után)? Javaslat: igen, ez a terv nem érinti.

## 7. Változások

| Dátum | Változás |
|---|---|
| 2026-12-07 | Újraírva a régi tároló elvesztett tervéből |
| 2026-12-07 | Jóváhagyva (István); a nyitott kérdésekre a javaslatok érvényesek |
