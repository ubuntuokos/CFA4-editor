# ADR 0019 – DeckLink I/O (külön folyamat, C++-réteg, licenckivétel)

**Dátum:** 2026-12-07 · **Állapot:** elfogadva (a tulajdonos, `ubuntuokos`, 2026-12-07; a döntések D1–D13 jóváhagyottak 2026-11-14-től, ez az ADR csak írásba foglalja őket) ·
**Terv:** [CFA4-DECKLINK-001 FINAL 1.0](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-DECKLINK-001-FINAL-1.0.md) F0.4 ·
**Érintett rész:** új `crates/capture`, `crates/anc`, `crates/ingest`, `crates/io`, `crates/decklink`, `apps/cfa4-io-host`, `apps/cfa4-cli` (serve `io.*`), `docs/licensing.md`.

**Számozás:** a terv ezt ADR-0012-ként említi; az a szám a vezérlőfelület ADR-jéé ([ADR-0012-control-surface](ADR-0012-control-surface.md)), ezért ez az ADR a 0019-es számot kapta. A tartalom a terv F0.4 sorával azonos.

## Háttér

A DeckLink SDI/HDMI hardver futtatókönyvtára (`libDeckLinkAPI.so`, a Blackmagic Desktop Video része) zárt kód, a `docs/licensing.md` 4. pontja eddig csak a BRAW-adapternek adott kivételt. A DeckLink és az ST 2110 két külön terület, közös médiapipeline-nal és közös vezérléssel (D4); ez az ADR csak a DeckLink-oldalt és a közös rétegek határát rögzíti.

## Döntések

1. **Licenc (D1).** A DeckLink I/O-gazda GPL-3.0-or-later kód, a GPL-3 7. pontja szerinti kiegészítő engedéllyel a `libDeckLinkAPI.so` linkelésére, a BRAW mintájára. A CFA4 a Desktop Videót nem szállítja, nem tölti le, nem telepíti. Nélküle a DeckLink nem elérhető, minden más működik (az ST 2110 sem függ tőle). Szöveg: [`licensing.md`](../licensing.md) 4. pont (F0.1).
2. **Folyamatmodell (D3).** Az eszközt a külön `cfa4-io-host` folyamat kezeli (`ProcessKind::IoHost`, sandbox-profil: READY-V7). A szerkesztő folyamatába a zárt könyvtár soha nem töltődik. A gazda összeomlása a motorban esemény, a felügyelő (`cfa4-io`) újraindítja; a felvétel a motor folyamatában fut, így a fájl az utolsó teljes képkockáig szabályosan lezárul.
3. **FFI (D2).** Vékony C++-réteg (`crates/decklink/shim/`, csak `extern "C"` és POD), a COM-szerű referenciaszámlálás és a visszahívások ott vannak. A C++ oldal korlátos sorba tesz, a Rust-szál olvas: **nincs szinkron visszahívás Rustba**, a C++-kivétel és a Rust-pánik nem keresztezi a határt. `unsafe` csak a `cfa4-decklink::ffi` modulban, `// SAFETY:` megjegyzéssel és ABI-tesztekkel (AGENTS R2.3, [ADR 0001](0001-platform-ffi.md)); a C++ réteg jóváhagyott nem-Rust komponens (R5.4), a Rust-port későbbi kiadásban lehetséges, és csak a DeckLink-folyamatba fordul.
4. **Betöltés.** `dlopen` futásidőben, az `ioHost` folyamatban; hiányában `Availability::NotInstalled` telepítési útmutatóval, nem hiba. A fordítás nem függ a fejlécektől: a `decklink` cargo-feature nélkül a workspace fejléc nélkül is épül; a feature-es build a `CFA4_DECKLINK_SDK_DIR` helyi SDK-t használja. A fejlécek vendorálása az EULA tulajdonosi átnézéséig nem dől el (`docs/decklink.md` 1.2).
5. **Gyűrű.** A képkockagyűrű a `cfa4-io-core` v2 elrendezése (READY-V2): előre lefoglalt rekeszek, a host szálai a kártya NUMA-csomópontjához köthetők, a túlcsordulás számlált elejtés, a DeckLink-visszahívás soha nem blokkol.
6. **Rétegek (D5, D6).** `cfa4-capture` (L1, HAL), `cfa4-anc` (a réteg helyét az F0.5 dönti), `cfa4-ingest` (L3, az egyetlen rögzítő, közös az élő stúdió S5-tel), `cfa4-io` (L5, felügyelet), `cfa4-decklink` (L5, SDK-kötés), `cfa4-io-host` (L6). Külön vezérlő-crate nincs: a TSL, a tally, az OSC és a MIDI a vezérlőfelület-motoron megy (ADR 0012).
7. **Adatút.** A szolgáltató csak ad és vesz (kép, hang, időkód, ANC, HDR, órák, események); puffer, kódolás, fájl és projekt a `cfa4-ingest`-é és a motoré. A kész felvétel a File Services `files.stage.*` útján véglegesül (READY-V9).
8. **Parancsok.** Minden funkció `io.*` parancs (id, címke, paraméter, `enabled()`), a vezérlőcsatornán és MCP-n elérhető, naplózott.
9. **Szerzői és eredeti kód.** A donortriázs eredménye ([`decklink-donors.md`](../decklink-donors.md)): kód nem kerül át; ha később igen, rögzített commit, fájlonkénti fejléc és nyilvántartási sor kell (R3.1).

## Elvetett lehetőségek

| Lehetőség | Miért nem |
| --- | --- |
| Tisztán Rust vtable-kötés a COM-szerű C++ API-ra | törékeny ABI-függés Rust-oldalon; a C++ réteg elszigeteli, és a tervben a későbbi port lehetősége megmarad (D2) |
| A `cfa4-studio-host` része | a stúdió és az I/O élettartama és összeomlási fertőzése eltér; külön folyamat tisztább (D3) |
| Saját rögzítő a DeckLinkhez | a közös `cfa4-ingest` az „egy rögzítőmotor” szabály miatt (D5) |
| A DeckLink-könyvtár betöltése a motor folyamatába | zárt kód a szerkesztő folyamatában: licenc- és összeomlási kockázat |
| GStreamer `decklinkvideosrc` mint fő út | nem képes minden szükséges metaadatot és ANC-t, a rögzítési szerződést nem teljesíti; csak tesztorákulum |

## Következmények

- A D1 jóváhagyásával a DeckLink-fejlesztés nem blokkolt; a licencmódosítás a `licensing.md`-ben van (F0.1).
- Új `ProcessKind::IoHost` már kész (READY-V7); a profil a `/dev/blackmagic*` csomópontokat és a Desktop Video könyvtárait olvasásra engedi, hálózat és programindítás nincs.
- Hardver nélkül végezhető rész: F1a (mock). A hardveres rész az F1b-től a referenciagépen, a `docs/decklink.md` tesztkörnyezete szerint.
- A `cfa4-anc` közös az ST 2110-40-nel: egyszer készül.

## Nyitott pontok

| # | Mit | Ki dönt |
| --- | --- | --- |
| 1 | A fejlécek vendorálása az EULA átnézése után | tulajdonos |
