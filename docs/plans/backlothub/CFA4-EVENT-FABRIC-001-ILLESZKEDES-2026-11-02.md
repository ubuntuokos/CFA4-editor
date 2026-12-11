# CFA4-EVENT-FABRIC-001 1.0 – illeszkedésvizsgálat a CFA4-hez és a BacklotHubhoz

**Dátum:** 2026-11-02 · **Kérte:** István · **Állapot:** elemzés; implementáció nincs

A vizsgált dokumentum: a ChatGPT-ben készült és István által **jóváhagyott** CFA4-EVENT-FABRIC-001 1.0
(NATS Core + JetStream, Valkey, Rust Core, négy SDK, F1–F8 fázis, EF-001–EF-025). A tervet nem írom
újra; azt nézem meg, hol ütközik a CFA4 `main`-ben rögzített szabályokkal és meglévő terveivel, és
mit jelent a BacklotHub lépcsősorára.

Források: `cinemafundarchitecture4` (`VISION.md`, `AGENTS.md`, `docs/coordination.md`,
`docs/adr/ADR-0004-compute-routing.md`, `docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md`),
`CFA4-AI_modules` (`docs/adr/ADR-0006-ai-processing-layer.md`), CFA3 és FA3 repók (keresés).

---

## 1. Összefoglaló

1. **A terv nincs a `main`-ben.** A `VISION.md` 2.6 szerint minden jóváhagyott terv a `main`-en él.
   Ma csak a ChatGPT-beszélgetésben és ebben a projektben van meg. Ezt egy PR-ral `docs/plans/` alá kell tenni.
2. **Hat integrációs partnere közül ötnek a CFA4-ben nincs megfelelője** (HRB, Execution Fabric,
   Agent Coordination, Security Governance, Evidence Registry). Ezek a CFA3/FA3 fogalmai. A
   `SUBTITLE-STUDIO-PLAN-001-FINAL-1.2` 199. sora kifejezetten tiltja, hogy a CFA4 a CFA3 HRB-jétől
   vagy más platformelemétől függjön, a CFA4-AI_modules ADR-0006 pedig már CFA4-megfelelőkre
   fordította le ezeket. Az F7 fázis és az EF-024 így ma **nem teljesíthető**, és az Event Fabric nem
   épülhet nem létező szolgáltatásokra (István szabálya).
3. **A kiadási kapu (25. pont) minden F1–F8 fázist és mind a négy SDK-t megköveteli**, és részleges
   megfelelést nem fogad el. Ha a BacklotHub csak a teljes kiadásra építhet, akkor a 12. lépcső
   (Notification Center) és a Workflow Engine eseményvezérelt része a C++ és TypeScript SDK-ra, valamint
   a 2. pontbeli, nem létező szolgáltatásokra is várna. Kell egy **részkiadási szabály**.
4. **Az egygépes induláshoz (M1)** az Event Fabric három külön szerverfolyamatot hoz a gépre
   (nats-server, valkey-server, Rust Core + Schema Registry). Ez működhet, de a csomagolás (Flatpak,
   AppImage) és a 16 GB-os minimális kliensgép erőforráskerete külön ellenőrzést kíván.
5. A licencek rendben vannak (NATS: Apache-2.0, Valkey: BSD-3-Clause, mindkettő GPL-3.0-kompatibilis).

---

## 2. Ütközések és hiányok

| # | Téma | A terv | A CFA4 mai állapota | Javaslat |
|---|---|---|---|---|
| E1 | Hol él a terv | ChatGPT-beszélgetés | `VISION.md` 2.6: minden terv a `main`-en | PR: `docs/plans/CFA4-EVENT-FABRIC-001-1.0.md`, változatlan szöveggel + egy „CFA4-illesztési megjegyzések” melléklettel |
| E2 | HRB (13.1) | erőforrás-hatóság | **CFA3-elem**, a CFA4 nem függhet tőle (Subtitle 1.2, 199. sor). Általános erőforrás-hatóság a CFA4-ben nincs: a `cfa4-route` (ADR-0004) csak választ, nem foglal; a `cfa4-ai-jobs` (ADR-0006) csak AI-feladatokra foglal | Nyitott előfeltétel: ki a CFA4 erőforrás-hatósága (a `cfa4-ai-jobs` általánosítása vagy új terv) |
| E3 | Model Router (13.2) | AI-útválasztás | Megvan **tervként**: ADR-0006 `cfa4-ai-registry` (megjelölve: „Előd: Model Router”) | A 13.2 a `cfa4-ai-registry`-re hivatkozzon |
| E4 | Execution Fabric (13.4) | feladatvégrehajtás | Nincs CFA4-ben. Részben: ADR-0006 `cfa4-ai-jobs` (jobállapotok, redb-jobtár), a motor jobsora | Pontosítani, mi a CFA4-megfelelő; ha nincs, előbb terv kell |
| E5 | Agent Coordination (13.3) | agentkoordináció | Nincs külön. CFA4-ben: MCP/vezérlőcsatorna, E1/E2 ügynöki terv (`docs/open-editors-parity.md`) | Pontosítani |
| E6 | Security Governance (13.5, 12.4) | biztonsági szabályhatóság | **Nincs** a CFA4-ben | Terv kell, vagy a 12. pont maga legyen a szabályforrás |
| E7 | Evidence Registry (13.6, 12.4) | bizonyítékok | **Nincs**; ADR-0006: „Evidence (egyszerűsítve)” = a CFA4 meglévő naplója | A CFA4 naplóra és az auditra kötni |
| E8 | Kiadási kapu (25.) | F1–F8 és 4 SDK együtt, részleges PASS nincs | – | Részkiadás: pl. „EF-R1 = F1–F5 + Rust és Python SDK”, amelyre fogyasztó építhet (döntés, K-25) |
| E9 | C++ és TypeScript SDK (3.5, 19.) | kötelező | A CFA4 Rust + Python + Qt6, Linux-asztali; webes felület nem cél, C++-komponense ma nincs | Igény szerinti SDK; a kiadási kapuból kikerül, amíg nincs fogyasztója (döntés, K-26) |
| E10 | Egygépes mód | 3 külön helyi szolgáltatás | M1-indulás; csomagok: `.deb`, AppImage, Flatpak, `tar.gz` | Ellenőrizni: Ubuntu 26.04-csomagok (nats-server, valkey), Flatpak/AppImage-ba ágyazás, indítás felhasználói systemd-szolgáltatásként; erőforrás a 16 GB-os minimumon (K-27) |
| E11 | Folyamaton belüli események | – | A Rust-motorban már vannak folyamaton belüli események (`ProjectChanged`, `Toast`…, `docs/architecture.md` 4.) | Az Event Fabric az **alkalmazások közötti** kommunikációra; a motor belső eseményei maradnak (1.1 határának pontosítása) |
| E12 | Never crash (`AGENTS.md` §0) | fail-closed | A CFA4 szabálya: hiba = kezelhető hibaüzenet, nincs összeomlás, nincs adatvesztés | Összhangban; az F-tesztekbe a mutációs fuzz (boríték, séma) is kerüljön be |
| E13 | Hibakódok nyelve | EF-1001… kódok | Döntés (#16): angol kód és szöveg, a felület fordít | Összhangban |

---

## 3. Mit jelent a BacklotHubnak

- Az Event Fabricnak **most már van jóváhagyott terve**, tehát a szabály szerint **előbb meg kell
  valósítani**, mielőtt a BacklotHub eseményvezérelt része ráépül. Stub nem lehet.
- Érintett BacklotHub-lépcsők: **12. Notification Center** és a **4. Workflow Engine eseményvezérelt
  része** (automatikus kiosztás, értesítések). A Workflow Engine magja (állapotgép) továbbra sem függ tőle.
- A BacklotHub-nak a teljes Event Fabricból ennyi kell: F1–F5 (infrastruktúra, Core, séma és policy,
  kézbesítés, replay) és **egy** SDK (a #21 döntés szerint komponensenként Rust vagy Python). Ezért
  fontos az E8 részkiadási szabály.
- A BacklotHub M1-ben egygépes. Kérdés, hogy a 2–11. lépcsőkhöz kell-e már Event Fabric. **Nem kell**:
  ezek a műveletnaplóra és a parancsokra épülnek (5.2), így az Event Fabric a 12. lépcsőig párhuzamosan készülhet.

Frissített előfeltétel a lépcsősorban (NFR-javaslat 5.3): **12. Notification Center ← Event Fabric
EF-R1 részkiadás (F1–F5 + a szükséges SDK)**.

---

## 4. Új nyitott kérdések (a közös listába felvéve)

| # | Kérdés | Javaslat |
|---|---|---|
| K-24 | Felkerüljön-e a CFA4-EVENT-FABRIC-001 1.0 a `main`-re (`docs/plans/`) PR-ral, a CFA4-illesztési megjegyzésekkel együtt? | Igen; a `VISION.md` 2.6 ezt előírja |
| K-25 | Lehet-e részkiadás (pl. EF-R1 = F1–F5 + Rust és Python SDK), amelyre fogyasztó építhet? | Igen; a teljes kiadási kapu (25.) változatlanul a végső PASS feltétele marad |
| K-26 | Kell-e most a C++ és a TypeScript SDK? | Csak akkor, ha lesz fogyasztója; addig ne legyen kiadási feltétel |
| K-27 | Egygépes módban (M1) is a teljes NATS + JetStream + Valkey fusson-e, és hogyan települjön (felhasználói systemd-szolgáltatás, Flatpak/AppImage)? | Igen, felhasználói szolgáltatásként; előbb mérés a 16 GB-os CFA4-MIN gépen |
| K-28 | A terv CFA3-integrációs partnerei (HRB, Execution Fabric, Agent Coordination, Security Governance, Evidence Registry) helyett mely CFA4-elemek legyenek? | E2–E7 szerinti megfeleltetés; amihez nincs CFA4-elem, ahhoz előbb terv kell |
