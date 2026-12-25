# CFA4-VIDEO-EXTERNAL-SOURCES-001 v1.0: külső videóforrások (metaadat, felirat, átirat, engedélyes letöltés)

> **Kanonikus példány: [CFA4-Plans `CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md); ez a másolat nem érvényes** (a CFA4-Plans a legfrissebben elfogadott; István, 2026-12-25, a Plans #406 átvitel után; CFA4-PLANS-DUPLIKACIO-001 10. fejezet). A szöveg alatta változatlan.

> **Elsőbbség (felülírási sorrend):** ez az alap-terv < [F1-1.0](CFA4-VIDEO-EXTERNAL-SOURCES-001-F1-1.0.md) < [F2–F6-1.0](CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md) < [DÖNTÉSEK 2026-12-10](CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md); ütközés esetén a későbbi, a legfrissebben elfogadott érvényes. (CFA4-PLANS-DUPLIKACIO-001, 3. fejezet, István jóváhagyta 2026-12-19)

> **Állapot:** JÓVÁHAGYVA – végleges (FINAL-1.0). Horváth István 2026-11-15-én 23:40-kor (Europe/Budapest) jóváhagyta. A V-1–V-14 döntéseket István 2026-11-15-én meghozta (11. fejezet). A jóváhagyás a tervre szól, nem megvalósítási engedély: minden fázis (F0–F6) külön engedélyt igényel, automatikus merge vagy kiadás nincs. A dokumentum a `main`-en van.
> **Előzmény (2026-12-13, FINAL-1.1; R1.14b szerint beépítve: 2026-12-21):** Horváth István 2026-12-13 20:47-kor (Europe/Budapest) jóváhagyta a D-10 összevont eltérési táblázatot (FINAL-1.1), 2026-12-21 08:22 CET-kor pedig jóváhagyta, hogy a 30. kötegben visszavont (`afa90aadd`) #878 tartalma külön új `docs/plans/*.md` fájl nélkül, e tervfájl **14. fejezeteként** kerüljön be (R1.14b, `cfa4-plan-index`). Ebben a fájlban a DP-8 (a 7.2 lista, az 5.7 0600/0700 jogai és az 5.1/7 `.part`-név), a DP-14, a DP-15 és a DP-16 szövege, valamint a 14. fejezetben a teljes FINAL-1.1 eltérési táblázat; az F4 bemeneti korlátai (DP-17) az [F2–F6 terv](CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-F6-1.0.md) 5. fejezetében. Kódfejlesztésre nem ad felhatalmazást (#34 zár).
> **Döntés (2026-12-10, István, D-1):** a jóváhagyott eredeti azonosítója `b48d7eb2…` marad (`b48d7eb25f2b8fa57a3df1f08cd1cb1551ce93e597827a9cdd5ebe273cbc4e9e`). A tárolóbeli szöveg ennek a későbbi, jóváhagyott módosítása: a 2026-12-06-i pontosítás, a 2026-12-07-i 5.1 szabály és a 2026-12-10-i átvezetés. A döntéslista: [CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md](CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md).
> **Megerősítés (2026-12-10, István, D-2):** az 5.1 keresési szabálya marad. A `CFA4_FETCH` környezeti változó, ha nem üres, a futtatható fájl útja; különben a futó program melletti `cfa4-fetch`.
> **Átvezetés (2026-12-10, D-3, D-4, D-5, D-12):** a törzs sémahivatkozásai az external mezőnél v18 és `v17_to_v18` (F1 terv E-1). A 4.2 minta függvénye `fn v17_to_v18` (István, 2026-12-10 22:13): ez az `external` mező lépése. A kódbeli `fn v16_to_v17` az OM-A1b objektum-migrációja marad. A 4.5, az 5.6 és a 6. fejezet tiltólistájának 3. sora a FIOK-1.0 szerint módosult: a titokhely a Secret Broker, a belépés a Broker elkészültéig blokkolt. A VISION és a SECURITY aktuális sorszámai a `main` `a2385623` állapotára vonatkoznak; a régi számok előzménye: [ELOZMENY](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md) 4. fejezete.
> **Pontosítás (2026-12-06, István jóváhagyásával):** (1) a `.fcproj` séma **v18** a v17 helyett, mert a v17 az OM-A1b-é (`Project::objects`): a törzsben és az AC-10-ben minden „v17” és a sémalépést jelölő „`v16_to_v17`” a 2026-12-10-i D-3 szerint „v18”, „`v17_to_v18`” ([F1 terv](CFA4-VIDEO-EXTERNAL-SOURCES-001-F1-1.0.md) E-1); (2) a „A dokumentum a `main`-re nem került fel” mondat elavult volt, a 2026-12-10-i D-3 javította, a dokumentum a `main`-en van; (3) a `VISION.md:186` 2026-12-06-án a 187. sor volt, a `CFA4-SECURITY-001.md:122` (D5) a 128. sor; 2026-12-10-én (`a2385623`) a külső videóforrás bejegyzése a 188. sor, a D5 a 131. sor; (4) az F0 ebben a tárolóban a #37, az F3 tervét az F3 előtt újra kell írni (a `cfa4-fetch` már létezik; F1 terv E-2). Részletek: [eltérések jegyzéke](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELTERESEK-2026-12-06.md).
> **Pontosítás (2026-11-15, Europe/Budapest):** a korábban csak részben olvasott `lib.rs`, `request.rs`, `real_dcpomatic.rs` és `docs/agents.md` teljes olvasása után a 5.1, 5.3, 5.4, 7., 9., 12. és 13. fejezet frissült. Ezt követően a tulajdonos a dokumentumot jóváhagyta (lásd Állapot).
> **Kiinduló `main`:** `ce8057bb53fdee862a91633608af58d97a5a71c4` (#1385, 2026-11-15 20:59 CET). Ellenőrizve a `git fetch` után: a `main` nem változott. A négy fájl teljes olvasásakor a HEAD ugyanaz volt, fetch, pull és módosítás nélkül.
> **Előzmény:** CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001 v2.0 (a tulajdonos elemzésre adta át) és annak teljes elemzése (2026-11-15). A terv a v2.0 helyébe lép.
> **Platform:** Ubuntu 26.04 LTS, AMD64 (VISION.md 47–48).
> **Jelölés:** `fájl:sor` a `ce8057bb` állapotra vonatkozik, ha nincs más SHA. **[nyitott]**: forrásból nem ellenőrizhető tény. A tervben nincs olyan pont, amely tulajdonosi döntésre várna.

## 0. Összefoglaló

A CFA4 háromféleképpen kaphat külső videóforrásról adatot. A forrás mindig a `.fcproj` v18-ban rögzül.

- **S0 – offline import:** a felhasználó saját fájlja (felirat, átirat, oEmbed-JSON). Nincs hálózat, és a PG-től független (V-8).
- **S1 – oEmbed-metaadat:** csak a `cfa4-fetch` folyamaton át. Alapból kikapcsolva, minden kérés előtt jóváhagyó ablak jelenik meg, és minden kérés naplózódik (V-5).
- **ÁSZF-engedélyes letöltés:** csak ott, ahol a platform ÁSZF-je kifejezetten megengedi. Ugyanazon az úton fut, mint az S1, a KDN-18 közös letöltőre épül, és a motor csak a helyi fájlt kapja meg (V-9, V-11).

Harmadik fél scraperei (S2) teljesen ki vannak zárva (V-2). A donorkatalógust a terv nem veszi át (V-1).

## 1. Cél és hatókör

### 1.1 Cél
1. A már meglévő felirat- és átiratimportot kiegészíteni azzal, hogy honnan, mikor és milyen licenccel jött az adat (`ExternalRecord`).
2. Felhasználói jóváhagyással lekérni egy videó-URL nyilvános oEmbed-metaadatát: cím, szerző, szolgáltató, méret, bélyegkép-URL (oembed.com §2.3.4).
3. Videót letölteni, de csak ÁSZF-engedéllyel, és csak a felhasználó által kért, jóváhagyott esetben.
4. A közben szükséges biztonsági előfeltételeket megvalósítani: a `cfa4-fetch` programot, a host-engedélylistát, és a speech-letöltés átköltöztetését.

### 1.2 Hatókörben
- S0 a meglévő parancsokra építve:
  - `captions.import` (docs/captions.md:65)
  - SRT/VTT (captions.md:24–25)
  - `transcript.set` (docs/transcripts.md:26)
  - `ProjectItem::metadata` (crates/project/src/lib.rs:310–312)
- `.fcproj` v18 az `external` mezővel, `v17_to_v18` migrációval és `repair()`-rel.
- `cfa4-external` (L2) crate és `cfa4-fetch` (L6) program, a szolgáltatóleíró adatfájllal (KDN-18).
- Qt6 felület: importpanel, jóváhagyó ablak, Beállítások ▸ Külső források, naplónézet. Az egui be van fagyasztva, abba nem kerül új funkció (VISION.md 37–39).
- A speech modellletöltésének átköltözése a `cfa4-fetch`-be (V-12).
- A `mi.external_ref` származtatott tábla, csak a PG-4 után (V-7).

### 1.3 Hatókörön kívül
- **Harmadik fél scraperei** (Apify, APIMesa és társaik), bármilyen formában (V-2).
- **A donortár tartalma:** szöveg, link, affiliate-paraméter (V-1; licensing.md:12–13 és 102).
- **Fizetős vagy kulcsos API-k**, a felhasználó saját kulcsával sem (V-3, V-4; licensing.md:113–132).
- **Bejelentkezés, cookie, fiókhoz kötött tartalom, kommentek** és a 6. fejezet többi tiltott kategóriája (V-10).
- **Letöltés olyan platformról, amelynek ÁSZF-je nem engedi kifejezetten.** Ilyen például a YouTube: az ÁSZF engedély nélkül tiltja az automatizált hozzáférést és a letöltést (https://www.youtube.com/static?template=terms, hatályos 2023-12-15).
- **Feltöltés vagy publikálás videómegosztóra.** Ez a VISION.md 184. sorában nyitott külön kérdés (`ce8057bb`; 2026-12-10, `a2385623`: 185. sor), nem ennek a tervnek a része.
- **Felhős MI**, például felhős átírás. Erre a VISION.md 186-os kérdése általánosságban nyitott marad (`ce8057bb`; 2026-12-10, `a2385623`: 187. sor). Ez a terv csak a metaadat- és letöltési hálózati utat dönti el.
- **Bélyegkép automatikus letöltése:** a `thumbnail_url` csak szövegként tárolódik.
- **OxiMedia.**
- **CFA3/FA3-tervek:** csak jelzésként szerepelhetnek, jóváhagyásként nem.

## 2. Szabálytérkép

| Szabály | Forrás | Mit jelent itt |
|---|---|---|
| „FINAL 2.0” adatküldési tilalom | **[nyitott]**: a CFA4-MEDIA-INTELLIGENCE-001 FINAL 2.0 szövege „nincs a tárolókban” (docs/plans/CFA4-AI-MODEL-TRAINING-001.md:22; DATA-PG terv:232) | Nem hivatkozunk rá. A tartalmát az alábbi valós szabályok fedik le. |
| A felhasználó adatai nem hagyják el a gépet | VISION.md:49 | S1 és letöltés csak kérésenkénti jóváhagyással, a kimenő adat megmutatásával |
| Nincs futásidejű hálózati függőség | docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md:17–19 | Minden funkció hálózat nélkül is működik. A hálózat külön folyamat opcionális része. |
| A motor nem nyit kimenő kapcsolatot | ADR-F8:36; docs/plans/CFA4-SECURITY-001.md:122 (D5; `ce8057bb`; 2026-12-10, `a2385623`: 131. sor) | Hálózatot csak a `cfa4-fetch` használ |
| A `cfa4-fetch` szerepe | CFA4-SECURITY-001.md:82 és 122 (`ce8057bb`; 2026-12-10, `a2385623`: 83. és 131. sor); crates/sandbox/src/profile.rs:21–22 és 234–238; crates/sandbox/README.md:22–31 | Csak a letöltés célját írhatja, csak 443-ra és DNS-re kapcsolódhat, programot nem indíthat. **A `main`-en megvalósítva (frissítve: 2026-12-21):** az `apps/cfa4-fetch` bináris és a `crates/fetch-client` kliensréteg része a workspace-nek és a négy Linux csomagformátumnak (`.deb`, AppImage, `tar.gz`, Flatpak); az `apps/` alatt `cfa4`, `cfa4-cli`, `cfa4-fetch`, `cfa4-studio-host` és `cfa4-system-helper` található. |
| Ha hiányzik egy védelem, a rész nem indul | CFA4-SECURITY-001.md:121 (D4; `ce8057bb`; 2026-12-10, `a2385623`: 130. sor) | Sandbox nélkül a `cfa4-fetch` nem indul |
| A modell nem töltődik le a felhasználó tudta nélkül | VISION.md:154 (`ce8057bb`; 2026-12-10, `a2385623`: 155. sor) | A V-12 költöztetés után is jóváhagyással megy |
| A letöltés ma a motorban fut | crates/speech/src/models.rs:248 és 315–328; docs/security/threat-model.md:50 és 57 | V-12: a B3 előtt át kell költöztetni (threat-model:57) |
| SEC-02: az adat engedély nélkül nem hagyja el a gépet | docs/plans/CFA4-FILE-SERVICES-001-1.0.md:27 és 116 | Ugyanaz az elv |
| Nincs külső adatküldés engedély nélkül; nincs automatikus letöltés | CFA4-AI-MODEL-TRAINING-001.md:196, 334, 388–389 (AC-17, AC-18) | Ugyanaz az elv |
| Nincs fizetős rész és nincs használati korlát | docs/licensing.md:15–20 és 113–132 | Nincs költségkeret. A korlátok technikai (biztonsági) korlátok. |
| Licenc nélküli forrás = „all rights reserved” | licensing.md:12–13 és 102 | Donor: V-1 |
| Külön folyamatként futó külső program nem érinti a CFA4 licencét | licensing.md:108–111 | `cfa4-fetch` saját kód, GPL-3.0-or-later |
| Tulajdonosi minta: kapcsolható külső szolgáltatás | docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md:220–222 és 253 (D3) | Külön folyamat, alapból KI, kifejezett bekapcsolás |
| Tulajdonosi minta: KDN-18 közös letöltő | docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md:288, 324–326, 631 | Adatfájlban leírt szolgáltatók; letöltés előtt látszik a forrás, a méret és a licenc; jóváhagyás, hash, folytatás |
| Figyelmeztetés távoli erőforrásra | KDENLIVE:129 és 585 (KDN-46) | A motor URL-t nem nyit meg |
| Online frissítés csak kézi paranccsal | docs/plans/CFA4-CINECERT-001-v2.3.md:298 és 303 | Nincs háttérkérés |
| Titok csak a keyringben | crates/project/src/studio.rs:13; docs/plans/CFA4-LIVE-STUDIO-001.md:104–106; CINECERT:189, 311, 316 | A v1.0-ban nincs titok (V-3, V-4) |
| Online táblázatok „a cfa4-fetch-re várnak” | docs/credits-plan.md:330–331; docs/plans/CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md:246 | Más tervek is a `cfa4-fetch`-re várnak |
| Alkalmazáson belüli letöltés jóváhagyással megengedett, automatikus telepítés nem | TITLE-CREDITS-ILLESZTES:275 és 292 | Ugyanaz |
| Hálózati URL automatikusan nem futhat; az első kör helyi fájl | docs/plans/CFA4-FFMPEG-BACKEND-R1.md:109 és 181 | A motor és a médiaháttér csak helyi fájlt kap |
| Külső folyamat mintája (tulajdonos által jóváhagyva) | docs/plans/CFA4-DCPOMATIC-001-FINAL-1.0.md:4 (végleges, jóváhagyva 2026-11-13), 42 (D2), 71 és 74; megvalósítva: crates/dcpomatic/src/process.rs:1–3, 28–68, 99–132, crates/dcpomatic/README.md:44–56; ugyanez a minta: crates/dcp-inspect/README.md:51–61; az ADR-0011:37–43 és 79–80 ugyanezt írja le, de az ADR státusza még „javasolt” (3–5) | Argumentumtömb, shell nélkül, saját folyamatcsoport, kiürített környezet, privát 0700-s HOME/TMPDIR/munkakönyvtár, SIGINT, majd 5 s után SIGKILL, időtúllépés, ellenőrzés indulás előtt, a program keresése sosem a PATH-on. Eltérés: 5.1 |
| Helyi ellenőrzés internet nélkül; külső folyamat argumentumai biztonságosan; ideiglenes fájlok törlése | docs/plans/DCP-VALIDATION-2026-10-27.md:53, 526, 528 | Ugyanaz az elv: S0 hálózat nélkül, 5.1 |
| MI: csak a KDN-18-on át, jóváhagyással; felhős MI csak külön ADR-rel | AI_modules ADR-0008:117–119 és 331–332 (@`fc8b7335`) | V-4: kulcsos API csak külön ADR-rel |
| Az igazságforrás a `.fcproj`; a mi származtatott | DATA-PG terv:48, 400, 561 (P8, I5) | V-6, V-7 |
| Offline-first; az adat nem hagyja el a gépet | DATA-PG terv:78–79 és 435 (R1, R2) | S0 hálózat nélkül; S1 kérésenként |
| A terv a `main`-en él | VISION.md:56–57 | F0: a jóváhagyott terv a `main`-re kerül |

## 3. Architektúra

### 3.1 Egy összevont út

```text
Qt6 GUI ── importpanel / jóváhagyó ablak / napló ──▶ cfa4-cli serve (motor, L4, csak loopback)
                                                     │  external.* parancsok
                                                     │  cfa4-external (L2): leíró, terv, parser
                                                     │  cfa4-project (L1): ExternalRecord, .fcproj v18
                                                     │
                      (S1 és letöltés, egy jóváhagyott kérés)
                                                     ▼
                                     cfa4-fetch (L6, külön folyamat, Fetch-profil)
                                     host-engedélylista, 443, DNS, csak a célkönyvtár
                                                     │ HTTPS
                                                     ▼
                                      leíróban rögzített hostok (F2 után)
```

- **S0:** a felhasználó fájlja a motorba kerül. A motor a meglévő parancsokkal importál, és `ExternalRecord`-ot ír `Retrieval::UserFile` értékkel. Hálózat nincs.
- **S1:** a motor a leíró alapján `FetchPlan`-t készít. A GUI megmutatja a jóváhagyó ablakot. Csak jóváhagyás után indul a `cfa4-fetch`. Az oEmbed-választ már a `cfa4-fetch` normalizálja, a motor `repair()`-rel újra ellenőrzi. Rekord `Retrieval::OEmbed` értékkel.
- **ÁSZF-engedélyes letöltés:** két külön jóváhagyott kérés.
  1. Méretlekérdezés (`HEAD`), hogy a méret ismert legyen.
  2. A letöltés maga a felhasználó által választott célkönyvtárba: `.part`, SHA-256, átnevezés (crates/speech/src/models.rs:264–312 mintája).
  A motor a helyi fájlt újrahash-eli, és csak egyezés esetén importálja a szokásos médiaimporttal. URL a motorhoz és a médiaháttérhez nem jut (FFMPEG-R1:109 és 181).
- **S2:** kizárva (V-2, 6. fejezet).

### 3.2 Rétegek és csomagok (xtask/src/main.rs:97–143)

| Csomag | Réteg | Tartalom | Függőség |
|---|---|---|---|
| `cfa4-project` (meglévő, L1, main.rs:100) | L1 | `crates/project/src/external.rs`: `ExternalRecord`, `Retrieval`, `Produced`, `TosRef`, `repair_external()`; `Project::external` | változatlan |
| `cfa4-external` (új) | L2, ahogy a `captions` és a `speech` (main.rs:116, 118) | leírósémák és -validátor, `ExternalProvider` trait, oEmbed-parser, `FetchPlan`/`FetchRequest`/`FetchResult` IPC-típusok, tiltólista | `cfa4-project`, serde, `toml`; **hálózat és fájlrendszer nélkül** |
| `cfa4-format` (meglévő, L3, main.rs:133) | L3 | `v17_to_v18` | – |
| `cfa4-engine` (meglévő, L4, main.rs:134) | L4 | `external.*` parancsok, a `cfa4-fetch` indítása (`helper_exes`, profile.rs:123–125), hash-ellenőrzés, napló | `cfa4-external` |
| `cfa4-fetch` (új, `apps/cfa4-fetch`) | L6, ahogy a `studio-host` (main.rs:143) | az egyetlen hálózati program: rustls, ureq (a speech-ből áthozva), sandbox önlezárás | `cfa4-external`, `cfa4-sandbox` (L1, main.rs:110) |
| `cfa4-speech` (meglévő, L2) | L2 | a `download` feature és az `ureq` kikerül (models.rs:248, 315–328); a modellfájl-lista és a SHA marad | – |
| `cfa4-store` (DATA-PG) | a DATA-PG szerint | `mi.external_ref` migráció a PG-4-ben | DATA-PG terv:185 és 442 |
| Qt6 (`python/cfa4_qt/panels/`) | GUI | importpanel, jóváhagyó ablak, beállítások, napló | engine-parancsok (docs/qt-gui.md:64–70) |

Az `xtask` `LAYERS` táblájában (DP-8; a 2026-12-13-i `main` `05dcbbb` szerint) három sor van: `("external", 2)` (`xtask/src/main.rs:189`), `("fetch-client", 3)` (`:212`) és `("fetch", 6)` (`:226`).

## 4. Adatmodell és típusok

### 4.1 Rust-típusok (`cfa4-project`, L1)

```rust
// crates/project/src/external.rs
pub const MAX_RECORDS_PER_ITEM: usize = 32;
pub const MAX_FIELDS: usize = 32;
pub const MAX_FIELD_CHARS: usize = 10_000; // = studio MAX_TEXT_CHARS (studio.rs:24)
pub const MAX_URL_BYTES: usize = 4096;     // = studio MAX_PATH_BYTES (studio.rs:26)
pub const MAX_ID_CHARS: usize = 256;       // = a store azonosítóhatára (DATA-PG terv:61)

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExternalRecord {
    /// Leíró-azonosító: "file:srt", "file:vtt", "file:transcript-json", "file:oembed-json", "oembed:<id>", "download:<id>".
    pub provider: String,
    /// A szolgáltató saját videóazonosítója, ha ismert.
    pub external_id: Option<String>,
    /// Csak https://, legfeljebb MAX_URL_BYTES.
    pub url: Option<String>,
    /// Az oEmbed `version` mezője vagy a fájlformátum verziója.
    pub api_version: Option<String>,
    pub retrieval: Retrieval,
    /// A beolvasott bájtok SHA-256-ja (fájl, válaszjson vagy letöltött fájl), 64 kisbetűs hex.
    pub content_sha256: String,
    pub licence: Option<String>,
    /// A leíró ÁSZF-hivatkozása a lekérés pillanatában (S0-nál None).
    pub tos: Option<TosRef>,
    /// Engedélyezett mezők (4.4), szöveges értékkel.
    pub fields: BTreeMap<String, String>,
    /// Mit hozott létre a projektben.
    pub produced: Vec<Produced>,
    /// 1-től nő ugyanarra a (provider, external_id) párra; a régi rekord megmarad.
    pub revision: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Retrieval {
    UserFile { file_name: String },
    OEmbed { request_id: String, approved_at_utc_ms: i64 },
    Download { request_id: String, approved_at_utc_ms: i64, bytes: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TosRef { pub source: String, pub date: String } // date: ÉÉÉÉ-HH-NN

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Produced { Transcript, Captions, Metadata { keys: Vec<String> }, MediaFile }
```

- A `request_id` UUIDv7, ahogy a File Services azonosítója (CFA4-FILE-SERVICES-001-1.0.md:60–67).
- A `Transcript::source` értékkészlete nem változik: S0- és S1-eredetű átiratnál `"imported"` (crates/project/src/transcript.rs:68–76). Hogy honnan jött, azt az `ExternalRecord.produced` mutatja meg.

### 4.2 `.fcproj` v18 és migráció

```rust
// crates/project/src/lib.rs, Project (a 1277–1317. sor mintájára)
/// External sources (CFA4-VIDEO-EXTERNAL-SOURCES-001): where imported data came from, keyed by
/// the project item it belongs to. Schema v18.
#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
pub external: BTreeMap<ItemId, Vec<ExternalRecord>>,
```

```rust
// crates/format/src/lib.rs (a MIGRATIONS a 64–66. sorban, a SCHEMA_VERSION a 69–70. sorban)
fn v17_to_v18(doc: Value) -> Result<Value, String> {
    Ok(doc) // no-op bump: egy régebbi build mentéskor elhagyná az `external` mezőt
}
```

- **Miért no-op lépés:** a docs/project-files.md:69–73 szabálya szerint akkor kell sémaverziót emelni, ha egy régebbi build csendben eldobná az új mezőt. A minta a `v15_to_v16` (format/lib.rs:401–403).
- **Tesztek:**
  - kézi v17-es fixture a `crates/format/tests/fixtures/` alá (project-files.md:63–66)
  - `schema_version_matches_table` → 18 (format/lib.rs:410–412)
- **V-14:** a docs/project-files.md:55 táblázata csak v13-ig tart, a kód v16-on áll. Ezt külön dokumentációs javítás rendezi, ennek a tervnek nem része.

### 4.3 Repair-határok (a studio.rs:236–275 mintájára)

`repair_external(&mut BTreeMap<ItemId, Vec<ExternalRecord>>, &BTreeMap<ItemId, ProjectItem>) -> usize` betöltéskor fut, és visszaadja az eldobott elemek számát.

1. Eldobja a nem létező `ItemId`-hez tartozó rekordokat.
2. Eldobja azt a rekordot, amelynek a `provider`-e nem felel meg ennek: `^[a-z0-9][a-z0-9:._-]{0,63}$`.
3. Eldobja a nem `https://` kezdetű vagy `MAX_URL_BYTES`-nál hosszabb `url`-t. A rekord ilyenkor megmarad, csak az `url` lesz `None`.
4. Eldobja a rekordot, ha a `content_sha256` nem 64 kisbetűs hex.
5. `MAX_ID_CHARS`-ra vágja az `external_id`-t, `MAX_FIELD_CHARS`-ra a `fields` értékeit és a `licence`-t. Legfeljebb `MAX_FIELDS` kulcsot tart meg, és csak a 4.4 engedélyezett kulcsait. A `html` mindig kiesik.
6. Ugyanabból a (provider, external_id, revision) hármasból csak az elsőt tartja meg.
7. Tételenként legfeljebb `MAX_RECORDS_PER_ITEM` rekordot tart meg, a legnagyobb `revision`-öket.
8. Ha a `tos.date` nem ÉÉÉÉ-HH-NN alakú, a `tos` értéke `None` lesz.

### 4.4 Engedélyezett mezők

- **oEmbed** (oembed.com §2.3.4): `type`, `version`, `title`, `author_name`, `author_url`, `provider_name`, `provider_url`, `cache_age`, `thumbnail_url`, `thumbnail_width`, `thumbnail_height`, `width`, `height`.
- **A `html` mezőt soha nem tároljuk és nem rendereljük.** Az oembed.com §3 XSS-kockázatot ír, és ha szükséges, idegen domainről töltött iframe-et ajánl. A CFA4-ben nincs beágyazott lejátszó.
- **URL-mezők** (`author_url`, `provider_url`, `thumbnail_url`) csak `https://` sémával maradnak meg (oembed.com §3). Szövegként tárolódnak, a CFA4 nem nyitja meg őket.
- **S0** fájlnév, nyelv és formátum mezőket tárol.

### 4.5 A szolgáltatóleíró adatfájl (KDN-18, V-11)

- Hely: `data/external-providers/<id>.toml`. A fájlnévben a `:` helyett `-` áll; az azonosító a fájlon belüli `id`.
- A csomag a validátoron átment, F2-ben jóváhagyott leírókat viszi.
- A felhasználó a Beállításokban nem vehet fel újat, csak a meglévőket kapcsolhatja be vagy ki.

```toml
schema = 1
id = "oembed:pelda"                 # ^(oembed|download):[a-z0-9._-]{1,48}$
name = "Példa videószolgáltató"
kinds = ["oembed"]                  # "oembed" | "download"
allowed_hosts = ["www.pelda.hu"]    # pontos hostnevek; nincs * és nincs IP-literál
url_schemes = ["https://www.pelda.hu/video/*"]   # oembed.com §2.1
endpoint = "https://www.pelda.hu/oembed"         # host ∈ allowed_hosts
tos_source = "https://www.pelda.hu/aszf"         # az ÁSZF pontos URL-je
tos_date = "2026-11-15"                          # az ellenőrzött ÁSZF-változat dátuma
tos_permits = ["oembed"]            # amit az ÁSZF kifejezetten megenged; a "download" csak szó szerinti engedéllyel
tos_quote = "…"                     # az engedélyt adó ÁSZF-mondat szó szerint
legal_gate = "F2-pelda-2026-11-15"  # az F2 döntési bejegyzés azonosítója
licence_note = "A tartalom a feltöltőé; a CFA4 csak a metaadatot tárolja."
```

**A validátor elutasítja a leírót, ha:**
- hiányzik a `tos_source`, a `tos_date`, a `tos_quote` vagy a `legal_gate`;
- a `kinds` nem részhalmaza a `tos_permits`-nek;
- van benne `http://`, csillag, IP-literál, userinfo vagy 443-tól eltérő port;
- az `endpoint` vagy egy `url_schemes`-elem hostja nincs az `allowed_hosts`-ban;
- van benne titok a leíróban (`client_secret`, jelszó, API-kulcs, süti, statikus `token` vagy `header`);
- van benne alapértelmezett bekapcsolást jelző mező;
- az `id` vagy a `name` illeszkedik a 6. fejezet tiltólistájára.

**Engedett, nem titkos `auth` tábla** (FIOK-1.0, 2026-12-07, a 4.5 módosítása, D-4): `auth.method` (`none`, `oauth2_pkce` vagy `device_code`), `auth.authorize_url`, `auth.token_url`, `auth.revoke_url` (opcionális), `auth.scopes`, `auth.setup_note`, `auth.setup_url`. Minden URL https, a host az `allowed_hosts`-ban. A `client_id` nem a leíróban van: a felhasználó a saját regisztrációjából adja meg, és a `preferences.json`-ba kerül. A `client_secret`, a jelszó, az API-kulcs, a süti és minden statikus titok továbbra is elutasított. A V-3 (nincs saját fizetős kulcs) és a V-10 (nincs cookie-alapú hozzáférés) marad.

**Elévülés:** ha a `tos_date` 365 napnál régebbi, a leíró futásidőben „ÁSZF-ellenőrzés esedékes” állapotba kerül, és nem használható, amíg az F2 újra nem ellenőrzi.

**A v1.0 csomagban nincs előre felvett szolgáltató.** Leíró csak F2-döntéssel kerülhet be. YouTube-letöltési leíró nem készülhet, mert az ÁSZF tiltja (1.3).

### 4.6 `ExternalProvider` trait (`cfa4-external`, L2)

```rust
pub trait ExternalProvider {
    fn descriptor(&self) -> &ProviderDescriptor;
    /// Tiszta függvény: I/O nincs. A jóváhagyó ablak mindent innen mutat.
    fn plan(&self, req: &ImportRequest) -> Result<FetchPlan, ProviderError>;
    /// Tiszta függvény: a cfa4-fetch már korlátozott, ellenőrzött válaszát normalizálja.
    fn parse(&self, plan: &FetchPlan, resp: &FetchResult) -> Result<ExternalRecord, ProviderError>;
}

pub trait LocalImporter { // S0
    fn id(&self) -> &str; // "file:srt" …
    fn import(&self, file_name: &str, bytes: &[u8]) -> Result<(ExternalRecord, ImportPayload), ProviderError>;
}

pub struct FetchPlan {
    pub request_id: String,            // UUIDv7
    pub provider: String,
    pub purpose: Purpose,              // OEmbed | Probe | Download
    pub url: String,                   // a ténylegesen hívott URL (az endpoint + a kódolt videó-URL)
    pub host: String,
    pub max_bytes: u64,                // 5.5
    pub target: Option<PathBuf>,       // csak Download: a felhasználó választotta könyvtár
    pub approval: ApprovalInfo,        // 5.3
}
```

A szolgáltató nem lát hálózatot, ezért minden szolgáltató offline, fixture-ökkel tesztelhető.

### 4.7 `mi.external_ref` DDL (V-7, csak a PG-4 után)

```sql
-- cfa4-store migráció, SET ROLE cfa4_owner_mi (DATA-PG terv:386); a PG-4 része (DATA-PG terv:185, 442)
CREATE TABLE mi.external_ref (
    id               uuid        PRIMARY KEY,
    asset_id         uuid        NOT NULL REFERENCES mi.asset(id) ON DELETE CASCADE,
    media_item_ref   text        NOT NULL CHECK (char_length(media_item_ref) BETWEEN 1 AND 256),
    provider         text        NOT NULL CHECK (provider ~ '^[a-z0-9][a-z0-9:._-]{0,63}$'),
    external_id      text        NULL     CHECK (char_length(external_id) <= 256),
    url              text        NULL     CHECK (url LIKE 'https://%' AND octet_length(url) <= 4096),
    api_version      text        NULL     CHECK (char_length(api_version) <= 32),
    retrieval        text        NOT NULL CHECK (retrieval IN ('user_file', 'oembed', 'download')),
    content_sha256   bytea       NOT NULL CHECK (octet_length(content_sha256) = 32),
    licence          text        NULL     CHECK (char_length(licence) <= 10000),
    tos_source       text        NULL,
    tos_date         date        NULL,
    record_revision  integer     NOT NULL CHECK (record_revision >= 1),
    retrieved_at     timestamptz NULL,
    source_rev       text        NOT NULL,
    UNIQUE (asset_id, media_item_ref, provider, record_revision)
);
CREATE INDEX external_ref_provider_idx ON mi.external_ref (provider, external_id);
```

- **Csak sémán belüli FK** (`mi.asset`, DATA-PG terv:240). Sémák közötti FK nincs.
- **A tábla származtatott.** A `.fcproj`-ból bármikor újraépíthető a `mi.project_link`-en át (DATA-PG terv:241 és 264–272), a `source_rev` ugyanazt jelenti, mint a `mi.transcript`-ben (DATA-PG terv:243).
- **Mező, amely a `.fcproj`-ban nincs, a táblában sincs.** A `fields` nem kerül a PG-be: a keresés a projektből olvassa.

## 5. `cfa4-fetch`, kapcsolók, titkok, korlátok, jóváhagyás, napló

### 5.1 Folyamatmodell (a CFA4-DCPOMATIC-001 jóváhagyott mintája)

A minta a jóváhagyott CFA4-DCPOMATIC-001 (4., 42., 71. és 74. sor) és annak megvalósítása (crates/dcpomatic/src/process.rs). Ugyanezt írja le az ADR-0011:37–43, és ugyanígy működik a `cfa4-dcp-inspect` is (README.md:51–61).

1. **Keresés** (tervmódosítás, István jóváhagyta 2026-12-07; a valós `cfa4_fetch_client::locate()` szerint, `crates/fetch-client/src/lib.rs`): a motor a `cfa4-fetch`-et két lépésben keresi, **a `PATH`-on soha**:
   - **Fejlesztői és tesztelési felülírás:** a `CFA4_FETCH` környezeti változó, ha be van állítva és nem üres, a futtatható fájl útja (az üres érték nem számít felülírásnak).
   - **Alapértelmezett hely:** a futó program melletti `cfa4-fetch` nevű fájl. Fordítási idejű előtag és `CFA4_FETCH_DIR` / `CFA4_FETCH_BIN` nincs; a DCP-o-matic-féle előtag csak külső, rögzített verziójú eszköznél indokolt.
   - **Elérhetőség:** ha a program hiányzik vagy nem indul, az `external.status` a `Dcpomatic::locate()` `Unavailable` mintájára (lib.rs:85–87, 186–197; CFA4-DCPOMATIC-001:72) „nem elérhető” állapotot ad, okkal, és a CFA4 többi része változatlanul működik.
   - **Nem átvett, indokkal:** a harmadik féltől származó, rögzített DCP-o-matic kiadás alsó verzióhatára (`MIN_VERSION` 2.18.51, lib.rs:50, 216–221; real_dcpomatic.rs:38). A `cfa4-fetch` a CFA4 saját programja, nem külső, rögzített eszköz.
2. **Indítás:** kérésenként egy példány, argumentumtömbbel, shell nélkül, saját folyamatcsoportban (`process_group(0)`, process.rs:66). A futtatható fájl frissen írt állapotából adódó átmeneti `ETXTBSY` hibánál rövid ismétlés (process.rs:70–84). A `cfa4-fetch` összeomlása hiba a motornál, soha nem a CFA4 összeomlása (lib.rs:9 mintája).
3. **Környezet:** kiürítve (`env_clear`, process.rs:53–68). Csak a `LANG`/`LC_ALL` megy át, és ha egyik sincs, `LANG=C.UTF-8` (process.rs:57–64).
   - **Eltérés:** a `PATH` és az `LD_LIBRARY_PATH` nem megy át, mert a `cfa4-fetch` programot nem indít (tests.rs:54), és nem prefixbe fordított könyvtárakkal fut.
   - A proxy-változók nem mennek át (6. fejezet, 4. pont).
   - `HOME`, `TMPDIR` és a munkakönyvtár egy privát, 0700-s könyvtár. A motor hozza létre, és a futás után törli (process.rs:28–49, 65–66). A Fetch-profil ezt nem teszi írhatóvá, csak semleges munkakönyvtár.
4. **Csatorna – eltérés a mintától, indokkal:** a DCP-o-matic és a dcp_inspect fájlba írja a kimenetet, hogy ne teljen meg a pipe, és a stdin-jük zárva van (process.rs:1–3; dcpomatic README.md:44 és 47; dcp-inspect README.md:51–57). A `cfa4-fetch` viszont a Fetch-profil miatt semmit nem olvashat, és csak a letöltés célját írhatja (tests.rs:49–54). Fájlos csatornához a profilt bővíteni kellene. Ezért marad a pipe:
   - a kérés egyetlen JSON-sor (`FetchRequest`) a stdin-en, legfeljebb 64 KiB, utána a motor zárja a stdin-t;
   - a válasz a stdout-on érkezik (haladássorok és egy záró `FetchResult`, legfeljebb 1 MiB + haladás). **A motor saját szálon folyamatosan olvassa**, így a pipe nem telik meg;
   - a stderr-ből csak az utolsó 4 KiB marad meg hibaüzenetnek (a process.rs:26 és 168–173 `TAIL` és `last_message` mintájára).
5. **Önlezárás az első lépésben:** a `cfa4-sandbox` Fetch-profilja (profile.rs:234–238). Csak a letöltés célja írható, kifelé csak 443-ra és DNS-re lehet kapcsolódni, programindítás nincs (tests.rs:49–54). Ha a lezárás nem sikerül, a program kilép, és nem kapcsolódik (D4, SECURITY-001:121 a `ce8057bb`-n; 2026-12-10, `a2385623`: 130. sor).
   - **Különbség a DCP-o-matictól:** annak a hálózati tilalma ma csak a `--no-remote` kapcsolón múlik (crates/dcpomatic/src/request.rs:383; CFA4-DCPOMATIC-001:130), saját sandbox-profilja nincs (profile.rs folyamatfajtái, sandbox/README.md:22–31). A `cfa4-fetch` nem kapcsolóra, hanem kernelszintű profilra és programszintű hostlistára (5.2) támaszkodik.
6. **Ellenőrzés indulás előtt:** a motor indítás előtt ellenőrzi a kérést (leíró, kapcsolók, host, cél). Hibás kérésre nem indul folyamat (CFA4-DCPOMATIC-001:74; dcpomatic README.md:51–53).
7. **Megszakítás:** SIGINT a csoportnak, 5 s után SIGKILL (process.rs:23–24 és 99–120; ADR-0011:42–43).
   - A DCP-o-matic a félkész filmkönyvtárat megszakításkor és időtúllépéskor törli, motorhiba után viszont megőrzi, mert a naplója abban van (lib.rs:225–241; dcpomatic README.md:48–50).
   - **Eltérés, indokkal:** a `.part` nem diagnosztikai napló, hanem félkész letöltés. Megszakításkor, időtúllépéskor, motorhibánál és akkor is törlődik, ha a folyamatot SIGKILL állította le (a `cfa4-fetch` töröl, ha tud; SIGKILL esetén a motor). A félkész fájl neve `<név>.<tag>.part`: a `tag` az adott futásé, ezért két egyidejű letöltés ugyanabba a könyvtárba nem írja és nem törli a másik fájlját (`crates/fetch-client/src/lib.rs`, `part_name`; DP-8). A diagnosztika a JSONL-naplóba és a stderr utolsó 4 KiB-jába kerül (5.7, 5.1 4. pont).
8. **Időtúllépések:**
   - kapcsolódás: 30 s (a models.rs:315–328 ügynökének értéke)
   - oEmbed és HEAD összesen: 60 s
   - letöltés: 120 s haladás nélkül, ami a vezérlőcsatorna 2 perces socket-határával egyezik (docs/control-protocol.md:21)
   Lejáratkor SIGKILL a csoportnak (process.rs:121–125).
   **Eltérés, indokkal:** a DCP-o-matic egy teljes futtatásra 48 órát ad (lib.rs:170, 199–204), mert egy 4K nagyjáték kis gépen lassú; a `--version` lekérdezés 60 s (lib.rs:217). A `cfa4-fetch` hálózati kérés, ezért rövidebb, tevékenységhez kötött korlátokat kap.
9. **Kimenet:**
   - oEmbed esetén normalizált mezők (4.4)
   - Probe esetén `Content-Length` és `Content-Type`
   - Download esetén a cél útja, a mérete és a SHA-256-ja
   A válasz nyers HTML-je és törzse soha nem kerül a motorhoz.
10. **A motor oldalán:**
    - a `FetchResult`-ot a `repair_external()` újra ellenőrzi;
    - letöltés után a motor újrahash-eli a fájlt, és csak egyezés esetén importálja;
    - a médiaháttér csak helyi utat kap.

### 5.2 Host-engedélylista (V-13, programszinten)

A sandbox-profil csak portot szűr (profile.rs:236–237). A hostellenőrzést ezért a `cfa4-fetch` maga végzi, **minden kapcsolódás előtt**:

1. A séma `https`, a port 443, nincs userinfo. A host kisbetűsítve, IDNA-normalizálva **pontosan** szerepel a leíró `allowed_hosts` listájában.
2. IP-literál tilos. A feloldott címek közül a loopback, a privát, a link-local, a CGNAT és a multicast címet elutasítja. Ez SSRF-védelem.
3. Átirányítás legfeljebb 3, és mindegyik célt ugyanez a szabály ellenőrzi. Engedélyezett hostról nem engedélyezettre átirányítani hiba.
4. **TLS:** rustls és a platform-hitelesítő (`apps/cfa4-fetch/src/main.rs` `agent()`, `TlsProvider::Rustls` és `RootCerts::PlatformVerifier`; a 2026-12-13-i `main` `05dcbbb` szerint a 182–198. sor). A `models.rs:315–320` hivatkozás elavult (DP-8).
5. **Fejlécek:** rögzített `User-Agent: CFA4/<verzió>`. Nincs cookie-tár, `Authorization`, `Referer`, sem egyéni fejléc.

A speech-letöltés (V-12) saját leírót kap: `download:hf-openai-whisper`, a `huggingface.co` hosttal (models.rs:340). Hogy a Hugging Face mely CDN-hostjaira irányít át, az **[nyitott]**. Az F3-ban a valódi szolgáltatással futó teszt állapítja meg, és a leíróba kerül.

### 5.3 Jóváhagyó ablak (Qt6, minden kérés előtt)

**Az ablak mutatja:**
- a szolgáltató nevét és azonosítóját;
- a kérés célját: metaadat, méretlekérdezés vagy letöltés;
- a pontosan hívott URL-t és hostot;
- **mi hagyja el a gépet:** a hívott URL a benne kódolt videó-URL-lel, a gép IP-címe, a `User-Agent`;
- a méretet: oEmbednél a felső határt (5.5), letöltésnél a méretlekérdezés `Content-Length` értékét;
- a licencet: a leíró `licence_note` mezőjét, és ha van, a válasz adatát;
- az ÁSZF-forrást és -dátumot (`tos_source`, `tos_date`);
- a célt: csak projektmetaadat, vagy fájlút.

**Gombok:** „Ezt az egy kérést engedélyezem” és „Mégse”. Az alapértelmezett fókusz a „Mégse”. Nincs „mindig engedélyezem” lehetőség.

**A jóváhagyás csak a GUI ablakából jöhet.** A `docs/agents.md` két MCP-módot különböztet meg (10–16): a headless (`cfa4-cli mcp --demo` vagy `--project`, nincs ablak) és a híd (`cfa4-cli mcp --bridge`, a futó asztali alkalmazás). A headless MCP-nek nincs mappakorlátozása, oda ír, ahová a felhasználó (agents.md:17–19).
- **Headless MCP és headless CLI:** az `external.fetch.run` elutasítva (`cfa4-cli mcp` headless, control-protocol.md:200). Ablak nincs, jóváhagyás nincs.
- **Híd / vezérlőcsatorna:** a kérés elindulhat, de a jóváhagyó ablaknak az asztali alkalmazásban meg kell jelennie, alapértelmezett fókusz a „Mégse”. A `ui_click` / `ui.key` kattintásának maradék kockázatát a 9. fejezet tárgyalja (agents.md:85–88, 156–160).
- **MCP-eszközjelzések:** ha ehhez a funkcióhoz külön MCP-eszköz készül, a négy hintet be kell állítani (agents.md:104–107), köztük az `openWorldHint` (hálózat) értékét; az eszköz nem lehet csak olvasható. A v1.0-ban a parancs a meglévő `command_run`-on át megy.
- **Hosszú futás:** a letöltés haladása a GUI-ban jelenik meg. Az export MCP-haladás/lemondás mintáját (agents.md:119–139) a v1.0 nem veszi át, mert headlessből a letöltés nem indítható; a lemondás a `.part` fájlt ettől függetlenül törli (5.1, 7. pont).

### 5.4 Kill-switch három szinten

1. **Build:** a `cfa4-fetch` külön bináris a futó program mellett, vagy a nem üres `CFA4_FETCH` útján (5.1, 1. pont; D-2, DP-8). Ha nincs telepítve, az `external.status` a `Dcpomatic::locate()` `Unavailable` mintájára (lib.rs:85–87, 186–197) „nem elérhető” állapotot ad, az S1 és a letöltés nem indul, minden más működik (ADR-F8:17–19; CFA4-DCPOMATIC-001:78). A `cfa4-speech` `download` feature-e megszűnik, a motorban nem marad hálózati kód.
2. **Globális beállítás** a `preferences.json`-ban, amely nem projektadat (docs/project-files.md:226–231):
   - `external.network.enabled = false` (alapértelmezés)
   - `external.download.enabled = false` (alapértelmezés; csak bekapcsolt hálózat mellett állítható)
3. **Szolgáltatónként:** `external.providers.<id>.enabled = false` (alapértelmezés).

A három kapcsoló (`external.network.enabled`, `external.download.enabled`, `external.providers.<id>.enabled`) `human_only` (R5.12; DP-14, Horváth István, 2026-12-13 20:41): csak a GUI saját, felhasználói gesztushoz kötött útja állíthatja őket. A vezérlőcsatorna, az MCP, a CLI és az automatizálás elutasítja. A kódbeli kikényszerítés nem ennek a szövegnek a része (#34 zár).

A kapcsolók mellett minden egyes kérés előtt ott van a jóváhagyó ablak is (5.3). Ha bármelyik szint ki van kapcsolva, a motor `FetchPlan`-t sem készít. Ilyenkor nem jelenik meg ablak, és nem indul folyamat.

### 5.5 Korlátok (nem költség, licensing.md:113–132)

| Korlát | Érték |
|---|---|
| Kérés jóváhagyásonként | 1. Újrapróbálás csak új jóváhagyással. Háttérkérés, ütemezett kérés és előbetöltés nincs (CINECERT:298, 303) |
| Egyidejű `cfa4-fetch` | legfeljebb 2 (1 metaadat + 1 letöltés) |
| Ugyanarra a hostra | legalább 2 s két kérés között |
| oEmbed-válasz | legfeljebb 1 MiB, `Content-Type: application/json` (oembed.com §2.3.1), UTF-8 |
| HEAD | törzs nélkül; `Content-Length` kötelező |
| Letöltés | `Content-Length` kötelező, a fájl legfeljebb ekkora lehet. Ha nincs ilyen fejléc, nincs letöltés |
| Átirányítás | legfeljebb 3 |
| Fizetős vagy kulcsos szolgáltatás | nincs: a validátor elutasítja (4.5) |

### 5.6 Titokkezelés

- **A titokhely a Secret Broker** (FIOK-1.0 C-1, István 2026-12-07, D-5): titkosított tár, a SETTINGS-MENU-001 szerinti döntés. A Secret Service (zbus) nem a titokhely. Süti és saját fizetős kulcs továbbra sincs (V-3, V-10). A leíróban statikus titok nincs (4.5).
- **A belépés a Secret Broker elkészültéig blokkolt** (FIOK-1.0 C-2, D-5). Nincs tartalék titoktár. A nem hitelesített lekérések ettől függetlenül működnek.
- **A token**, ha a belépés később engedélyezett: nem kerül a `.fcproj`-ba (studio.rs:13), naplóba, argumentumba, környezeti változóba, és sem a bridge, sem az MCP nem adhatja vissza (FIOK-1.0 1.3; CINECERT:189 és 311; control-protocol.md:15–16).
- **Ha később külön ADR kulcsos API-t enged (V-4):** a kulcs ugyanebbe a Secret Brokerbe kerül. A projektfájlra, a naplóra, az argumentumra, a bridge-re és az MCP-re vonatkozó tilalom érvényes.

### 5.7 Naplózás

- **Hely:** `${XDG_STATE_HOME:-~/.local/state}/cfa4/external-requests.log`, helyi, JSON Lines formátumban, csak hozzáfűzéssel. 10 MiB után forgatás, 3 fájl marad.
- **Mezők:** `ts_utc`, `request_id`, `provider`, `purpose`, `host`, `url`, `decision` (`approved`, `cancelled` vagy `refused_by_policy` a kapcsoló, a validátor vagy a hostlista miatt), `status`, `bytes`, `sha256`, `error`.
- **Soha nem kerül bele:** választörzs, titok vagy fejlécérték. Az URL-ből a userinfo (a séma és a host közötti felhasználónév és jelszó) a naplóba írás előtt le van vágva (DP-16, Horváth István, 2026-12-13 20:42; `ExternalLog::sanitized`).
- **Jogok:** a naplófájl 0600, a könyvtára 0700 (DP-8; `crates/engine/src/external_log.rs`, `open_private` 0o600, `create_private_dir` 0o700).
- **Megtekintés és törlés:** Beállítások ▸ Külső források ▸ Napló. Az `external.log` olvasása csak a GUI-é (DP-15, Horváth István, 2026-12-13 20:42): a vezérlőcsatorna, az MCP, a CLI és az automatizálás nem olvashatja. A kódbeli korlátozás nem ennek a szövegnek a része (#34 zár). Az `ExternalRecord` `request_id`-je a naplósorra mutat.
- **A napló a gépen marad** (R2, DATA-PG terv:79). Tartalmazhat személyes adatot (`author_name`) és a felhasználó érdeklődését jelző URL-eket.

## 6. Tiltólista (V-10) és S2-kizárás

A tiltott kategóriákra **nincs** szolgáltatóleíró, parancs vagy kód. A validátor és a `cfa4-fetch` technikailag is kizárja őket. A számok csak jelzések: a donor VIDEOS-szakaszának teljes gépi bejárásából származnak (donor `settings/APIFY_ACTORS.md:29076–30361` @`25f6cb31`, 979 tétel).

| # | Kategória | Kikényszerítés | Jelzés a donorból |
|---|---|---|---|
| 1 | Vízjel-eltávolítás | Nincs ilyen funkció; a leíró nem deklarálhatja | 36 tétel |
| 2 | Nézettség-generálás | Egy kérés jóváhagyásonként, hostonként 2 s, nincs ismétlés | 2 tétel („view generator”) |
| 3 | Cookie-alapú hozzáférés | Nincs cookie-tár (V-10). A hivatalos belépés nem titkos auth-táblája megengedett (FIOK-1.0, 4.5); süti, jelszó, API-kulcs és statikus titok a leíróban tiltott. A belépés a Secret Broker elkészültéig blokkolt (5.6) | 12 tétel |
| 4 | Residential proxy | Kiürített környezet, nincs proxy-beállítás, csak közvetlen kapcsolat az engedélyezett hosttal | 61 tétel („proxy”) |
| 5 | Email- és telefonszám-gyűjtés | Csak a 4.4 mezői maradnak meg | 37 tétel |
| 6 | Felnőtt tartalom | Az F2 ilyen platformra nem ad leírót; a validátor a tiltólistás nevet elutasítja | 12 tétel |
| 7 | Kommentek tömeges gyűjtése | Nincs kommentmező és nincs kommentvégpont | 166 tétel („comment”) |

**S2:** harmadik fél scraperei, aggregátorai és API-piactere (Apify, APIMesa) nem lehetnek szolgáltatók, mert a host csak a tartalom saját platformja lehet, és csak F2-döntéssel (4.5).

**A donor helyzete:**
- nincs LICENSE;
- minden linken affiliate-paraméter van (donor `fetch_apify_actors.js:11`);
- a donor maga is figyelmeztet a platform-ÁSZF-re és a GDPR-ra (donor `README.md:167` és `170`).
Ezért csak piaci jelzés (V-1).

## 7. Tesztek

| Szint | Teszt |
|---|---|
| `cfa4-project` | A `repair_external()` minden 4.3-szabályra kap ellenséges bemenetet; oda-vissza szerializálás; üres `external` esetén nincs kimenet (`skip_serializing_if`) |
| `cfa4-format` | a v17-es fixture az aktuális sémára töltődik; a `v17_to_v18` no-op (DP-8; a 2026-12-13-i `main` `05dcbbb` szerint a `SCHEMA_VERSION` 21, `crates/format/src/lib.rs:83`, teszt `:506`, ezért a `== 18` már nem igaz); egy régebbi build az általa nem ismert sémát verzióhibával utasítja el (project-files.md:69–73) |
| `cfa4-external` | Validátor: minden 4.5-elutasítás, a 365 napos elévülés, a tiltólista. oEmbed-parser fixture-ökkel: `html` eldobva, nem https URL eldobva, ismeretlen kulcs eldobva, 1 MiB fölött hiba, nem JSON típus hiba. A `kinds ⊄ tos_permits` eset hiba |
| Folyamatvezérlés (motor) | Hamis `cfa4-fetch` shell-szkripttel, a dcpomatic és dcp-inspect tesztjeinek mintájára (CFA4-DCPOMATIC-001:76; dcpomatic README.md:60–63; dcp-inspect README.md:108–116): pontos argumentumtömb; kiürített környezet; privát könyvtár törlése; a `PATH` soha nem keresett; üres `CFA4_FETCH` nem felülírás, a futó program melletti `cfa4-fetch` az alap (D-2, DP-8; a `CFA4_FETCH_BIN` nem létezik); hiányzó program esetén `external.status` „nem elérhető”; megszakítás, amely a csoport háttérben indított gyermekét is leállítja; időtúllépés; folyamatosan olvasott stdout nagy kimenetnél sem akad el |
| `cfa4-fetch` | Helyi TLS-tesztszerverrel (hálózat nélküli CI): host nincs a listán; IP-literál; privát cím a DNS-ben; átirányítás nem engedélyezett hostra; 4. átirányítás; nincs `Content-Length`; túlméret; időtúllépés; SIGINT/SIGKILL; `.part` takarítása; SHA-egyezés. Az önlezárás után a `security.status` a `fetch` profilt mutatja (control-protocol.md:65) |
| Sandbox | A motor profilja nem kap kimenő hálózatot. A `fetch` csak a célt írhatja (tests.rs:49–54 bővítése) |
| Kapcsolók | Alapállapotban egyik `external.*` parancs sem indít folyamatot, és nem nyit ablakot. Mindhárom szint önállóan tilt |
| Jóváhagyás | Headless MCP/CLI-ből az `external.fetch.run` hiba (agents.md:10–16). Hídból a kérés csak az asztali jóváhagyó ablak után fut le. A „Mégse” után nincs folyamat. A naplóban `cancelled` sor jelenik meg |
| Napló | Minden ágról pontosan egy sor; nincs törzs és nincs fejléc; forgatás |
| Engine | Letöltés után a motor újrahash-el; eltérésnél nincs import; URL nem jut a médiaháttérhez (FFMPEG-R1:109 és 181) |
| Speech (V-12) | A `cfa4-speech` `ureq` és `download` nélkül fordul. A modellletöltés a `cfa4-fetch`-en át megy, SHA-val. A models.rs:340-es URL-teszt megmarad |
| Qt6 | Az importpanel és a jóváhagyó ablak automatizálási azonosítókkal; valódi motor elleni teszt a `python/tests/test_qt_gui.py` mintájára (qt-gui.md:187) |
| mi (F6) | Újraépítés a `.fcproj`-ból; a CHECK-ek; nincs sémák közötti FK |
| Agents DoD (docs/agents.md:360–372) | Az `external.*` parancsok címkével, menüúttal és paraméterleírással regisztrálva; a tiltott (disabled) eset teszttel fedett (5.4 kapcsolók); az S0/import undo/redo a meglévő importmintát követi; minden új interaktív vezérlőnek van automatizálási azonosítója; vezérlőcsatornás végigvitel és képernyőkép; a crate README és a progress dokumentumok frissülnek |
| Valódi szolgáltatás | Csak kézi, jelölt futtatás, egy F2-ben jóváhagyott leíróval. A CI-ben nincs külső hálózat. Mint a `real_dcpomatic.rs` (51–58): ha a szükséges környezet nincs beállítva, a teszt kihagy és átmegy, nem bukik |

Kötelező CI-kapuk:
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- `cargo xtask layers`, `cargo deny check licenses sources advisories` (CFA4-FFMPEG-BACKEND-R1.md:250–251)

## 8. Fázisok

| Fázis | Tartalom | Belépési kapu | Kilépési kapu | Függ |
|---|---|---|---|---|
| **F0** Szabály és dokumentum | A terv a `main`-re kerül (VISION.md:56–57). VISION §8 bejegyzés: „Külső videóforrás: oEmbed-metaadat és ÁSZF-engedélyes letöltés kapcsolhatóan, külön folyamatban (`cfa4-fetch`), alapból kikapcsolva, kérésenkénti jóváhagyással és naplózással (CFA4-VIDEO-EXTERNAL-SOURCES-001)”. Ez a VISION.md:186 kérdést erre a területre zárja le (`ce8057bb`; 2026-12-10, `a2385623`: a kérdés a 187. sor, a bejegyzés a 188.), a SUBTITLE D3 mintájára (SUBTITLE-1.2:253). SECURITY D5 kiegészítés: a `cfa4-fetch` céljai közé felkerül az „F2-ben jóváhagyott oEmbed- és letöltési szolgáltatók, a leíró host-engedélylistájával” | A tulajdonos jóváhagyja ezt a tervet | A VISION és a SECURITY-001 módosítása egyesítve, a tulajdonos jóváhagyásával | – |
| **F1** Adatmodell | 4.1–4.3: `ExternalRecord`, v18, `v17_to_v18`, `repair_external()`; a `cfa4-external` váza a validátorral és a tiltólistával (4.5, 6.), még szolgáltató nélkül | F0 | 7. fejezet project-, format- és external-tesztjei zöldek; `cargo xtask layers` PASS | F0 |
| **F2** Jogi kapu | Szolgáltatónként ÁSZF-ellenőrzés (`tos_source`, `tos_date`, `tos_quote`, `tos_permits`), GDPR-értékelés (`author_name`, napló), licencszöveg; döntési bejegyzés (`legal_gate`); YouTube-letöltés nincs | F0 | Minden felvett leíró validátoron átment, és tulajdonosi bejegyzés tartozik hozzá. Nulla leíró is érvényes kimenet | F0 (az F1-gyel párhuzamos) |
| **F3** `cfa4-fetch` és a KDN-18-mag | 5.1–5.7: folyamat, önlezárás, host-engedélylista, három kapcsolószint, jóváhagyó ablak, napló; a speech-letöltés átköltöztetése (V-12) | F1; a `cfa4-sandbox` önlezárása használható a `fetch` profilhoz (sandbox/README.md:6: ma még egyik folyamat sem alkalmazza) | 7. fejezet fetch-, sandbox-, kapcsoló-, napló- és speech-tesztjei zöldek; a motorban nincs `ureq`; threat-model P6 lezárva (threat-model.md:50, 57) | F1, SECURITY-001 B-fázisai (CFA4-SECURITY-001.md:125, D8; `ce8057bb`; 2026-12-10, `a2385623`: 134. sor) |
| **F4** S0 Qt6-import | Importpanel: SRT/VTT/átirat-JSON/oEmbed-JSON fájlból, `ExternalRecord` `UserFile`-lal; a forrás látszik a Project panel metaadatában | F1 | Qt6 valódi motoros teszt; hálózat nélkül teljes | F1 (az F2-től és F3-tól független, V-8) |
| **F5** S1 és engedélyes letöltés | Az F2 leírói élesben, mindhárom kapcsolóval és jóváhagyással; letöltés a KDN-18-on át, hash-ellenőrzéssel, helyi importtal | F2 legalább egy leíróval; F3; F4 | 10. fejezet AC-1–AC-16 PASS; kézi futás valódi szolgáltatással | F2, F3, F4 |
| **F6** `mi.external_ref` | 4.7 DDL, újraépítés, keresés | A DATA-PG PG-4 kész (DATA-PG terv:442) | mi-tesztek zöldek; újraépítés bizonyítva | PG-4, F1 |

## 9. Kockázatok

| Kockázat | Kezelés |
|---|---|
| Az S1 kiküldi a videó URL-jét és az IP-címet (R2) | A jóváhagyó ablak megmutatja (5.3); kérésenkénti engedély; napló |
| Az ÁSZF megváltozik a leíró rögzítése után | `tos_date` és 365 napos elévülés; újraellenőrzés az F2-ben (4.5) |
| Engedélyezett hostról nem engedélyezettre irányít át | Minden ugrás hostellenőrzése; legfeljebb 3 ugrás (5.2) |
| Rosszindulatú válasz (XSS, túlméret, JSON-bomba) | A `html` eldobva; 1 MiB; a parser a `cfa4-fetch`-ben; a motorban `repair()` |
| UI-automatizálás kattint a jóváhagyó ablakra | A vezérlőcsatorna csak 127.0.0.1-en hallgat, tokenhez kötött, és a felhasználó indítja (control-protocol.md:4–19; agents.md:156–160). A híd MCP `ui_click` / `ui.key` eszközei ugyanezt a tokent használják (agents.md:15, 85–88). A napló minden jóváhagyást rögzít. Maradék kockázat: a token birtokosa a GUI-t is vezérli |
| Megtelő pipe vagy elakadó csatorna | A stdout-ot saját szál olvassa folyamatosan, a kimenet korlátos (5.1, 4. pont), és erre teszt is van (7. fejezet) |
| A sandbox még egyik folyamatra sincs alkalmazva | Az F3 belépési kapuja; D4: lezárás nélkül a `cfa4-fetch` nem indul |
| A céges proxy nem használható | Szándékos (6. fejezet, 4. pont); a „nem elérhető” állapotot a GUI kiírja |
| Szerzői jog a letöltött és importált tartalomra | `licence` és `tos` a rekordban; licenc nélkül a felhasználónak kell döntenie (licensing.md:12–13) |
| Személyes adat a metaadatban (`author_name`) | Csak helyben; nem kerül a PG-be (4.7); a kommentek kizárva |
| A KDN-18-at a KDENLIVE P2 prioritással tervezi (KDENLIVE:288); ma nincs kódja | A KDN-18-magot ennek a tervnek az F3-a készíti el; a további KDN-18-szolgáltatók (Hugging Face, Freesound, Pixabay) erre épülnek |
| Az ADR-0011 státusza még „javasolt” (ADR-0011:3–5), pedig a CFA4-DCPOMATIC-001 szerint az 1. fázis PR-jének kellett volna hozzáigazítania (CFA4-DCPOMATIC-001:6 és 65) | A folyamatminta tulajdonosi jóváhagyása a CFA4-DCPOMATIC-001-ből jön (4. és 42. sor), és a minta megvalósítva is van (process.rs). Ez a terv az ADR-0011-et csak leíró forrásként használja |

## 10. Elfogadási kritériumok

- **AC-1** Alapállapotban egyik `external.*` parancs sem nyit hálózati kapcsolatot, nem indít folyamatot és nem nyit ablakot.
- **AC-2** A motor folyamatában nincs hálózati kód. Az `ureq` csak a `cfa4-fetch` függősége.
- **AC-3** A `cfa4-fetch` önlezárás nélkül nem kapcsolódik. Lezárt állapotban csak 443-ra és DNS-re kapcsolódik, és csak a célt írja.
- **AC-4** A `cfa4-fetch` minden kapcsolódás és átirányítás előtt kikényszeríti a host-engedélylistát. A privát és loopback cím tiltott.
- **AC-5** Minden kérés előtt jóváhagyó ablak jelenik meg az 5.3 minden mezőjével. Headless MCP/CLI-ből a jóváhagyás nem lehetséges. Hídból a kérés csak akkor fut le, ha az asztali ablakban jóváhagyják.
- **AC-6** Minden kérésről pontosan egy naplósor keletkezik, választörzs és titok nélkül.
- **AC-7** A leíró validátora minden 4.5-elutasítást kikényszerít. A v1.0 nem szállít F2-döntés nélküli leírót.
- **AC-8** Letöltés csak `download` ∈ `tos_permits`, bekapcsolt `external.download.enabled` és két jóváhagyott kérés után történik. YouTube-letöltés nincs.
- **AC-9** A motor csak újrahash-elt, egyező helyi fájlt importál. URL nem jut a médiaháttérhez.
- **AC-10** `.fcproj` v18: a v17 betöltődik (a fixture: az utolsó `external` nélküli séma, DP-8); egy régebbi build a v18-at verzióhibával utasítja el; a `repair_external()` minden határa teszttel igazolt.
- **AC-11** Az S0 hálózat és PG nélkül teljesen működik.
- **AC-12** A `html` és a nem https URL soha nem tárolódik.
- **AC-13** A 6. fejezet hét kategóriájára nincs kód, parancs vagy leíró, és a kikényszerítésük teszttel igazolt.
- **AC-14** A speech modellletöltése a `cfa4-fetch`-en át megy, a SHA-ellenőrzés megmarad.
- **AC-15** A `mi.external_ref` a PG-4 után a `.fcproj`-ból újraépíthető, és nincs benne sémák közötti FK.
- **AC-16** `cargo fmt`, `clippy -D warnings`, `test`, `xtask layers`, `cargo deny` PASS. A Qt6 valódi motoros tesztjei PASS.

## 11. Döntésnapló (István, 2026-11-15)

| V | Döntés |
|---|---|
| V-1 | A donort nem vesszük át, csak jelzésként használjuk. |
| V-2 | Harmadik féltől származó scraperek teljesen kizárva. |
| V-3 | Saját fizetős kulcs most nem. |
| V-4 | A hivatalos kulcsos API-k elhalasztva, csak külön ADR-rel jöhetnek vissza. |
| V-5 | Az S1 oEmbed a `cfa4-fetch`-en át fut, alapból kikapcsolva, a VISION §8 és a SECURITY D5 módosításával; minden kérés előtt jóváhagyó ablak és naplózás. |
| V-6 | Az igazságforrás a `.fcproj` v18: külön `external` mező, `v17_to_v18` migráció. |
| V-7 | A `mi.external_ref` származtatott tábla a mi sémában, csak a PG-4 után. |
| V-8 | Az S0 a PG-től függetlenül indulhat. |
| V-9 | Videóletöltés URL-ről csak ott, ahol a platform ÁSZF-je kifejezetten engedi. Szolgáltatónkénti adatfájlban az ÁSZF-forrással és dátummal; ellenőrzés az F2 jogi kapuban; csak a `cfa4-fetch`-en és a KDN-18-on át; alapból kikapcsolva; jóváhagyó ablakkal (forrás, méret, licenc); hash-ellenőrzéssel; soha nem automatikusan (FFMPEG-R1:109, 181). A motor csak a helyi fájlt kapja meg. ÁSZF-engedély nélkül (pl. YouTube) nincs letöltés. |
| V-10 | A hét tiltott kategória bekerül a tervbe: vízjel-eltávolítás, nézettség-generálás, cookie-alapú hozzáférés, residential proxy, email- és telefonszám-gyűjtés, felnőtt tartalom, kommentek tömeges gyűjtése. |
| V-11 | A közös letöltő a KDN-18-ra épül, szolgáltatóleíró adatfájllal. |
| V-12 | A speech `ureq`-letöltés átköltözése a `cfa4-fetch`-be az S1 előfeltétele. |
| V-13 | A `cfa4-fetch` programszinten kikényszerített host-engedélylistát kap. |
| V-14 | A project-files.md csúszása (v13 a v16 helyett) külön dokumentációs javítás; a terv csak említi. |

## 12. Nyitott pontok (tények, nem döntések)

- **[nyitott]** A CFA4-MEDIA-INTELLIGENCE-001 FINAL 2.0 szövege nincs a tárolókban (AI-MODEL-TRAINING-001.md:22).
- **[nyitott]** Mely platformok ÁSZF-je engedi kifejezetten az oEmbed-lekérést vagy a letöltést. Ez az F2 kimenete.
- **[nyitott]** A Hugging Face letöltési átirányításainak pontos hostjai. Az F3 állapítja meg (5.2).
- **[nyitott]** Van-e a `.fcproj`-nak stabil projektazonosítója a `mi.project_link`-hez (DATA-PG terv:241).
- **Lezárva (2026-11-15):** a CFA4-DCPOMATIC-001-FINAL-1.0 terv (134 sor) és a hozzá kapcsolódó, folyamatot, sandboxot, hálózatot vagy letöltést érintő dokumentumok teljesen elolvasva (13. fejezet). Ütközés nincs. A minta átvéve (5.1), az eltérések indokkal szerepelnek (5.1, 3., 4., 7. és 8. pont).
- **Lezárva (2026-11-15, későbbi olvasás):** a korábban csak részben olvasott négy fájl teljesen elolvasva a `ce8057bb` `main`-en, változtatás nélkül: `crates/dcpomatic/src/lib.rs` (285 sor), `crates/dcpomatic/src/request.rs` (416 sor), `crates/dcpomatic/tests/real_dcpomatic.rs` (66 sor), `docs/agents.md` (383 sor, nemcsak a 7. szakasz). A 5.1, 5.3, 5.4, 7., 9. és 13. fejezet ennek megfelelően pontosítva. Ütközés nincs.
- **[nyitott]** A donor „production-ready” állítása (donor README.md:92, vö. 160) nem ellenőrizhető. A terv nem használja.

## 13. Forrásjegyzék

**Tárak:**
- CFA4 `origin/main` `ce8057bb53fdee862a91633608af58d97a5a71c4` (a `git fetch` után változatlan)
- CFA4-AI_modules `fc8b7335033e3717e1793b9e3537ee19704b6e6c`
- donor `25f6cb311249d133bbd4dca99568aac457349317`
- DATA-PG-001 terv: #1386, head `553cfbd` (NYITOTT, 643 sor)

**CFA4 @`ce8057bb`:**
- VISION.md:37–39, 47–49, 56–57, 154, 184, 186
- Ugyanezek a témák a `main` `a2385623` állapotán (2026-12-10, D-12): VISION.md publikálás 185, felhős kérdés 187, külső videóforrás 188, modell-letöltés mondata 155; a 37–39, 47–49 és 56–57 sor továbbra is a hivatkozott szöveg. CFA4-SECURITY-001.md: a letöltő sor 83, D4 130, D5 131, D8 134. A `ce8057bb` sorszámok (82, 120–122, 125) a forráslista következő sorában maradnak, mert arra a commitra vonatkoznak. A #1387, #2088, #2089 és #2143 a régi tároló számai: [előzmények](CFA4-VIDEO-EXTERNAL-SOURCES-001-ELOZMENY.md) 4. fejezete.
- docs/adr/ADR-F8-QT6-RUST-ENGINE-2026-10-23.md:17–19, 36, 90
- docs/adr/ADR-0011-dcpomatic-external-mastering.md:3–5, 37–43, 44–45, 79–80
- docs/plans/CFA4-SECURITY-001.md:82, 120–122, 125
- docs/security/threat-model.md:50, 57
- crates/sandbox/README.md:6, 14–15, 22–31
- crates/sandbox/src/profile.rs:21–22, 123–125, 234–238
- crates/sandbox/src/tests.rs:49–54
- crates/speech/src/models.rs:3–6, 248, 264–312, 315–328, 340
- crates/project/src/lib.rs:50–62, 304–320, 1277–1317
- crates/project/src/studio.rs:13, 18–36, 236–275
- crates/project/src/transcript.rs:68–76
- crates/format/src/lib.rs:64–70, 401–403, 410–412
- docs/project-files.md:55, 57–73, 226–231
- docs/captions.md:24–25, 65
- docs/transcripts.md:26
- docs/licensing.md:12–13, 15–20, 102, 108–111, 113–132
- docs/plans/CFA4-FILE-SERVICES-001-1.0.md:27, 60–67, 116
- docs/plans/CFA4-AI-MODEL-TRAINING-001.md:22, 196, 334, 388–389
- docs/plans/SUBTITLE-STUDIO-PLAN-001-FINAL-1.2.md:220–222, 253
- docs/plans/CFA4-KDENLIVE-PLAN-001-FINAL-1.0.md:129, 288, 324–326, 585, 631
- docs/plans/CFA4-LIVE-STUDIO-001.md:104–106
- docs/plans/CFA4-CINECERT-001-v2.3.md:189, 298, 303, 311, 316
- docs/credits-plan.md:330–331
- docs/plans/CFA4-TITLE-CREDITS-001-1.0-CFA4-ILLESZTES.md:246, 275, 292
- docs/plans/CFA4-FFMPEG-BACKEND-R1.md:109, 181, 250–251
- docs/control-protocol.md:4–19, 21, 65, 200
- docs/qt-gui.md:64–70, 77, 187
- xtask/src/main.rs:97–143
- apps/cfa4/src/appearance.rs:16–18
- docs/plans/CFA4-DCPOMATIC-001-FINAL-1.0.md:4, 6, 42, 49, 65, 71–78, 130 (teljesen olvasva, 134 sor)
- crates/dcpomatic/src/process.rs:1–3, 23–26, 28–68, 70–84, 99–132, 168–173 (teljesen olvasva, 236 sor)
- crates/dcpomatic/src/lib.rs:9, 41–50, 85–87, 170, 173–197, 199–204, 216–221, 225–241 (teljesen olvasva, 285 sor)
- crates/dcpomatic/src/request.rs:382–383 (teljesen olvasva, 416 sor)
- crates/dcpomatic/tests/real_dcpomatic.rs:38, 51–58 (teljesen olvasva, 66 sor)
- docs/agents.md:10–19, 85–88, 104–107, 119–139, 156–160, 360–372, 373–383 (teljesen olvasva, 383 sor)
- crates/dcpomatic/README.md:44–56, 60–63 (teljesen olvasva, 65 sor)
- crates/dcp-inspect/README.md:51–61, 108–116 (teljesen olvasva, 135 sor)
- docs/audit/DCPOM-01-DCPOMATIC-SURVEY-2026-11-13.md:99, 110 (teljesen olvasva, 121 sor)
- docs/development/dcpomatic.md:10–15 (teljesen olvasva, 66 sor)
- docs/plans/DCP-VALIDATION-2026-10-27.md:53, 443–457, 477–482, 526–532 (teljesen olvasva, 715 sor)
- docs/audit/DCP-00-CAPABILITY-AUDIT-2026-10-27.md:138–139 (teljesen olvasva, 272 sor; a fixture-ök rögzített commit és SHA-256 szerint töltődnek le, ez fejlesztői, nem termékbeli letöltés)

**AI_modules @`fc8b7335`:** docs ADR-0008:117–119, 331–332.

**DATA-PG terv (#1386 @`553cfbd`):** 48, 61, 78–79, 185, 232, 240–243, 264–272, 386, 400, 435, 442, 561.

**Donor @`25f6cb31`:**
- settings/APIFY_ACTORS.md:29076–30361 (a VIDEOS szakasz teljesen bejárva, 979 tétel). A többi kategóriát nem néztem át, mert a terv csak videós forrásokról szól.
- fetch_apify_actors.js:11
- README.md:92, 160, 167, 170

**Külső források (olvasva 2026-11-15):**
- oEmbed-specifikáció: https://oembed.com/ (§2.1, §2.3.1, §2.3.4, §3)
- YouTube Terms of Service: https://www.youtube.com/static?template=terms (hatályos 2023-12-15)

## 14. D-10 összevont eltérési táblázat (FINAL-1.1)

> **Beépítési megjegyzés (2026-12-21, R1.14b):** a 30. kötegben visszavont (`afa90aadd`) #878 tartalma István 2026-12-21 08:22 CET jóváhagyása („Fejezetként a meglévő tervfájlba (CI zöld, R1.14b-kompatibilis) — javasolt”) alapján, külön új `docs/plans/*.md` fájl nélkül, e fejezetként került be. Referenciafájl SHA-256: `a3def59c7f5b9b73bfc0c63a0979df0ce623bd5a74aac7f45e4f339f82d0cc2a`.

Állapot: JÓVÁHAGYVA – végleges (FINAL-1.1), Horváth István, 2026-12-13 20:47 (Europe/Budapest): az összevont táblázat, a DP-11–DP-21 (20:38–20:44) és az ellentmondások feloldása elfogadva; a DP-1–DP-10 a 16:11-es FINAL-1.0 szerint érvényes. Engedélyezve: két docs-PR (A: DP-8+DP-16+DP-17; B: DP-21) és két komment (DP-19, DP-20). Kódfejlesztésre nem ad felhatalmazást (#34 zár).
Készült: 2026-12-13 20:26 CET (Europe/Budapest, CET = UTC+1), csak olvasási audit; a bot csak javasol. István 2026-12-13 20:38–20:44-es döntései átvezetve ugyanebben a fájlban (csak ez a fájl módosult; a DP-1–DP-10 a 16:11-es jóváhagyás szerint érvényes, szövege változatlan).
Ellenőrzési alap (egységes): `main` = `05dcbbbca19241658e522b4ca2f616bafbd4bc97` (Merge pull request #839, köteg 28, 2026-12-13 17:43:35 CET). A FINAL-1.0 alapja `5d1e9936b5fb8f45af08aed0d2e0ce50ecfd52e0` (Merge pull request #745, 2026-12-13 11:25:18 CET) volt.
Tároló: https://github.com/ubuntuokos/CFA4-editor
Bemenetek (módosítatlanul): `/workspace/cfa4-ext-sources-d10-f3-elteresi-tablazat-FINAL-1.0.md` (a „FINAL”; István 2026-12-13 16:11-kor jóváhagyta, DP-1–DP-10) és `/workspace/cfa4-ext-sources-D10-elteresek-2026-12-13.md` (az „új audit”).
Hatókör: az 5. fejezet (F3), az F4 és a kapcsolódó folyamati és biztonsági ellenőrzések. A D-9 (#37 ↔ 8. fejezet) **nincs** benne.
Repóba nem írtam: nem pusholtam, nem kommenteltem, nem nyitottam issue-t vagy PR-t, CI-t nem indítottam. A #34 zár nyitva; ez a fájl kódfejlesztésre nem ad felhatalmazást.

### 0. Összevonási szabályok és áttekintés

1. **Egy táblázat, egy sorszámozás** (3. szakasz, 1–100). A „Forrás és eredeti besorolás” oszlop megmondja, melyik forrásból jön a sor: „FINAL <sorszám>” (pl. FINAL 5.1/3), „új #<sorszám>” (az új audit saját sorszáma), vagy a kettő „↔”-vel. A két forrás átfedő sora egy sorrá olvadt; a „Mi van a `main`-en” oszlop a FINAL szövegét és az új audit kiegészítését (*Új audit (05dcbbb)*) is hozza.
2. **Sorfelosztás.** Ahol a FINAL egy sora két, eltérő állapotú részt fog össze (5.1/6, 5.1/8, 5.1/9, 5.2/1, 5.7/3, 5.7/4), a sor két részsorra bomlik, hogy mindegyiknek egyetlen besorolása legyen. A részsor a forrás oszlopban „(rész: …)” jelölést kap.
3. **Besorolás.** Az új audit öt osztályát használom (egyezik / eltér–elfogadható pontosítás / eltér–javítandó / tervhiány / [nyitott]); a FINAL állapotait így képeztem le: „Egyezik” → egyezik; „Eltérés” → javítandó vagy elfogadható pontosítás aszerint, hogyan döntött róla a DP (pl. a DP-1 a tervet igazítja a stderr-hez, a 64 KiB/1 MiB határhoz → elfogadható; a `env_clear`, a csoport, a SIGINT→SIGKILL és a privát könyvtár kódolását írja elő → javítandó); „Még hiányzik”, „Részben” és a F5-re halasztott eltérés (DP-6) → **még nem megvalósított**; „Blokkolt” → **blokkolt (D-5)**. Ahol a két forrás besorolása eltért, a sort az összevonáskor **[ellentmondás] (besorolás)** jelölés jelezte; István 2026-12-13 20:38-as döntése ezeket feloldotta (4. szakasz), a jelölés megszűnt. Az eredeti besorolás mindig látszik.
4. **Sorhivatkozások.** A `fájl:sor` hivatkozások a `05dcbbb`-re vonatkoznak. Ahol a FINAL hivatkozása az `5d1e993`-on más sor volt, az új szám mellett zárójelben ott a régi („régi, 5d1e993: …”).
5. A két forrás eltéréseit az összevonás [ellentmondás]-ként jelölte; István 2026-12-13 20:38-kor feloldotta mind a hetet, a feloldást a 4. szakasz írja le egy-egy mondatban.
6. **Duplán szereplő hibák:** néhány hiba két sorban szerepel, mert a terv két helyen írja elő: az új #2 az 5.1/1b és az 5.4/1 sorban, az új #11 az 5.1/5b és az AC-3 sorban, az új #45 a „SCHEMA_VERSION” és az AC-10 sorban, az új #46 a típusok és a LAYERS sorban, az új #50 az 5.6/1 és az 5.6/2 sorban. Ezért a javítandó sorok száma (11) eggyel több, mint az új audit 10 javítandó sora (az #11 kétszer szerepel).

#### Sorok száma besorolásonként (100 sor)

| Besorolás | Sorok száma |
|---|---|
| egyezik | 46 |
| eltér–elfogadható pontosítás | 9 |
| eltér–javítandó | 11 |
| tervhiány | 4 |
| [nyitott] | 1 |
| még nem megvalósított | 25 |
| még nem megvalósított (DP-10) | 1 |
| blokkolt (D-5) | 3 |
| **Összesen** | **100** |

A 100 sor: 80 FINAL-sor (62 az 5. fejezetből és a 3.8 szakaszból, 18 a 7. fejezet teszt-/AC-soraiból) 6 felosztással 86 sorrá bontva, és 14 csak az új auditban szereplő sor (F4 #34–#43 és #26, #48, #49, #51). Az új audit mind az 51 sora szerepel (lásd a forrás oszlopot).

#### A legfontosabb megállapítások

1. A kód az 5.2 (hostlista, SSRF, átirányítás, TLS, UA), az 5.4 (három szintű kapcsoló), az 5.5 (oEmbed/HEAD korlátok) és az 5.7 (napló) pontjaival egyezik, helyenként szigorúbb.
2. Eltér a terv az 5.1 folyamatmodelljében (`env_clear`, folyamatcsoport, SIGINT→SIGKILL, privát HOME/TMPDIR, proxy, `--unprotected`, oEmbed-sorhatár) – DP-1, DP-2, DP-5 –, és az F4-ben (Project panel, valódi motoros Qt-teszt, menüút) – DP-11–DP-13.
3. A terv nem szól a kapcsolók és a napló ügynöki elérhetőségéről, a napló szigorításairól és az F4 bemeneti korlátairól – DP-14–DP-17.
4. Folyamati: az F3.3 (#441) és az F3.4 (#650) a D-10 (2026-12-10 21:36) után, a táblázat nélkül olvadt be; a #650 a D-10 után indult és nyílt. István szó szerinti jóváhagyása egyik PR/issue-ban sincs. A DP-9 utólag tudomásul vette; a #34 átadási sora hiányzik (DP-19–DP-21).
5. Blokkolt a Secret Broker és a belépés (D-5); a Secret Broker és a `cfa4-account` kód nincs.

---

### 1. Források és ellenőrzési alap

#### 1.1 Egységes alap és a SHA-váltás
- **Végleges alap:** `main` = `05dcbbbca19241658e522b4ca2f616bafbd4bc97` (Merge #839, köteg 28, 2026-12-13 17:43:35 CET). Frissítés: `git fetch origin main`, majd `git ls-remote origin refs/heads/main` 2026-12-13 20:26 CET-kor: ugyanez az SHA.
- **A FINAL alapja:** `5d1e9936b5fb8f45af08aed0d2e0ce50ecfd52e0` (Merge #745, 2026-12-13 11:25:18 CET). A két SHA között a hivatkozott fájlok közül csak ezek változtak: `crates/engine/src/commands.rs` (+1 sor a 4146. sorban: az `external.import` 4147 → **4148**), `xtask/src/main.rs` (új `LAYERS` sorok: `("external", 2)` 186 → **189**, `("fetch-client", 3)` 208 → **212**, `("fetch", 6)` 222 → **226**, `SAME_LAYER` account-client → fetch-client 235 → **239**), `docs/control-protocol.md` (csak a 143. sor), `python/cfa4_qt/main_window.py` (a FINAL nem hivatkozik rá), `crates/account-client/src/lib.rs` (+2 sor a 277. sorban, `pub mod pkce;`; az előtte lévő hivatkozások nem tolódtak). Az EXTERNAL-SOURCES tervfájlok nem változtak. Minden más hivatkozás az `5d1e993` és a `05dcbbb` szerint azonos.
- A táblázatban az új sorszám áll, mellette zárójelben a régi (régi, 5d1e993: …).

#### 1.2 Tervek (mind teljesen elolvasva)
| Fájl | Sor | Megjegyzés |
|---|---|---|
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` | 623 | fő terv (5., 6., 7., 8., 10. fejezet és a D-1–D-12 fejlécsorok) |
| `…-F2-F6-1.0.md` | 60 | F3: 4. fejezet, F4: 5. fejezet, 9. fejezet |
| `…-F1-1.0.md` | 80 | E-1–E-3, N-1, N-2 |
| `…-DONTESEK-2026-12-10.md` | 20 | D-1–D-13 (D-10: 17. sor) |
| `…-ELTERESEK-2026-12-06.md` | 29 | T-1–T-7 |
| `…-FIOK-1.0.md` | 70 | C-1–C-5, A0–A4 (D-5) |
| `…-F2-SZOLGALTATOLISTA-1.0.md` | 124 | D-7, D-8, Coub (30., 99., 100., 110. sor) |
| `…-ELOZMENY.md` | 48 | régi számok megfeleltetése |
| `AGENTS.md`, `docs/coordination.md`, `VISION.md` | – | fázis- és beolvasztási szabályok: R1.1, R1.2, R1.2a, R1.7, R1.8, R1.14a, R5.12; coordination 11–14., 102–113., 130–148. és 224–256. sor; VISION 188. sor |

#### 1.3 PR-ok (FINAL 1. szakasz és az új audit 1.2 táblázata összevonva)
A „Nyitva / Ready / Beolvadt” az új audit pontos adatai (CET); az utolsó két oszlop a FINAL megállapítása.

| PR | Szelet | Nyitva (CET) | Ready (CET) | Beolvadt (CET) | Köteg / merge commit | Gazda-issue | Head-commit(ok) | Mi került a main-re (FINAL) | Viszony a D-10-hez (FINAL) |
|---|---|---|---|---|---|---|---|---|---|
| #335 | F3.1 host-lista + SSRF | 12-07 21:51 | 12-08 00:22 | **12-08 05:23:58** | #394 (köteg 13) / `b1e574a7` | #382 (lezárva 12-11 16:01) | `25e6a968` | `crates/fetch-client/src/policy.rs` (+319), `apps/cfa4-fetch/src/main.rs` (+84/−12), `lib.rs`, `tests.rs` | a D-10 előtt, „marad” |
| #337 | A1 leíró [auth] tábla | – | – | 12-08 05:23:58 | #394 / `b1e574a7` | – | – | `crates/external/src/descriptor.rs` (+247) | a D-10 előtt (FIOK A1) |
| #319 | 5.1 módosítás (docs) | – | – | 2026-12-08 00:49 | – | – | – | főterv 5.1 a valós `locate()` szerint | a D-10 előtt; a D-2 megerősítette |
| #411 | F3.2 oEmbed + probe | 12-08 06:31 | 12-08 06:31 | **12-08 11:28:31** | #425 (köteg 17) / `ce1c7b39` | #412 (lezárva 12-11 16:01) | `bdb18a3f` | `oembed.rs` (+103), `lib.rs` (`Kind`, `query()`, `Event::OEmbed/Probe`), `main.rs` (`ask()`) | a D-10 előtt, „marad” |
| #441 | F3.3 kapcsolók + external.status | 12-08 17:35 | 12-08 17:35 | **12-12 00:06:31** | #515 (köteg 21) / `1f92c852` | #442 (lezárva 12-13 05:23) | `32d526d5`, `c408f8be`, `efad80cb` | `crates/engine/src/external_prefs.rs` (+203), `autosave.rs` (+26), `commands.rs`, doksi | **a D-10 után olvadt be** (a PR a D-10 előtt készült) |
| #650 | F3.4 napló | 12-12 19:17 | 12-12 19:17 | **12-13 05:15:25** | #660 (köteg 26) / `6122a864` | #651 (lezárva 12-13 05:22) | `cebfc2fe`, `84fa1f17`, `ce0b5a6b`, `c65c460a` | `crates/engine/src/external_log.rs` (+236), `external_log/tests.rs` (+93), `commands.rs` | **a D-10 után nyitották és olvadt be** |
| #299 | F4 S0 import | 12-07 13:00 | 12-12 19:36 | **12-13 05:15:25** | #660 (köteg 26) / `6122a864` | #318 (dcp-validate, lezárva 12-13 05:23) | `f9b6fba9`, `35d1f42b` | `external_import.rs` (+337), Qt `external_import_dialog.py` (+203) | az F4 a tervben független az F3-tól (V-8); nem F3-szelet |
| #548 | rustls 0.23.48 | – | – | 2026-12-12 03:35 | – | – | – | `apps/cfa4-fetch/src/main.rs` (+5) | karbantartás (CFA4-FETCH-RUSTLS-001) |
| #495 | A2.1 account-client | – | – | 12-12 01:08:43 | #545 (köteg 22) / `a472ad6d` | #496 (lezárva 12-13 05:23) | – | `crates/account-client`, sandbox `account` profil, xtask | FIOK A2.1 |
| #750 | A2.2 PKCE-mag (kontextus) | 12-12 22:28 | – | 12-13 17:43:38 (érvényes állapot, István 20:38; a FINAL a saját, 11:25-ös SHA-ján még „nyitott PR”-ként írta) | #839 (köteg 28) | – | `c5c5150e` | – | – |

A merge-commit SHA-k a kötegek miatt több PR-nál azonosak (#335/#337: `b1e574a7`; #299/#650: `6122a864`); a PR-számok és a beolvadási időpontok a mérvadók. **Nincs F3.5 PR** (jóváhagyó ablak, `external.fetch.run`, naplóíró hívó, Beállítások-oldal). Nyitott, ide tartozó PR: #842 (A2.3, FIOK-ág); a FINAL szerinti „más nyitott EXTERNAL-SOURCES-PR nincs” keresés (`is:open external in:title`) a #842-t nem említi.

#### 1.4 Issue-k
- **#34**: átvételi zár, NYITOTT, 2026-12-05 23:41 óta, komment nélkül. Munkamenete: `session_01NntqCLBSDAPL6NFgmmUF2n`.
- **Gazda-issue-k:** #382, #412, #442, #651, #318, #496.
- **Kötegek:** #394, #425, #515, #545, #660, #839. A leírásaikat jóváhagyás-idézet után olvastam végig.

#### 1.5 CI a PR-ok saját head-commitján (csak a legutóbbi futás)
| PR | `full-validation-gate` | Nem zöld (nem blokkoló, kivéve ahol jelölve) |
|

---

### 2. Leltár: mi van a main-en (FINAL 2. szakasz, sorhivatkozások a 05dcbbb szerint)

| Elem | Hely | Állapot |
|---|---|---|
| Letöltő program `cfa4-fetch` | `apps/cfa4-fetch/src/main.rs` (441 sor `wc -l` szerint; a FINAL 442-t írt: számolási különbség, lásd 4. szakasz, 2. pont), `Cargo.toml` (`cfa4-fetch-client`, `cfa4-sandbox`, `ureq` 3, `rustls` 0.23 `ring`, `sha2`) | létezik, `fetch` profillal önlezár (`confine()` 98–111) |
| Motor oldali kliens `cfa4-fetch-client` | `crates/fetch-client/src/{lib,policy,oembed,tests}.rs` (L3: `xtask/src/main.rs:212` (régi, 5d1e993: `208`)) | `Request`, `Kind` (`download/oEmbed/probe`), `Event`, `locate()`, `run()`, `query()`, `HostPolicy` |
| Kapcsolók | `crates/engine/src/external_prefs.rs`, `autosave.rs` | `external.network/download/providers.<id>.enabled`, `ExternalPrefs::check`, `external.status` (`commands.rs:1985`) |
| Napló | `crates/engine/src/external_log.rs` | `ExternalLog::append/read_last`, `external.log` (`commands.rs:1986`); **írást hívó kód nincs** |
| Import (S0) | `crates/engine/src/external_import.rs`, Qt `python/cfa4_qt/external_import_dialog.py` | `external.import`, `external.list` (`commands.rs:4148` (régi, 5d1e993: `4147`)) |
| Adatmodell | `crates/project/src/external.rs`, `crates/format/src/lib.rs` (`v17_to_v18` a 441. sorban), fixture `v17-minimal.fcproj` | F1 kész; `SCHEMA_VERSION` ma **21** (`lib.rs:505–506`) |
| Leíró és tiltólista | `crates/external/src/{descriptor,ban}.rs` | `validate_descriptor`, `[auth]` tábla (A1), 365 napos ÁSZF-elévülés (`TOS_VALID_DAYS`, 21. sor) |
| Account-kliens | `crates/account-client` (A2.1) | típusok és validáció; **nincs `cfa4-account` program, nincs Secret Broker** |
| Szolgáltatóleírók | – | `data/external-providers/` nincs |
| Qt jóváhagyó ablak | – | nincs (csak az import-párbeszéd) |

Más `cfa4_fetch_client::run`-hívó a GitHub kódkeresés szerint csak `crates/engine/src/security.rs:26–41` (modell- és hangletöltés, `allowed_hosts: None`, extra argumentum nélkül). Az oEmbed/probe `query()`-t (`lib.rs:438`) a motor sehol nem hívja (a `crates/` és az `apps/` alatt csak a saját tesztjei; a teljes hívási gráfot nem ellenőriztem). A `data/external-providers/` nincs; az `apps/` alatt nincs `cfa4-account`.

---

### 3. Egységes eltérési táblázat

| # | Forrás és eredeti besorolás | Terv pontja (fájl:sor) | Mit ír elő a terv | Mi van a `main`-en (`05dcbbb`; régi hivatkozás zárójelben) | PR | Besorolás | DP / javaslat |
|---|---|---|---|---|---|---|---|
| 1 | FINAL 5.1/0 [Megvalósult (módosítással)] | 5.1/0 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Minta: a CFA4-DCPOMATIC-001; a `cfa4-fetch` külön folyamat (328. sor) | külön `apps/cfa4-fetch`; a folyamatindítás saját megvalósítás a `fetch-client`-ben (`lib.rs:269–427`) | – | **eltér–elfogadható pontosítás** | DP-8 — FINAL: A terv 7. fejezeti hivatkozásait a valós kódra igazítani (DP-8). |
| 2 | FINAL 5.1/1 [Egyezik (D-2; #319)] ↔ új #1 [egyezik] | 5.1/1 keresés (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:330–332`; D-2) — FINAL: 5.1/1 | Keresés: `CFA4_FETCH` ha nem üres, különben a futó program melletti `cfa4-fetch`; PATH soha (330–332) | `lib.rs:253–261` `locate()`: `CFA4_FETCH` (`filter(!is_empty)`), különben `current_exe().parent().join("cfa4-fetch")`, `is_file()` — *Új audit (05dcbbb):* `crates/fetch-client/src/lib.rs:253–261` (`locate()`: `filter(!is_empty)`, `current_exe().parent().join("cfa4-fetch")`) | előzmény (#319, docs), F3 előtti kód | **egyezik** | – |
| 3 | FINAL 5.1/1b [Egyezik (#441)] ↔ új #2 [egyezik] | 5.1/1 elérhetőség, 5.4/1 build-szint (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:333`, `:400`) — FINAL: 5.1/1b | Hiányzó program → `external.status` „nem elérhető”, ok megadva (333. sor) | `external_prefs.rs:98–106` (`"available": false, "reason": …`) — *Új audit (05dcbbb):* `crates/engine/src/external_prefs.rs:97–106` (`available:false` + `reason`), `commands.rs:1985`, `docs/control-protocol.md:65` | #441 | **egyezik** | – |
| 4 | FINAL 5.1/1c [Egyezik] | 5.1/1c (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Nincs `MIN_VERSION` (334. sor) | `--version` van (`main.rs:52`), verziókorlát nincs | – | **egyezik** | – |
| 5 | FINAL 5.1/2 [Egyezik] | 5.1/2 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Indítás: kérésenként egy példány, argumentumtömb, shell nélkül (335. sor) | `Command::new(program).args(…).args(["--tag", tag])` (`lib.rs:277–284`, `448–455`) | – | **egyezik** | – |
| 6 | FINAL 5.1/2b [Még hiányzik] ↔ új #3 [eltér–javítandó] | 5.1/2 indítás (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:335`) — FINAL: 5.1/2b | Saját folyamatcsoport (`process_group(0)`); rövid ismétlés `ETXTBSY`-nál | **Nincs** (`lib.rs`-ben nincs `process_group`, nincs `ETXTBSY`-kezelés) — *Új audit (05dcbbb):* `crates/fetch-client/src/lib.rs:277–284` és `448–455`: `Command::new(…).args(…)`, nincs `process_group`, nincs `ETXTBSY`-kezelés | #411 (`query_with`), előzmény (`run_with`) | **eltér–javítandó** | DP-1 — FINAL: Külső kérésekre pótolni az F3.5 előtt (DP-1). A `fetch` profil „programindítás nincs”, így a csoport-leállítás kisebb kockázat, de a terv előírja. |
| 7 | FINAL 5.1/2c [Egyezik] | 5.1/2c (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Összeomlás = hiba a motornál, nem a CFA4 összeomlása | `FetchError::Failed`, külön kimeneti szál; tesztek: `run_fails_when_the_downloader_stops_without_a_result` stb. (`tests.rs:159–254`) | – | **egyezik** | – |
| 8 | FINAL 5.1/3 [Eltérés] ↔ új #4 [eltér–javítandó] | 5.1/3 környezet (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:336–337`) — FINAL: 5.1/3 | Környezet kiürítve (`env_clear`), csak `LANG/LC_ALL` (tartalék `LANG=C.UTF-8`) (336–337) | **Nincs `env_clear`**: a gyermek örökli a teljes környezetet (`lib.rs:277–284`) — *Új audit (05dcbbb):* Nincs `env_clear` sem a `run_with`-ben (`lib.rs:277–284`), sem a `query_with`-ben (`lib.rs:448–455`): a gyermek a motor teljes környezetét örökli | #411, előzmény | **eltér–javítandó** | DP-1 — FINAL: Külső kérésekre `env_clear` + `LANG/LC_ALL` (DP-1). Az `SSL_CERT_FILE/SSL_CERT_DIR` kivételről dönteni (`main.rs:101–106` használja). |
| 9 | FINAL 5.1/3b [Eltérés (a modell-letöltések miatt kialakult viselkedés)] ↔ új #5 [eltér–javítandó] | 5.1/3 proxy + 6. fejezet 4. sor (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:338`, `:445`); AC-3 (`:515`) — FINAL: 5.1/3b | A proxy-változók nem mennek át (338. sor); 6. fejezet 4. pont: „nincs proxy-beállítás, csak közvetlen kapcsolat” | **Ellentét:** a `cfa4-fetch` a proxyt a környezetből olvassa (`main.rs:76–78`, `ureq::Proxy::try_from_env`), és a proxy portját a sandboxban is engedi (`main.rs:98–100`); a README is leírja (`fetch-client/README.md:15`): proxy mellett a címellenőrzés nem lehetséges — *Új audit (05dcbbb):* `apps/cfa4-fetch/src/main.rs:76–78` (`ureq::Proxy::try_from_env()`), `:98–100` (a proxy portja a sandboxban is engedélyezve), `:209–215` (proxy mellett nincs `PublicOnly` címellenőrzés); `crates/fetch-client/README.md:15` ezt le is írja | #335 (kifejezetten így tervezte), előzmény | **eltér–javítandó** | DP-2 — FINAL: **DP-2:** külső (`allowed_hosts`-os) kérésnél a proxy tiltása; a modell-letöltés (`allowed_hosts: None`) proxyzhat tovább. A 6.4 pontot pontosítani. |
| 10 | FINAL 5.1/3c [Eltérés] ↔ új #6 [eltér–javítandó] | 5.1/3 privát könyvtár (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:339`) — FINAL: 5.1/3c | `HOME`, `TMPDIR` és munkakönyvtár: privát 0700-s könyvtár, futás után törölve (339. sor) | **Nincs**; a célkönyvtár a hívótól jön (`Request::dir`), a munkakönyvtár örökölt — *Új audit (05dcbbb):* Nincs; a gyermek örökli a munkakönyvtárat; írni csak a `Request::dir` alá tud (`main.rs:107`, Landlock) | előzmény | **eltér–javítandó** | DP-1 — FINAL: DP-1: külső kérésnél privát könyvtár, vagy a szöveg egyszerűsítése (a `fetch` profil csak a célt engedi írni). |
| 11 | FINAL 5.1/4 [Eltérés (a határ nagyobb)] ↔ új #7 [eltér–elfogadható pontosítás] | 5.1/4 kérés mérete (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:341`) — FINAL: 5.1/4 | Csatorna: pipe; a kérés egyetlen JSON-sor a stdin-en, ≤ 64 KiB, utána a motor zárja (341. sor) | A kérés JSON a stdin-en (`lib.rs:288–297`, külön szálon), a stdin a szál végén zárul; **a határ 1 MiB** (`MAX_REQUEST = 1 << 20`, `lib.rs:38`) — *Új audit (05dcbbb):* `MAX_REQUEST = 1 << 20` (1 MiB), `lib.rs:38`; `main.rs:60–65` | előzmény | **eltér–elfogadható pontosítás** | DP-1 — FINAL: A modell-letöltés kérése hosszú lehet (≤ 256 fájl); külső kérésnél a 64 KiB tartható. Terv igazítása vagy külön korlát külső kérésre (DP-1). |
| 12 | FINAL 5.1/4b [Eltérés (típus és határ)] ↔ új #9 [eltér–javítandó] | 5.1/4 válasz, sorhatár (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:342`) — FINAL: 5.1/4b | A válasz a stdout-on; záró `FetchResult` ≤ 1 MiB; a motor saját szálon olvas (342. sor) | Saját olvasószál, `sync_channel` 64 (`lib.rs:304–332`); **egy eseménysor legfeljebb 64 KiB** (`MAX_LINE`, `lib.rs:41`); nincs `FetchResult` típus, az események: `Progress/Checking/OEmbed/Probe/Done/Error` — *Új audit (05dcbbb):* Egy eseménysor legfeljebb 64 KiB (`MAX_LINE`, `lib.rs:41`), de a normalizált oEmbed legfeljebb 13 mező × 10 000 karakter (`oembed.rs:13–36`) → hosszú, de érvényes válasz „over-long line” hibával bukik (fail-closed) | #411 | **eltér–javítandó** — *Feloldva (István, 20:38):* a 13 mező × 10 000 karakteres leírás marad. | DP-1 — FINAL: A normalizált oEmbed-mezők mezőnként legfeljebb 10 000 karakter (`oembed.rs:36`), 6 szövegmezővel többbájtos karakterekkel meghaladhatják a 64 KiB-ot; ekkor hiba lesz (fail-closed). Biztonsági baj nincs, de a 64 KiB és az 1 MiB között választani kell (DP-1). |
| 13 | FINAL 5.1/4c [Eltérés] ↔ új #8 [eltér–elfogadható pontosítás] | 5.1/4 stderr (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:343`) — FINAL: 5.1/4c | stderr: az utolsó 4 KiB hibaüzenetnek (343. sor) | `.stderr(Stdio::null())` (`lib.rs:282`, `453`): a stderr eldobva; a hiba az `Event::Error`-ban jön — *Új audit (05dcbbb):* `.stderr(Stdio::null())`, `lib.rs:282` és `453`; a hiba `Event::Error`-ként jön a stdout-on | #411, előzmény | **eltér–elfogadható pontosítás** | DP-1 — FINAL: A diagnosztika a JSONL-naplóba megy (5.7); a stderr-pontot törölni vagy pótolni (DP-1). |
| 14 | FINAL 5.1/5 [Egyezik (az F3 belépési kapuja teljesül)] ↔ új #10 [egyezik] | 5.1/5 önlezárás (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:344`) — FINAL: 5.1/5 | Önlezárás az első lépésben: `fetch` profil; csak a cél írható, kifelé 443 és DNS, programindítás nincs; ha nem sikerül, a program kilép (344. sor) | `main.rs:79–81` `confine()` a hálózat előtt; hiba → exit 3, „nothing was downloaded” (`main.rs:110`); profil: `crates/sandbox/src/profile.rs:269–290`, `crates/sandbox/README.md:30` — *Új audit (05dcbbb):* `main.rs:79–81`, `98–111` (exit 3); `crates/sandbox/src/profile.rs:269–274` | előzmény | **egyezik** | – |
| 15 | FINAL 5.1/5b [Eltérés (a D4 keretein belül, de a tervvel nem egyeztetett)] ↔ új #11 [eltér–javítandó] | 5.1/5 + AC-3 `--unprotected` (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:344`, `:515`) — FINAL: 5.1/5b | AC-3: önlezárás nélkül nem kapcsolódik | **`--unprotected` kapcsoló létezik** (`main.rs:47`, `109`): „a felhasználó kifejezett opt-inje” (SECURITY-001 D4 szerint); a `run()` és `query()` `extra_args`-t enged — *Új audit (05dcbbb):* `main.rs:47`, `109`: `--unprotected` kapcsoló; a `query()` (`lib.rs:438–442`) és a `run()` (`lib.rs:269`) `extra_args`-t enged, így a külső kérés is megkaphatja | #411 (`query` `extra_args`), előzmény | **eltér–javítandó** | DP-5 — FINAL: **DP-5:** külső kérésnél a `--unprotected` ne legyen átadható; a tervbe: a kapcsoló csak a modell-letöltésre él. |
| 16 | FINAL 5.1/5c [Egyezik] | 5.1/5c (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Eltérés a DCP-o-matictól: kernelszintű profil + programszintű hostlista (345. sor) | Mindkettő megvan (`confine()` + `HostPolicy`) | – | **egyezik** | – |
| 17 | FINAL 5.1/6 (rész: indulás előtti ellenőrzés) [Megvalósult (módosítással)] ↔ új #12 [egyezik] | 5.1/6 ellenőrzés indulás előtt (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:346`) — FINAL: 5.1/6 | Hibás kérésre nem indul folyamat | `Request::validate()` a kliensben `run()`/`query()` előtt (`lib.rs:196–245`, `274`, `446`) és a programban (`main.rs:70`); a leíró- és kapcsolóellenőrzés nincs bekötve (`ExternalPrefs::check` van, hívó nincs) — *Új audit (05dcbbb):* `Request::validate()` a kliensben (`lib.rs:196–245`, hívás: `274`, `446`) és a programban (`main.rs:70–72`) | #335, #411 | **egyezik** | – |
| 18 | FINAL 5.1/6 (rész: leíró- és kapcsolóellenőrzés a kérés előtt) [Még hiányzik] | 5.1/6 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:346`) | A leíró és a kapcsolók ellenőrzése is indulás előtt történik | `ExternalPrefs::check` van, hívó nincs (a #441 csak építőelem); leíró nincs (F2) | – | **még nem megvalósított** | F3.5/F5 — FINAL: F3.5/F5. |
| 19 | FINAL 5.1/7 [Eltérés] ↔ új #13 [eltér–javítandó] | 5.1/7 megszakítás (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:347`) — FINAL: 5.1/7 | Megszakítás: SIGINT a csoportnak, 5 s után SIGKILL (347. sor) | **Azonnali `child.kill()` (SIGKILL)** a gyermekre, csoport nélkül: `lib.rs:293`, `299`, `336`, `370`, `390`, `404`, `457`, `533` (a FINAL által idézett `lib.rs:521` a `stop()`-hívás, nem közvetlen `kill()`) | #411, előzmény | **eltér–javítandó** — *Feloldva (István, 20:38):* a 8 helyes lista marad; az 521. sor `stop()`-hívás. | DP-1 — FINAL: DP-1: SIGINT → 5 s → SIGKILL a csoportra, vagy a terv egyszerűsítése. |
| 20 | FINAL 5.1/7b [Megvalósult (módosítással): egyedi `tag`-es `.part`-név, amit a terv nem ír] | 5.1/7b (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | A `.part` törlése megszakításkor, időtúllépéskor, hibánál és SIGKILL-nél (349. sor) | `remove_parts()` csak a bejelentett `<név>.<tag>.part` fájlokat törli (`lib.rs:542–569`); a program a saját `.part`-ját hibánál törli (`main.rs:316–329`); teszt: `cancelling_removes_only_announced_partial_files` (`tests.rs:134`) | – | **eltér–elfogadható pontosítás** | DP-8 — FINAL: A tervet a `.part`-névvel kiegészíteni (DP-8). |
| 21 | FINAL 5.1/8 (rész) [Eltérés: csak a letöltés] ↔ új #14 [egyezik] | 5.1/8 időtúllépés: kapcsolódás, oEmbed/HEAD (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:351–352`) — FINAL: 5.1/8 | Kapcsolódás 30 s; oEmbed/HEAD összesen 60 s | kapcsolódás 30 s ✓ (`main.rs:201`); oEmbed/HEAD 60 s ✓ (`QUERY_TIMEOUT` `lib.rs:100`; `timeout_recv_response` 60 s `main.rs:202`) — *Új audit:* `main.rs:201–202`; `QUERY_TIMEOUT` 60 s, `lib.rs:100` | #411 | **egyezik** | – |
| 22 | FINAL 5.1/8 (rész) [Eltérés: letöltés 300 s ≠ 120 s] ↔ új #15 [eltér–elfogadható pontosítás] | 5.1/8 időtúllépés: letöltés (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:353`) — FINAL: 5.1/8 | Letöltés: 120 s haladás nélkül | letöltés: **`STALL` = 300 s** (`lib.rs:49`) és 12 órás törzshatár (`BODY_TIMEOUT` `main.rs:155`) — *Új audit:* `STALL` = 300 s (`lib.rs:46–49`), `BODY_TIMEOUT` 12 óra (`main.rs:152–155`); ma csak modell-letöltés használja | előzmény | **eltér–elfogadható pontosítás** | DP-3 — FINAL: **DP-3:** a modell-letöltéshez a 300 s indokolt (`lib.rs:46–49`: 1 KB/s alatti kapcsolat); a 120 s csak külső letöltésre, paraméterezhetően; a szöveget pontosítani. |
| 23 | FINAL 5.1/9 (rész: oEmbed, probe) [Egyezik] ↔ új #16 [egyezik] | 5.1/9 kimenet (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:356–360`) — FINAL: 5.1/9 | oEmbed: normalizált mezők; probe: `Content-Length` + `Content-Type`; a nyers törzs soha nem jut a motorhoz | oEmbed: `oembed::normalize` ✓ (`oembed.rs:39–66`); probe ✓ (`main.rs:254–264`, a `content_type` 200 karakterre vágva) — *Új audit:* `main.rs:247–276` (`ask()`), `crates/fetch-client/src/oembed.rs:39–66` | #411 | **egyezik** | – |
| 24 | FINAL 5.1/9 (rész: letöltés) [Eltérés] | 5.1/9 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:356–360`) | Letöltés: a cél útja, mérete és SHA-256 a kimenetben | **letöltés: csak `Done`**, útvonal/méret/SHA nincs az eseményben; a SHA-256 előre rögzített a kérésben (a SHA-256 előre rögzített a kérésben; `lib.rs:240`) | – | **még nem megvalósított** | DP-6 — FINAL: **DP-6:** az ÁSZF-engedélyes letöltés (F5) számított SHA-256-ot és kötelező `Content-Length`-et kíván; a mostani `FileSpec` előre ismert SHA-t igényel (`lib.rs:240`). F5-höz új letöltési mód kell. |
| 25 | FINAL 5.1/10 [Még hiányzik] | 5.1/10 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:326–364`) | Motor oldal: `repair_external()` a `FetchResult`-on; újrahash; a médiaháttér csak helyi utat kap (361–364) | `repair_external` megvan (F1), az import használja (`external_import.rs:213`); a hálózati ágból **nincs bekötve** (nincs `external.fetch.*` parancs) | – | **még nem megvalósított** | F3.5/F5 — FINAL: F3.5/F5. |
| 26 | FINAL 5.2/pre [Egyezik (#335)] | 5.2/pre (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:366–376`) | A hostellenőrzést a `cfa4-fetch` maga végzi minden kapcsolódás előtt | `main.rs:225–245` `send()`: `check_url` az első címre és minden átirányításra; a kliens is hívja (`Request::validate`, `lib.rs:209–229`) | – | **egyezik** | – |
| 27 | FINAL 5.2/1 (rész) [Egyezik / módosítással] ↔ új #17 [egyezik] | 5.2/1 URL-szabály (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:370`) — FINAL: 5.2/1 | `https`, 443, nincs userinfo, a host pontosan a leíró `allowed_hosts` listájában | `policy.rs:73–102` `parse_url`: `https`, port csak 443 vagy üres, userinfo tiltott, host kisbetűs ASCII; **nem-ASCII host elutasítva** („an IDN is given in its xn-- form”, `policy.rs:6–9`); pontos egyezés (`check_url` 126–129) — *Új audit:* `crates/fetch-client/src/policy.rs:73–129` (`parse_url`, `check_url`); teszt: `policy.rs:204`, `212` | #335 | **egyezik** | – |
| 28 | FINAL 5.2/1 (rész: IDNA) [Egyezik / módosítással] ↔ új #18 [eltér–elfogadható pontosítás] | 5.2/1 IDNA (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:370`) — FINAL: 5.2/1 | A host IDNA-normalizálva | Nincs IDNA-konverzió; csak `xn--` alakot fogad, a nem-ASCII hostot elutasítja (`policy.rs:7`, `30`, `248`) — FINAL: „IDNA-konverziót a kód nem végez, csak `xn--` alakot fogad” | #335 | **eltér–elfogadható pontosítás** | DP-7 — FINAL: DP-7: a terv „IDNA-normalizálva” szövege → „a leíróban és a kérésben `xn--` alakban; nem-ASCII host elutasítva”. |
| 29 | FINAL 5.2/2 [Egyezik (a terv felett: további tartományok)] ↔ új #19 [egyezik] | 5.2/2 SSRF (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:371`) — FINAL: 5.2/2 | IP-literál tilos; a feloldott címek közül loopback/privát/link-local/CGNAT/multicast elutasítva (SSRF) | IP-literál: `domain_name()` (`policy.rs:50–70`: legalább 2 címke, az utolsó nem csupa szám és nem `0x…`; zárójel tiltott); feloldott cím: `PublicOnly` resolver (`main.rs:157–180`) + `address_allowed` (`policy.rs:141–183`: loopback, privát, link-local, CGNAT, multicast, broadcast, dokumentációs, benchmark, fenntartott; IPv4-mapped és NAT64 az IPv4 szerint); a `policy.rs` `mod tests` tesztel — *Új audit (05dcbbb):* IP-literál: `policy.rs:50–70`; feloldott cím: `PublicOnly` (`main.rs:157–180`, `211–212`) + `address_allowed` (`policy.rs:141–193`, a tervnél több tartomány, IPv4-mapped és NAT64 is); teszt: `policy.rs:262` | #335 | **egyezik** | DP-2 — FINAL: **Kivétel:** proxy mellett a cím nem ellenőrizhető (`main.rs:210–211`, README:15) → DP-2. |
| 30 | FINAL 5.2/3 [Egyezik] ↔ új #20 [egyezik] | 5.2/3 átirányítás (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:372`) — FINAL: 5.2/3 | Átirányítás legfeljebb 3, mindegyik cél ellenőrzött; engedélyezett hostról nem engedélyezettre hiba | `MAX_REDIRECTS = 3` (`policy.rs:14`); `send()` kézzel követi (`max_redirects(0)`, `main.rs:206–208`), `check_redirect`; a relatív `Location` ugyanarra a hostra; más séma/host → hiba — *Új audit (05dcbbb):* `policy.rs:14`, `133–138`; `main.rs:204–208` (`max_redirects(0)`), `225–245` (kézi követés) | #335 | **egyezik** | – |
| 31 | FINAL 5.2/4 [Egyezik (a terv `models.rs:315–320` hivatkozása elavult)] ↔ új #21 [egyezik] | 5.2/4 TLS (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:373`) — FINAL: 5.2/4 | TLS: rustls és a platform-hitelesítő | `main.rs:188–196`: `rustls` 0.23 `ring` + `RootCerts::PlatformVerifier`, `https_only(true)`; #548: 0.23.48; `Cargo.toml`: `ureq` `rustls-no-provider`, `platform-verifier` — *Új audit (05dcbbb):* `main.rs:182–198` (`RootCerts::PlatformVerifier`, `https_only(true)`) | előzmény (#548 karbantartás) | **egyezik** | DP-8 — FINAL: DP-8 (hivatkozás javítása). |
| 32 | FINAL 5.2/5 [Egyezik (kód szerint); a hálózaton küldött fejléceket nem vizsgálja teszt] ↔ új #22 [egyezik] | 5.2/5 fejlécek (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:374`) — FINAL: 5.2/5 | Fejlécek: rögzített `User-Agent: CFA4/<verzió>`; nincs cookie-tár, `Authorization`, `Referer`, egyéni fejléc | `USER_AGENT = concat!("CFA4/", CARGO_PKG_VERSION)` (`lib.rs:94`), `main.rs:200`; az `ureq` nem tárol sütit és nem küld `Referer`-t (`main.rs:199` megjegyzése); teszt: `the_user_agent_is_fixed` (`tests.rs:362`) — *Új audit (05dcbbb):* `lib.rs:94`, `main.rs:199–200`; teszt csak a konstansra: `crates/fetch-client/src/tests.rs:362` (a hálózaton küldött fejléclistát teszt nem ellenőrzi) | #411 | **egyezik** | DP-10 — FINAL: DP-10 (tesztlefedettség): helyi szerverrel a tényleges fejléclista ellenőrzése. |
| 33 | FINAL 5.2/6 [Még hiányzik (a leíró/hostlista-rész); az átköltöztetés kész] ↔ új #23 [[nyitott]] | 5.2 vége, V-12 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:376`) — FINAL: 5.2/6 | Speech-letöltés (V-12): saját leíró `download:hf-openai-whisper` `huggingface.co` hosttal; a HF CDN-hostjai **[nyitott]**, az F3 valódi teszttel állapítja meg | A modell-letöltés a `cfa4-fetch`-en megy (`security.rs:26–41`, 2026-11-21-től), de **`allowed_hosts: None`**: csak az `https`-szabály él; leíró és hostlista nincs; a CDN-hostok nincsenek megállapítva — *Új audit (05dcbbb):* `crates/engine/src/security.rs:39`: `allowed_hosts: None`, a modell-letöltésre csak a `https://` szabály él | #335 (szándékosan kihagyta) | **még nem megvalósított (DP-10)** — *Feloldva (István, 20:38):* a HF-hostlistát a DP-10 lefedi. | DP-10 — FINAL: **DP-10:** kapjon-e a modell-letöltés `allowed_hosts`-t (HF + CDN)? Valódi hálózati teszt csak kézi, jelölt futtatás lehet. |
| 34 | FINAL 5.3 [Még hiányzik (F3.5)] | 5.3 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:378–396`) | Qt6 jóváhagyó ablak minden kérés előtt: szolgáltató, cél, pontos URL/host, mi hagyja el a gépet, méret, licenc, ÁSZF-forrás/dátum, cél; „Ezt az egy kérést engedélyezem” / „Mégse”, alap fókusz „Mégse”, nincs „mindig” | **Nincs.** A `python/` alatt csak az `external_import_dialog.py` van (S0 import, hálózat nélkül) | – | **még nem megvalósított** | F3.5 — FINAL: Az F3.5 előtt jóváhagyott terv és az 5.3 mezők leképezése (`FetchPlan` → ablak). |
| 35 | FINAL 5.3b [Még hiányzik (F3.5)] | 5.3b (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:378–396`) | Jóváhagyás csak a GUI ablakából; headless MCP/CLI-ből az `external.fetch.run` elutasítva | az `external.fetch.run` **nem létezik** | – | **még nem megvalósított** | F3.5 — FINAL: F3.5 része; teszt: headless elutasítás (7. fejezet „Jóváhagyás”). |
| 36 | FINAL 5.3c [Még hiányzik] | 5.3c (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:378–396`) | MCP-eszközjelzések (`openWorldHint`); a parancs a `command_run`-on át | nincs parancs → nincs jelzés | – | **még nem megvalósított** | F3.5 — FINAL: F3.5. |
| 37 | FINAL 5.4/1 [Egyezik (a „privát programmappa” a D-2 szerint a futó program melletti hely: a terv szövege elavult)] ↔ új #2 [egyezik] | 5.1/1 elérhetőség, 5.4/1 build-szint (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:333`, `:400`) — FINAL: 5.4/1 | Build: a `cfa4-fetch` külön bináris „a privát programmappában”; hiányában `external.status` „nem elérhető”; a `cfa4-speech` `download` feature-e megszűnik, a motorban nincs hálózati kód | külön bináris ✓ (`apps/cfa4-fetch`); `external.status` ✓ (`external_prefs.rs:98–106`); `crates/speech/Cargo.toml`: `[features] default = []`, nincs `ureq`/`download`; `crates/engine/Cargo.toml`: `cfa4-fetch-client`, `cfa4-external`, nincs `ureq`; threat-model P6 „Megoldva (2026-11-21)” (`threat-model.md:59`) — *Új audit (05dcbbb):* `crates/engine/src/external_prefs.rs:97–106` (`available:false` + `reason`), `commands.rs:1985`, `docs/control-protocol.md:65` | #441 | **egyezik** | DP-8 — FINAL: DP-8: „privát programmappa” → „a futó program melletti hely”. |
| 38 | FINAL 5.4/2 [Egyezik (#441)] ↔ új #24 [egyezik] | 5.4/2 globális kapcsolók (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:401–403`) — FINAL: 5.4/2 | Globális kapcsolók a `preferences.json`-ban: `external.network.enabled` (alap ki), `external.download.enabled` (alap ki; csak bekapcsolt hálózat mellett állítható) | `external_prefs.rs`: `Switch`, `clamp()` (a hálózat kikapcsolása a letöltést is kikapcsolja), alapérték ki; `autosave.rs` +26; `docs/project-files.md:234`; 6 új teszt (#441 leírása) — *Új audit (05dcbbb):* `external_prefs.rs:27–89` (`clamp`, `check`), `autosave.rs:454`, `498–524`; tesztek `external_prefs.rs:120–185` | #441 | **egyezik** | – |
| 39 | FINAL 5.4/3 [Egyezik (#441)] ↔ új #25 [egyezik] | 5.4/3 szolgáltatónkénti kapcsoló (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:404`) — FINAL: 5.4/3 | Szolgáltatónként `external.providers.<id>.enabled` (alap ki) | `ExternalPrefs::providers`, `provider_key()`, `valid_id` szűrés, `MAX_PROVIDERS = 256` — *Új audit (05dcbbb):* `external_prefs.rs:39–40`, `85–94`; `autosave.rs:507–520` (érvényes leíró-azonosító, legfeljebb 256) | #441 | **egyezik** | – |
| 40 | FINAL 5.4/4 [Még hiányzik (hívó: F3.5/F5)] | 5.4/4 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:398–406`) | Ha bármelyik szint ki van kapcsolva, a motor `FetchPlan`-t sem készít; nincs ablak, nincs folyamat | `ExternalPrefs::check(Need, provider)` kész építőelem (`external_prefs.rs:78–89`); `FetchPlan` és hívó **nincs** | – | **még nem megvalósított** | F3.5/F5 |
| 41 | új #26 [tervhiány] | 5.4 + R5.12 – ki kapcsolhat? (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:398–406`; `AGENTS.md:100`) | A terv nem mondja meg, ki állíthatja a kapcsolókat | A három kapcsoló a sima `prefs.set`-tel állítható (`autosave.rs:498–524`; `docs/control-protocol.md:65`), nem `human_only` (`commands.rs:59–62`): vezérlőcsatorna, MCP, CLI is bekapcsolhatja a hálózatot | #441 | **tervhiány** — *Feloldva (István, 20:38):* az F3.3/F3.4-nél a #26 tervhiány (DP-14). | DP-14 |
| 42 | FINAL 5.5/1 [Még hiányzik (F3.5)] | 5.5/1 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:408–419`) | Kérés jóváhagyásonként 1; újrapróbálás csak új jóváhagyással; nincs háttérkérés/előbetöltés | nincs motorlogika (nincs jóváhagyási folyamat); a `query()` egyetlen kérést futtat | – | **még nem megvalósított** | F3.5 |
| 43 | FINAL 5.5/2 [Még hiányzik] | 5.5/2 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:408–419`) | Egyidejű `cfa4-fetch` legfeljebb 2 (1 metaadat + 1 letöltés) | semmilyen számláló nincs a kliensben | – | **még nem megvalósított** | F3.5/F5 (DP-10) — FINAL: Motor oldali ütemező, F3.5/F5 (DP-10). |
| 44 | FINAL 5.5/3 [Még hiányzik] | 5.5/3 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:408–419`) | Ugyanarra a hostra legalább 2 s két kérés között | nincs | – | **még nem megvalósított** | F3.5/F5 (DP-10) — FINAL: Motor oldali, F3.5/F5. |
| 45 | FINAL 5.5/4 [Egyezik (#411)] ↔ új #27 [egyezik] | 5.5/4 oEmbed-korlát (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:415`) — FINAL: 5.5/4 | oEmbed-válasz ≤ 1 MiB, `Content-Type: application/json`, UTF-8 | `MAX_OEMBED = 1 << 20` (`lib.rs:97`); `main.rs:267–273`: `application/json` (vagy `application/json;…`), `take(MAX+1)`; `normalize` hibát ad 1 MiB felett (`oembed.rs:40–42`); UTF-8: `serde_json::from_slice` érvényes UTF-8-at kíván — *Új audit (05dcbbb):* `lib.rs:97`; `main.rs:266–273`; `oembed.rs:40–45`; teszt `oembed.rs:86` | #411 | **egyezik** | – |
| 46 | FINAL 5.5/5 [Egyezik (#411)] ↔ új #28 [egyezik] | 5.5/5 HEAD (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:416`) — FINAL: 5.5/5 | HEAD törzs nélkül; `Content-Length` kötelező | `main.rs:254–262`: hiányzó `Content-Length` → hiba — *Új audit (05dcbbb):* `main.rs:254–264` | #411 | **egyezik** | – |
| 47 | FINAL 5.5/6 [Eltérés (ugyanaz a határ, más forrásból)] | 5.5/6 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:408–419`) | Letöltés: `Content-Length` kötelező, a fájl legfeljebb ekkora; ha nincs fejléc, nincs letöltés | a méret a kérésben rögzített (`FileSpec::size`); a program `got > f.size` esetén megáll (`main.rs:352`); a **szerver `Content-Length`-je nincs ellenőrizve** | – | **még nem megvalósított** | DP-6 — FINAL: DP-6 (az F5 új letöltési módjának része). |
| 48 | FINAL 5.5/7 [Egyezik] | 5.5/7 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:408–419`) | Átirányítás legfeljebb 3 | ✓ (5.2/3) | – | **egyezik** | – |
| 49 | FINAL 5.5/8 [Egyezik (D-4 szerint módosítva)] ↔ új #47 [egyezik] | 4.5 leíró `[auth]`, titoktilalom (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:255`, `:259`; D-4) — FINAL: 5.5/8 | Fizetős vagy kulcsos szolgáltatás nincs: a validátor elutasítja (4.5) | `descriptor.rs`: `AUTH_KEYS` (26. sor), titokmező-tiltás (270–282. sor); az A1 megengedi a **nem titkos** `[auth]` táblát (`AuthSection`, 87–97. sor) — *Új audit (05dcbbb):* `crates/external/src/descriptor.rs:26`, `32–42`, `177–186`, `272` | #337 (A1, kontextus) | **egyezik** | – |
| 50 | FINAL 5.6/1 [Blokkolt (D-5)] ↔ új #50 [egyezik] | 5.6 / D-5 Secret Broker (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:423–424`) — FINAL: 5.6/1 | A titokhely a **Secret Broker** (FIOK C-1); a Secret Service (zbus) nem titokhely; a leíróban statikus titok nincs | **Secret Broker kód nincs** (kódkeresés: `secret_broker` csak a `SETTINGS-MENU-001` tervben; `SecretRef` az `account-client` típusaiban és tervekben); a leíróban titok tiltott (`descriptor.rs`) — *Új audit (05dcbbb):* Nincs `cfa4-account` program (`apps/`: `cfa4`, `cfa4-cli`, `cfa4-fetch`, `cfa4-studio-host`, `cfa4-system-helper`); Secret Broker kód nincs; az `account-client` csak típus és validáció (`crates/account-client/src/lib.rs:2–8`, `126` `NoSecretStore`); az A2.2 (#750, PKCE-mag) 2026-12-13 17:43-kor beolvadt, hálózat és titoktár nélkül | #495, #750 (kontextus) | **blokkolt (D-5)** | FINAL: Nincs teendő az F3-ban; az ACCOUNT-001 szerint az A2.4 csak trait + hamis tár. |
| 51 | FINAL 5.6/2 [Blokkolt (D-5); a nem hitelesített út kód szerint nem függ tőle] ↔ új #50 [egyezik] | 5.6 / D-5 Secret Broker (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:423–424`) — FINAL: 5.6/2 | A belépés a Brokerig blokkolt; nincs tartalék titoktár; a nem hitelesített lekérések működnek | nincs `cfa4-account` program (`apps/` alatt nincs); az A2.1 (#495) csak típusok + validáció + `account` sandbox-profil; **az A2.2 (#750) nyitott PR** *(FINAL a saját SHA-ján; érvényes állapot: 2026-12-13 17:43-kor beolvadt, lásd az új audit részét)* — *Új audit (05dcbbb):* Nincs `cfa4-account` program (`apps/`: `cfa4`, `cfa4-cli`, `cfa4-fetch`, `cfa4-studio-host`, `cfa4-system-helper`); Secret Broker kód nincs; az `account-client` csak típus és validáció (`crates/account-client/src/lib.rs:2–8`, `126` `NoSecretStore`); az A2.2 (#750, PKCE-mag) 2026-12-13 17:43-kor beolvadt, hálózat és titoktár nélkül | #495, #750 (kontextus) | **blokkolt (D-5)** — *Feloldva (István, 20:38):* az A2.2 (#750) 12-13 17:43-kor beolvadt, ez az érvényes állapot. | – |
| 52 | FINAL 5.6/3 [Egyezik (amennyi kód van)] | 5.6/3 | A token nem kerül `.fcproj`-ba, naplóba, argumentumba, env-be, bridge/MCP-re | az `account-client::Request` ismeretlen mezőt elutasít (README); a `LogEntry`-nek nincs token-mezője; a `fetch` kérésnek nincs fejléc-/token-mezője | – | **egyezik** | – |
| 53 | FINAL 5.6/4 [Blokkolt (a Brokerig)] | 5.6/4 | Kulcsos API (V-4): ugyanabba a Brokerbe | nincs kulcsos szolgáltatás | – | **blokkolt (D-5)** | – |
| 54 | FINAL 5.7/1 [Egyezik (#650)] ↔ új #29 [egyezik] | 5.7/1 napló helye és forgatása (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:430`) — FINAL: 5.7/1 | Hely `${XDG_STATE_HOME:-~/.local/state}/cfa4/external-requests.log`, JSON Lines, csak hozzáfűzés; 10 MiB után forgatás, 3 fájl | `ExternalLog::default_path()` (`external_log.rs:131–137`), `OpenOptions::append` (221. sor), `MAX_LOG_BYTES = 10 << 20`, `KEPT_FILES = 3` (`.log`, `.log.1`, `.log.2`) — *Új audit (05dcbbb):* `crates/engine/src/external_log.rs:24–28`, `131–137`, `153–184`, `218–222`; teszt `external_log/tests.rs:68` | #650 | **egyezik** | – |
| 55 | FINAL 5.7/2 [Egyezik] ↔ új #30 [egyezik] | 5.7/2 mezők (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:431`) — FINAL: 5.7/2 | Mezők: `ts_utc, request_id, provider, purpose, host, url, decision (approved/cancelled/refused_by_policy), status, bytes, sha256, error` | `LogEntry` (`external_log.rs:55–75`) pontosan ezek; `Purpose`: `oembed/probe/download`; `Decision`: `approved/cancelled/refused_by_policy` — *Új audit (05dcbbb):* `external_log.rs:33–75` | #650 | **egyezik** | – |
| 56 | FINAL 5.7/3 (rész: tiltott tartalom) [Egyezik (+ szigorítás)] ↔ új #31 [egyezik] | 5.7/3 tiltott tartalom (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:432`) — FINAL: 5.7/3 | Soha: választörzs, titok, fejlécérték | nincs ilyen mező; a `sanitized()` vezérlőkaraktert töröl, hosszt vág, a `sha256`-ot ellenőrzi — *Új audit:* Nincs rá mező; `sanitized()` (`external_log.rs:77–108`); teszt `external_log/tests.rs:27`, `53` | #650 | **egyezik** | – |
| 57 | FINAL 5.7/3 (rész: szigorítások) [Egyezik (+ szigorítás)] ↔ új #32 [tervhiány] | 5.7 – szigorítás a terven felül — FINAL: 5.7/3 | A terv nem írja: fájljogok, userinfo-levágás az URL-ből | FINAL: az URL-ből a userinfót eltávolítja; 0600/0700 jogok (a terv nem írja) — *Új audit:* 0600 fájl / 0700 könyvtár (`external_log.rs:212–222`); userinfo levágva (`:86–94`) | #650 | **tervhiány** — *Feloldva (István, 20:38):* a napló szigorítása tervhiány; a userinfo-rész a DP-16-hoz, a 0600/0700 rész a DP-8-hoz tartozik (a #32). | DP-8 (jogok); DP-16 (userinfo) — FINAL: A jogokat (0600/0700) a tervbe is felvenni (DP-8). |
| 58 | FINAL 5.7/4 (rész: GUI, törlés) [Megvalósult (módosítással) / Még hiányzik (GUI, törlés)] | 5.7/4 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:433`) | Megtekintés és törlés: Beállítások ▸ Külső források ▸ Napló; az `ExternalRecord` `request_id`-je a naplósorra mutat | olvasás: `external.log {limit?}` (`commands.rs:1986`, alap 100, max 1000); **törlés és Beállítások-oldal nincs**; a `Retrieval::OEmbed/Download` hordoz `request_id`-t (`project/src/external.rs:104–106`) | – | **még nem megvalósított** | F3.5 — FINAL: F3.5. |
| 59 | FINAL 5.7/4 (rész: ki olvashatja) [–] ↔ új #33 [tervhiány] | 5.7/4 megtekintés (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:433`) — FINAL: 5.7/4 | A terv nem mondja meg, kik olvashatják a naplót (a FINAL csak annyit: „a modul szerint a törlés ügynöknek nem adható”) | Olvasás az `external.log` paranccsal (`external_log.rs:224–233`, `commands.rs:1986`, `docs/control-protocol.md:66`): ügynök, MCP, CLI is olvashatja a naplót (URL-ek, érdeklődés); törlés nincs (F3.5) | #650 | **tervhiány** — *Feloldva (István, 20:38):* az F3.3/F3.4-nél a #33 tervhiány (DP-15). | DP-15 |
| 60 | FINAL 5.7/5 [Még hiányzik] | 5.7/5 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:428–434`) | AC-6: minden kérésről pontosan egy naplósor | **Nincs író hívó:** az `ExternalLog::append`-et a kódkeresés szerint csak a modul tesztjei hívják (a #650 leírása: „a naplót író hívó az F3.5-tel jön”) | – | **még nem megvalósított** | F3.5 — FINAL: F3.5; az AC-6 addig nem teljesíthető. |
| 61 | FINAL 5.7/6 [Egyezik] | 5.7/6 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:428–434`) | A napló a gépen marad (R2) | helyi fájl, nincs feltöltés | – | **egyezik** | – |
| 62 | FINAL 3.2 / 4.6 [Eltérés (típushely, függőség)] ↔ új #46 [eltér–elfogadható pontosítás] | 3.2 / 4.6 típusok és rétegek (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:120`, `:123`, `:128`, `:281–290`) — FINAL: 3.2 / 4.6 | `cfa4-external` (L2): `ExternalProvider`, `FetchPlan/FetchRequest/FetchResult` IPC-típusok, hálózat nélkül; a `cfa4-fetch` függ: `cfa4-external` + `cfa4-sandbox` | a `cfa4-external` csak leíró + tiltólista (`crates/external/README.md:15–16`: a traitek és a fetch-terv típusai „az F3-ban jönnek”); az IPC-típusok a **`cfa4-fetch-client`-ben (L3)** vannak; a `cfa4-fetch` függ: `fetch-client`, `sandbox`, `ureq`, `rustls`, `sha2` (nem `cfa4-external`) — *Új audit (05dcbbb):* Az IPC-típusok a `cfa4-fetch-client`-ben (L3): `Kind`, `Request`, `Event`, `Reply` (`lib.rs:103–133`, `430–434`); LAYERS: `xtask/src/main.rs:189`, `212`, `226` (+ `fetch-client` 3) | #335, #411 | **eltér–elfogadható pontosítás** | DP-4 — FINAL: **DP-4:** a 3.2 sor és a 4.6 átírása a valós szerkezetre; döntés, hová kerüljön a `FetchPlan`. Rétegszabály: az L2 `cfa4-external` nem függhet az L3 `fetch-client`-től, ezért a `FetchPlan` vagy a motorba, vagy a `fetch-client`-be kerül. |
| 63 | FINAL 3.2 [Egyezik / bővítve] ↔ új #46 [eltér–elfogadható pontosítás] | 3.2 / 4.6 típusok és rétegek (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:120`, `:123`, `:128`, `:281–290`) — FINAL: 3.2 | `xtask LAYERS`: `("external", 2)`, `("fetch", 6)` | ✓ (`xtask/src/main.rs:189, 226` (régi, 5d1e993: `186, 222`)) + **`("fetch-client", 3)`** (212. sor; régi, 5d1e993: 208. sor), `("account-client", 3)`, `SAME_LAYER` (account-client → fetch-client, 239. sor; régi, 5d1e993: 235. sor) — *Új audit (05dcbbb):* Az IPC-típusok a `cfa4-fetch-client`-ben (L3): `Kind`, `Request`, `Event`, `Reply` (`lib.rs:103–133`, `430–434`); LAYERS: `xtask/src/main.rs:189`, `212`, `226` (+ `fetch-client` 3) | #335, #411 | **egyezik** | DP-4 — FINAL: A `fetch-client` sor felvétele a tervbe (DP-4). |
| 64 | FINAL 3.2 [Egyezik] | 3.2 | `cfa4-speech`: a `download` feature és az `ureq` kikerül | ✓ (`speech/Cargo.toml`; a `models.rs` csak katalógus: URL/SHA/méret) | – | **egyezik** | – |
| 65 | FINAL 3.2 [Még hiányzik] | 3.2 | `cfa4-engine`: `external.*` parancsok; a `cfa4-fetch` indítása (`helper_exes`) | `external.status/log/import/list` ✓; **`external.fetch.*` és a `helper_exes`-bekötés a hálózati úthoz nincs** | – | **még nem megvalósított** | F3.5/F5 — FINAL: F3.5/F5. |
| 66 | FINAL 3.1 [Még hiányzik] | 3.1 | Egy összevont út: GUI → `external.*` → `cfa4-fetch`; `FetchPlan` | csak az S0 (F4) út és a modell-letöltés megy; az S1 út (oEmbed/probe a motorból) nincs bekötve | – | **még nem megvalósított** | F3.5/F5 — FINAL: F3.5/F5. |
| 67 | FINAL 8. F3 sor, belépés [Teljesül] | 8. F3 sor, belépés | F1; a `cfa4-sandbox` önlezárása használható a `fetch` profilhoz | F1 beolvadt (#172, 2026-12-07 12:25 CET); a `fetch` profilt a `cfa4-fetch` alkalmazza (`main.rs:79`) | – | **egyezik** | – |
| 68 | FINAL 8. F3 sor, kilépés [Részben teljesül] | 8. F3 sor, kilépés | A 7. fejezet fetch-, sandbox-, kapcsoló-, napló-, speech-tesztjei zöldek; a motorban nincs `ureq`; P6 lezárva | motorban nincs `ureq` ✓; P6 lezárva ✓ (2026-11-21); tesztek: 4. fejezet (a TLS-tesztszerver, a jóváhagyás és a naplóíró ág hiányzik) | – | **még nem megvalósított** | FINAL: A kilépési kapu a 4. fejezet hiányai miatt még nem teljesült. |
| 69 | FINAL 8. F3 sor, tartalom [Részben] | 8. F3 sor, tartalom | 5.1–5.7: folyamat, önlezárás, hostlista, 3 kapcsolószint, jóváhagyó ablak, napló; speech-letöltés átköltöztetése; **KDN-18-mag** | a jóváhagyó ablak hiányzik; külön „KDN-18 közös letöltő” kód nincs: a `cfa4-fetch` tölti be ezt a szerepet (9. fejezet, KDN-18 kockázati sor, `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:508`) | – | **még nem megvalósított** | DP-4; DP-10 — FINAL: DP-4/DP-10: kimondani, hogy a `cfa4-fetch` **az** a KDN-18-mag. |
| 70 | FINAL §4 – `cfa4-format`: „v17-es fixture betöltése… [Eltérés a terv szövegében (nem hiba a kódban) – DP-8] ↔ új #44 [egyezik] · új #45 [eltér–elfogadható pontosítás] | Séma: v18 `external`, `v17_to_v18` (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:38`, `:197`, `:487`; F1 E-1); 7. fejezet `cfa4-format` és AC-10 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:463`, `:522`) | `cfa4-format`: „v17-es fixture betöltése; `SCHEMA_VERSION == 18`; régebbi build verzióhibát ad” (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:463`) | fixture `crates/format/tests/fixtures/v17-minimal.fcproj`, teszt `fixtures.rs:486` (`v17_minimal_loads_without_external_records`) ✓; **`SCHEMA_VERSION` ma 21** (`lib.rs:505–506`), tehát „== 18” már nem igaz — *Új audit (05dcbbb):* `crates/format/src/lib.rs:46–47`, `79`, `440–445`; betöltéskori repair `:296–299` ‖ `SCHEMA_VERSION` ma 21 (`format/src/lib.rs:83`, teszt `:506`); a v17 az utolsó `external` nélküli séma | F1 (#172, kontextus); kontextus (más projektek emelték) | **eltér–elfogadható pontosítás** | DP-8 |
| 71 | FINAL §4 – Folyamatvezérlés: hamis `cfa4-fetch` she… [Részben; a terv szövege elavult (DP-8)] | 7. fejezet / AC (FINAL §4) | Folyamatvezérlés: hamis `cfa4-fetch` shell-szkripttel; pontos argumentumtömb; **kiürített környezet**; privát könyvtár törlése; PATH soha; **üres `CFA4_FETCH_BIN`**; megszakítás a csoport gyermekére; időtúllépés; stdout folyamatos olvasás (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:465`) | hamis szkript ✓ (`tests.rs:64–84` `fake`); időtúllépés/megszakítás/stall ✓ (`tests.rs:172–253`); folyamatosan olvasott stdout ✓ (`sync_channel`); **kiürített környezet, privát könyvtár, csoport-gyermek leállítása nincs** (a funkciók sincsenek); a `CFA4_FETCH_BIN` **nem létezik** (D-2: csak `CFA4_FETCH`) | – | **még nem megvalósított** | DP-1; DP-8 |
| 72 | FINAL §4 – `cfa4-fetch`: helyi TLS-tesztszerverrel … [Még hiányzik (a legnagyobb tesztrés)] | 7. fejezet / AC (FINAL §4) | `cfa4-fetch`: **helyi TLS-tesztszerverrel** (hálózat nélküli CI): host nincs a listán; IP-literál; privát cím a DNS-ben; átirányítás nem engedélyezett hostra; 4. átirányítás; nincs `Content-Length`; túlméret; időtúllépés; SIGINT/SIGKILL; `.part` takarítás; SHA-egyezés (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:466`) | **Helyi TLS-szerver nincs** (keresés a `confinement.rs`, `tests.rs`, `main.rs` fájlokban: nincs `TcpListener`/TLS-szerver). Van: URL-szabályok és hostlista (`policy.rs` tesztek, `main.rs:433–440`), `confinement.rs` (rosszindulatú kérés, titokolvasás, hibás letöltés után a könyvtár), kliens-tesztek; az átirányítás, a DNS-címek, a túlméret **élő szerverrel nincs tesztelve** | – | **még nem megvalósított** | DP-10 |
| 73 | FINAL §4 – Sandbox: a motor profilja nem kap kimenő… [Egyezik / részben] | 7. fejezet / AC (FINAL §4) | Sandbox: a motor profilja nem kap kimenő hálózatot; a `fetch` csak a célt írhatja | `confinement.rs` (`a_confined_downloader_cannot_read_a_secret_outside_its_directory` 136. sor, `a_failed_download_leaves_the_directory_as_it_was` 174. sor) | – | **egyezik** | – |
| 74 | FINAL §4 – Kapcsolók: alapállapotban egyik `externa… [Részben (a folyamat-ág teszt F3.5-tel)] | 7. fejezet / AC (FINAL §4) | Kapcsolók: alapállapotban egyik `external.*` parancs sem indít folyamatot; mindhárom szint tilt | `external_prefs.rs` tesztek (`everything_is_off_by_default`, `a_request_needs_every_level_it_uses`); a „nem indít folyamatot” csak azért igaz, mert nincs hálózati parancs | – | **még nem megvalósított** | F3.5 |
| 75 | FINAL §4 – Jóváhagyás (headless elutasítás, Mégse u… [Még hiányzik (F3.5)] | 7. fejezet / AC (FINAL §4) | Jóváhagyás (headless elutasítás, Mégse után nincs folyamat, `cancelled` naplósor) | – | – | **még nem megvalósított** | F3.5 |
| 76 | FINAL §4 – Napló: minden ágról pontosan egy sor; ni… [Részben] | 7. fejezet / AC (FINAL §4) | Napló: minden ágról pontosan egy sor; nincs törzs/fejléc; forgatás | `external_log/tests.rs` (5 teszt a #650 leírása szerint: tisztítás, sorrend, jogok és mezők, forgatás, hibás sorok); az „ágonként egy sor” író hívó nélkül nem tesztelhető | – | **még nem megvalósított** | F3.5 |
| 77 | FINAL §4 – Engine: letöltés után újrahash; URL nem … [Még hiányzik (F5)] | 7. fejezet / AC (FINAL §4) | Engine: letöltés után újrahash; URL nem jut a médiaháttérhez | – (nincs letöltési út a motorban) | – | **még nem megvalósított** | F5 |
| 78 | FINAL §4 – Speech (V-12): `ureq`/`download` nélkül … [Egyezik] | 7. fejezet / AC (FINAL §4) | Speech (V-12): `ureq`/`download` nélkül fordul; SHA; a `models.rs:340` URL-teszt marad | `speech/Cargo.toml` ✓; URL-teszt `models.rs:257–258` ✓ | – | **egyezik** | – |
| 79 | FINAL §4 – Valódi szolgáltatás: csak kézi, jelölt f… [Egyezik (nem is kell)] | 7. fejezet / AC (FINAL §4) | Valódi szolgáltatás: csak kézi, jelölt futtatás; a CI-ben nincs külső hálózat | nincs valódi hálózati teszt | – | **egyezik** | – |
| 80 | FINAL §4 – AC-1 Alapállapotban egyik `external.*` n… [Egyezik (triviálisan)] | 7. fejezet / AC (FINAL §4) | AC-1 Alapállapotban egyik `external.*` nem nyit hálózatot | ✓ (nincs hálózati parancs) | – | **egyezik** | – |
| 81 | FINAL §4 – AC-2 A motor folyamatában nincs hálózati… [Egyezik] | 7. fejezet / AC (FINAL §4) | AC-2 A motor folyamatában nincs hálózati kód | `engine/Cargo.toml`: nincs `ureq` | – | **egyezik** | – |
| 82 | FINAL §4 – AC-3 Önlezárás nélkül nem kapcsolódik [Eltérés (DP-5)] ↔ új #11 [eltér–javítandó] | 5.1/5 + AC-3 `--unprotected` (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:344`, `:515`) | AC-3 Önlezárás nélkül nem kapcsolódik | ✓ alapból (Strict); a `--unprotected` opt-in létezik — *Új audit (05dcbbb):* `main.rs:47`, `109`: `--unprotected` kapcsoló; a `query()` (`lib.rs:438–442`) és a `run()` (`lib.rs:269`) `extra_args`-t enged, így a külső kérés is megkaphatja | #411 (`query` `extra_args`), előzmény | **eltér–javítandó** | DP-5 |
| 83 | FINAL §4 – AC-4 Hostlista minden kapcsolódás és áti… [Egyezik / DP-2] | 7. fejezet / AC (FINAL §4) | AC-4 Hostlista minden kapcsolódás és átirányítás előtt; privát/loopback tiltott | ✓ (proxy nélkül) | – | **egyezik** | DP-2 |
| 84 | FINAL §4 – AC-5 Minden kérés előtt jóváhagyó ablak [Még hiányzik] | 7. fejezet / AC (FINAL §4) | AC-5 Minden kérés előtt jóváhagyó ablak | – | – | **még nem megvalósított** | F3.5 |
| 85 | FINAL §4 – AC-6 Minden kérésről egy naplósor [Még hiányzik] | 7. fejezet / AC (FINAL §4) | AC-6 Minden kérésről egy naplósor | napló van, író hívó nincs | – | **még nem megvalósított** | F3.5 |
| 86 | FINAL §4 – AC-14 A speech modellletöltése a `cfa4-f… [Egyezik] | 7. fejezet / AC (FINAL §4) | AC-14 A speech modellletöltése a `cfa4-fetch`-en át, SHA marad | ✓ (`security.rs`) | – | **egyezik** | – |
| 87 | FINAL §4 – AC-10 „`.fcproj` v18: a v16 betöltődik” … [Szövegeltérés (DP-8)] ↔ új #45 [eltér–elfogadható pontosítás] | 7. fejezet `cfa4-format` és AC-10 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:463`, `:522`) | AC-10 „`.fcproj` v18: a **v16** betöltődik” (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:522`) | v17-fixture teszt; a kód ma v21 — *Új audit (05dcbbb):* `SCHEMA_VERSION` ma 21 (`format/src/lib.rs:83`, teszt `:506`); a v17 az utolsó `external` nélküli séma | kontextus (más projektek emelték) | **eltér–elfogadható pontosítás** | DP-8 |
| 88 | új #34 [egyezik] | 8. F4 tartalom (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:490`); F2–F6 5. fejezet (`…-F2-F6-1.0.md:39`) | Import SRT/VTT/átirat-JSON/oEmbed-JSON fájlból, `ExternalRecord` `UserFile`-lal, `repair_external` szabályaival | `crates/engine/src/external_import.rs:36–62`, `181–216`, `230–287`; `commands.rs:4148` | #299 | **egyezik** | – |
| 89 | új #35 [egyezik] | 4.4 + AC-12 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:223–226`, `:524`) | `html` soha; csak engedett mezők; URL-mező csak `https://` | `external_import.rs:111–132`; `crates/project/src/external.rs:35–55`, `199–211`; teszt `external_import_tests.rs:57` | #299 | **egyezik** | – |
| 90 | új #36 [egyezik] | 4.4 S0-mezők, 4.1 `Transcript::source` (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:226`, `:183`) | S0: fájlnév, nyelv, formátum; átiratnál `source = "imported"` | `external_import.rs:197–199`, `260–263`, `151`; mappa nem kerül a projektbe (`:72–75`) | #299 | **egyezik** | – |
| 91 | új #37 [egyezik] | 7. Agents DoD – undo (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:475`) | Az S0-import undo/redo a meglévő importmintát követi | Egy undo-lépés: `external_import.rs:242–253` (`edit_group`), `266–270`, `280–283`; teszt `external_import_tests.rs:25` | #299 | **egyezik** | – |
| 92 | új #38 [egyezik] | AC-11 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:523`) | Az S0 hálózat és PG nélkül teljesen működik | `external_import.rs:1–3` (nincs hálózat), csak `s.services.read_file` (`:233`) | #299 | **egyezik** | – |
| 93 | új #39 [egyezik] | F2–F6 5. fejezet – ellenséges bemenet (`…-F2-F6-1.0.md:41`) | Hibás/ellenséges bemenet regressziós tesztekkel (R2.4) | `external_import_tests.rs:72` (`hostile_files_are_refused_and_change_nothing`) | #299 | **egyezik** | – |
| 94 | új #40 [tervhiány] | F4 – bemeneti korlátok (a terv nem szól róluk) | – | 32 MiB fájl, 2 000 000 szó, 256 beszélő, 10⁶ s (`external_import.rs:27–34`); oEmbed-JSON-nál `version == "1.0"` és érvényes `type` kötelező (`:114–121`) | #299 | **tervhiány** | DP-17 |
| 95 | új #41 [eltér–javítandó] | 8. F4 tartalom: a forrás a Project panelen (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:490`) | „a forrás látszik a Project panel metaadatában” | A Project panelen nincs ilyen megjelenítés (a `python/cfa4_qt/panels/` alatt nincs `external.list`-hívás); az eredet csak az import-párbeszéd „Show origins” listájában látszik (`python/cfa4_qt/external_import_dialog.py:79–82`, `142–175`) | #299 | **eltér–javítandó** | DP-11 |
| 96 | új #42 [eltér–javítandó] | 8. F4 kilépési kapu (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:490`); F2–F6 (`…-F2-F6-1.0.md:41`) | Qt6 valódi motoros teszt | `python/tests/test_qt_external_import.py:1–2`, `25–57`: `FakeEngine`, nem valódi motor | #299 | **eltér–javítandó** | DP-12 |
| 97 | új #43 [eltér–javítandó] | 7. Agents DoD – menüút (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:475`) | Az `external.*` parancsok címkével, **menüúttal** és paraméterleírással regisztrálva | `external_import.rs:316–335`: `menu: &[]`; a Qt maga szúrja be a File menübe (`python/cfa4_qt/main_window.py:1283–1289`) | #299 | **eltér–javítandó** | DP-13 |
| 98 | új #48 [egyezik] | 6. tiltólista és S2 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:436–450`; V-2, V-10) | Hét tiltott kategória + harmadik fél scraperei; a validátor kizárja | `crates/external/src/ban.rs:9–73` (8 kategória, `apify.com`, `apimesa.com`); `descriptor.rs:189–192` | F1 / #337 (kontextus) | **egyezik** | – |
| 99 | új #49 [egyezik] | 4.5 „nincs előre felvett szolgáltató” + D-7/D-8 (`docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:263`; `…-F2-SZOLGALTATOLISTA-1.0.md:100`, `:110`) | Leíró csak F2-döntéssel; Dailymotion, CollegeHumor, Coub, SproutVideo, Ustream http kizárva | `data/external-providers/` nem létezik; a kódban és leíróban egyik kizárt név sem szerepel (`git grep -i` a `*.rs/*.toml/*.py/*.json` fájlokban, `docs/` nélkül: 0 találat); a validátor minden `http://` végpontot elutasít (`descriptor.rs:161–162`) | – | **egyezik** | – |
| 100 | új #51 (lezárva, DP-18) | F2–F6 4. fejezet és 9.3 (`…-F2-F6-1.0.md:33`, `:60`) | Az F3 első lépése kód nélküli felmérés, eltérési táblázattal, külön md-fájlban | A #335 leírása szerint „Az F3 felmérés 2. fejezete (a bontást István jóváhagyta 2026-12-07)”; ez a felmérés a `docs/plans/` alatt nincs meg, és a repóban sem található | #335 | **lezárva (DP-18)** — *DP-18 (István, 20:43):* a hiányzó F3-felmérést az összevont táblázat pótolja; az F3.5-től a felmérés md kötelező a kód előtt. | DP-18 |

**Megjegyzés a sorokhoz:** a „DP / javaslat” oszlop a FINAL „Javasolt döntés” szövegét „FINAL: …” előtaggal hozza, a DP-számokkal együtt; a DP-1–DP-10 szövege és állapota a 8.1 szakaszban változatlan. Az „új” DP-k (11–21) a 8.2 szakaszban vannak. A „még nem megvalósított” sorok nem eltérések: az F3.5/F5 szeletek tartalma (lásd 7.3).


---

### 4. A két forrás eltéréseinek feloldása (István, 2026-12-13 20:38)

Az összevonáskor hét ponton jelöltem [ellentmondás]-t. István 2026-12-13 20:38-kor mindet feloldotta; a jelölések megszűntek, a feloldás egy-egy mondatban itt és az érintett sorban áll. Az SHA-ból eredő sorhivatkozás-eltolódások (`commands.rs` 4147→4148, `xtask` 186/208/222/235→189/212/226/239) nem voltak eltérések: a sorszámokat az 1.1 szakasz szerint igazítottam.

| # | Hol (sor / szakasz) | Feloldás (István, 2026-12-13 20:38) |
|---|---|---|
| 1 | tény: A2.2 (#750) állapota; az 5.6/2 sor (51. sor); 1.3 és 11. szakasz | Az A2.2 (#750) beolvadt 12-13 17:43-kor, ez az érvényes állapot. |
| 2 | tény: fájlhosszak (1.2 és 2. szakasz) | A fájlhossz eltérése számolási különbség, a fájlok nem változtak: egy számot használunk, a `wc -l` szerinti főterv 623 sort és `apps/cfa4-fetch/src/main.rs` 441 sort (mindkét SHA-n ellenőrizve); a FINAL 624, illetve 442 sort írt (+1). |
| 3 | tény: oEmbed-mezők a 64 KiB-os sorhoz (12. sor) | Az oEmbed sorhatárnál a 13 mező × 10 000 karakteres leírás marad. |
| 4 | besorolás: HF speech-letöltés, `allowed_hosts: None` (33. sor) | A HF-hostlistát a DP-10 lefedi, a besorolás „még nem megvalósított (DP-10)”. |
| 5 | besorolás: napló szigorításai (57. sor) | A napló szigorítása tervhiány: a userinfo-rész a DP-16-hoz, a 0600/0700 rész a DP-8-hoz tartozik. |
| 6 | megállapítás: az F3.3 és az F3.4 tartalma (41., 57., 59. sor) | Az F3.3/F3.4-nél a #26, a #32 és a #33 tervhiány (DP-14, DP-16, DP-15). |
| 7 | hivatkozás: a SIGKILL-hívások helyei (19. sor) | A SIGKILL-nál a 8 helyes lista marad (`lib.rs:293`, `299`, `336`, `370`, `390`, `404`, `457`, `533`); az 521. sor megjegyzése: `stop()`-hívás. |

### 5. Folyamati eltérések (egységes)

#### 5.1 Mi olvadt be fázisengedély, illetve a D-10 táblázat nélkül
| Esemény | Idő (CET) |
|---|---|
| F2–F6 terv jóváhagyva, fázisindítási engedéllyel (`…-F2-F6-1.0.md:3`, `:5`) | 2026-12-07 04:45 |
| F3.1 (#335) beolvad | 2026-12-08 05:23 |
| F3.2 (#411) beolvad | 2026-12-08 11:28 |
| **D-10 jóváhagyva** (DONTESEK FINAL-1.0, 3. és 17. sor) | **2026-12-10 21:36** |
| A DONTESEK a `main`-re kerül (#471) | 2026-12-11 20:27 |
| **F3.3 (#441) beolvad** (köteg 21). A PR még a D-10 előtt nyílt (12-08 17:35). | **2026-12-12 00:06** |
| F3.4 első commitja (`cebfc2fe`, 2026-12-11 23:21 UTC) | 2026-12-12 00:21 |
| **F3.4 (#650) megnyitva és Ready for review** | **2026-12-12 19:17** |
| **F3.4 (#650) és F4 (#299) beolvad** (köteg 26) | **2026-12-13 05:15** |
| A korábbi D-10 F3-táblázat FINAL-1.0, István jóváhagyásával (DP-9: utólagos tudomásulvétel) | 2026-12-13 16:11 |
| (kontextus) A2.2 (#750) beolvad, ez a FIOK-ág, nem F3 | 2026-12-13 17:43 |

- **F3.3 (#441):** a D-10 után, a táblázat nélkül olvadt be. A fejlesztés a D-10 előtt készült el, a beolvasztás viszont már utána történt.
- **F3.4 (#650):** a D-10 után kezdődött, nyílt és olvadt be, a táblázat nélkül, sőt azután is, hogy a D-10 a `main`-re került (12-11 20:27). Ez a D-10 megsértése. Az `AGENTS.md:25` R1.2 szabálya szerint terveltérésnél a munkamenetnek meg kell állnia, és jóváhagyást kell kérnie.
- **F4 (#299):** nem tartozik a D-10 alá, mert az csak az F3-ról szól. Fázisengedélye megvolt: F2–F6 terv, 2026-12-07 („f2-f5 mehet”). Folyamati megjegyzés: a saját head-commitján a blokkoló `full-validation-gate` piros maradt (12-07). A PR ága nem kapta meg a `main` beolvasztását, pedig a #318 szerint („Ready for review-ra … a javítás és a main beolvasztása után kerül”) ennek kellett volna történnie. Az ütközéseket a gazda oldotta fel a köteg-PR-ban, és a köteg (#660) teljes validációja zöld lett (05:15:20). A coordination köteg-szabálya (224. sor: „egy teljes validáció jut”) ezt megengedi.
- **Az F3 felmérése:** az F2–F6 terv 4. fejezete (`:33`) és 9.3 pontja (`:60`) a kód előtt kód nélküli felmérést és külön md-fájlt ír elő. A #335 erre a felmérésre hivatkozik, de a felmérés a repóban nem található **[nyitott]**. *DP-18 (István, 20:43):* a hiányzó F3-felmérést az összevont táblázat pótolja; az F3.5-től a felmérés md kötelező a kód előtt.

#### 5.2 Volt-e István-jóváhagyás a PR-okban vagy issue-kban (szó szerint)
- **A PR-okban és a Gazda-issue-kban István saját szava nincs.** Minden PR-leírás így kezdődik: „Requested by István” vagy „_Requested by **István**_”. Emberi review nincs, a kommentek a Claude Code-tól vannak.
- **#335** leírása: „Az F3 felmérés 2. fejezete (a bontást István jóváhagyta 2026-12-07).” Ez ügynöki állítás, nem István idézete.
- **Köteg #660** leírása: „Köteg 26 (Editor gazda), időrendben, oldtimer elöl: #299, #351, #354 (István 12-12: „mehet”), …”. Ezt a gazda közli, és csak a #299-et, a #351-et és a #354-et nevezi meg. A #650-re külön idézet nincs.
- **Köteg #515** (benne a #441): „Köteg 21 (a 2026-12-11-i jóváhagyott feladatsor 2–3. pontja)”. Szó szerinti idézet nincs.
- **Köteg #394, #425, #545:** jóváhagyás-idézet nincs.
- **Repóban rögzített István-idézetek, amelyek ide tartoznak:**
  - `…-F2-F6-1.0.md:3`: „F2–F6 megvalósítási terv jóváhagyom és véglegesítsd azután mehet a fejlesztés”
  - `…-F2-F6-1.0.md:5`: „f2-f5 mehet”, „f6 is”
  - `…-DONTESEK-2026-12-10.md:3`: „Jóváhagyom és véglegesítsd” (D-10, 21:36). Ez az F3.3–F3.4 folytatását feltételhez köti.
- **Az F3.3 és az F3.4 a D-10 utáni folytatásához István-jóváhagyás egyik forrásban sincs.** Utólag a korábbi FINAL táblázat DP-9 pontja vette tudomásul (2026-12-13 16:11, a /workspace-fájl szerint, nem a repóban).

#### 5.3 Rendben volt-e a #34 zár
- **Kifelé tartott:** a #34 nyitva van, az F3/F4 PR-okat egy munkamenet írta (`session_01NntqCK7eivJwBfYEob8GAG`, ugyanaz a Claude-projekt csatorna, `chan_014cLQwXYqPXdyQct8EsX7vu`). Másik fejlesztő munkamenet a projekt fájljaihoz nem nyúlt. Egy kivétel van: a köteg #660 gazdája „az external-import Qt-szövegek fordítása 31 nyelvre” lépést a kötegben végezte. Ez a gazda szerepköre (coordination 12. sor).
- **Belül hiányos:**
  - A zárat `session_01NntqCLBSDAPL6NFgmmUF2n` nyitotta, a munkát egy másik session végezte. A #34-ben nincs a coordination 130–132. sora szerinti „Átadva: session_<régi> → session_<új> …” sor **[nyitott]**: hogy ez ugyanaz a munkafolyamat-e, a repóból nem dönthető el.
  - A #34 „Szabályok” része szerint „az F2–F6 mindegyikéhez külön engedély kell”. Az engedély a tervben megvan (12-07), a #34-ben nincs frissítve.
  - A D-10 feltételt a #34 nem rögzíti.
- **Gazda-kommentek pontatlansága:**
  - A #442 szerint a #441 „a 26. köteggel (PR #660)” olvadt be, valójában a köteg 21-gyel (#515, 12-12 00:06).
  - A #496 szerint a #495 szintén a köteg 26-tal olvadt be, valójában a köteg 22-vel (#545, 12-12 01:08).


#### 5.4 A FINAL 1. szakaszának megállapítása és a DP-9
A FINAL szerint az F3.3 és az F3.4 a D-10 jóváhagyása után olvadt be, tehát az F3 a 3.2 után a táblázat nélkül folytatódott; a DP-9 ezt utólag tudomásul veszi, és előírja, hogy az F3.5 ne kezdődjön el a táblázat jóváhagyása előtt (elfogadva, István, 2026-12-13 16:11). Az új audit kiegészítései (5.1–5.3): a #650 a D-10 után indult (első commitja 2026-12-12 00:21 CET), a beolvasztás előtt nincs István-idézet, a #34-ben nincs átadási sor, és két Gazda-komment pontatlan köteg-számot ír (DP-19, DP-20, DP-21). Ezek nem [ellentmondás]ok, hanem kiegészítések.

---

### 6. Biztonsági ellenőrzések (egységes)

| Szempont | Eredmény | Hivatkozás |
|---|---|---|
| SSRF-szűrés és engedélylista | **Megfelel, egy kivétellel.** https, csak 443, nincs userinfo, pontos hostegyezés, IP-literál tiltva. A feloldott címek ellenőrzése a terv előírásánál szigorúbb. Minden átirányítás ellenőrzött, legfeljebb 3. **Kivétel:** ha a környezetben proxy van, a `PublicOnly` címellenőrzés kimarad, és a sandbox a proxy portját is engedi. Ez a terv 5.1/3 és 6./4 pontjával ellentétes (2. fejezet, 5. sor; DP-2). A modell-letöltésre (`allowed_hosts: None`) hostlista nincs (23. sor). | `policy.rs:14–193`; `main.rs:76–78`, `98–100`, `157–245`; `security.rs:39` |
| User-Agent és válaszkorlátok | **Megfelel.** `CFA4/<verzió>`, nincs süti, `Authorization` vagy `Referer`. oEmbed: legfeljebb 1 MiB és `application/json`. HEAD: kötelező `Content-Length`. 60 s. A ténylegesen küldött fejléceket teszt nem ellenőrzi. A 64 KiB-os eseménysor-határ egy hosszú oEmbed-választ hibára futtat (fail-closed, 9. sor). | `lib.rs:41`, `94–100`; `main.rs:199–202`, `254–273`; `oembed.rs:39–66` |
| S2 és scraperek tilalma | **Megfelel.** A validátor kizárja a tiltott kategóriákat és az Apify/APIMesa hostokat. Szolgáltatóleíró nincs. | `ban.rs:45–73`; `descriptor.rs:189–192`, `345` |
| Süti és fizetős kulcs tilalma | **Megfelel.** A leíróban az `api_key`, `token`, `cookie`, `header`, `password`, `secret` és `client_secret` tilos. Csak a nem titkos `[auth]` tábla engedett (D-4). A `fetch` kérésben nincs fejléc- vagy tokenmező. A naplóban nincs titok. | `descriptor.rs:26–42`, `177–186`, `272`; `external_log.rs:55–108` |
| Secret Broker, illetve blokkolt-e a belépés (D-5) | **Blokkolt, ahogy a D-5 előírja.** Nincs `cfa4-account` program és nincs Secret Broker kód. Az A2.1 és az A2.2 csak típus, validáció és PKCE-mag, hálózat és titoktár nélkül. Az A2.3 (#842) nyitott PR, 2026-12-13 17:10 óta. | `apps/`; `crates/account-client/src/lib.rs:2–8`, `126` |
| Kizárt szolgáltatók (D-7, D-8, Coub) | **Megfelel.** `data/external-providers/` nincs, és a kizárt nevek egyike sem szerepel kódban vagy leíróban. A http:// végpontot a validátor általánosan elutasítja. A Dailymotiont csak a döntés zárja ki, technikai névtilalom nincs. Erre nincs is szükség, amíg leíró csak `legal_gate` után készülhet. | `descriptor.rs:161–162`; `…-F2-SZOLGALTATOLISTA-1.0.md:29–31`, `45`, `61`, `99–100`, `110` |
| A `CFA4_FETCH` keresési szabálya (5.1, D-2) | **Egyezik.** | `fetch-client/src/lib.rs:253–261` |
| Séma: v18 `external` | **Egyezik.** A `v17_to_v18` no-op, a repair betöltéskor fut, a `SCHEMA_VERSION` ma 21. A terv 7. fejezetének „== 18” sora és az AC-10 „v16” szövege elavult (45. sor). | `format/src/lib.rs:46–47`, `79`, `83`, `296–299`, `440–445` |
| További megállapítás: kapcsolók és napló ügynöki elérése | A három kill-switch a `prefs.set`-tel bármely vezérlő klienstől (MCP, CLI, vezérlőcsatorna) bekapcsolható, nem `human_only`. Az `external.log` ügynöktől is olvasható. A terv erről nem szól (26. és 33. sor). A kérésenkénti jóváhagyó ablak (F3.5) e nélkül is véd, ha az ablak `human_only` lesz (R5.12). | `autosave.rs:498–524`; `commands.rs:59–62`, `1986` |


**Kiegészítés a FINAL alapján (a fenti táblázatban nem szereplő biztonsági tételek):**
- **Önlezárás és `--unprotected` (AC-3):** az önlezárás alapértelmezett (Strict), de a `--unprotected` opt-in létezik, és a `query()`/`run()` `extra_args`-on át külső kérésnél is átadható – eltér–javítandó, DP-5 (táblázat sorai: 15, 82).
- **Folyamatkeményítés külső kérésre (`env_clear`, folyamatcsoport, SIGINT→SIGKILL, privát HOME/TMPDIR):** hiányzik – DP-1 (sorok: 6, 8, 10, 19).
- **Proxy:** a kivétel a SSRF-védelem megkerülését és a sandbox proxy-portját jelenti – DP-2 (sor: 9).

**A biztonsági szempontok és a táblázati sorok megfeleltetése:** SSRF/engedélylista: 27; SSRF címek: 29; átirányítás: 30; User-Agent: 32; válaszkorlátok: 45; HEAD: 46; tiltólista/S2: 98; titoktilalom: 49; Broker/belépés: 50, 51; kizárt szolgáltatók: 99; `CFA4_FETCH` keresés: 2; séma v18: 70; kapcsolók ügynöki elérése: 41; napló ügynöki elérése: 59.


---

### 7. Kiegészítések a FINAL-ból

#### 7.1 Ahol a kód igazodott a tervhez vagy jobb a tervnél (FINAL 5. fejezet; a tervet kell kiegészíteni, nem a kódot)

- 5.1/1 (`CFA4_FETCH` + futó program melletti fájl): egyezik a D-2-vel.
- 5.7 (naplóformátum), 5.4 (három szint), 5.5 (oEmbed/HEAD korlátok), 5.2 (host-lista, SSRF-tartományok): egyezik, helyenként szigorúbb.
- `.part`-fájl egyedi `tag`-gel: a kód jobb védelmet ad (egyidejű letöltés, szimbolikus link, `create_new`, `main.rs:303–311`) a terv szövegénél.

#### 7.2 Elavult vagy pontatlan szövegek a fő tervben (FINAL 6. fejezet; javításuk a DP-8 docs-PR tárgya; a sorhivatkozások a 05dcbbb szerintiek, régi mellette)

| Hely | Mi áll ott | Mi a valóság | Javaslat |
|---|---|---|---|
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:400` (5.4/1) | „a `cfa4-fetch` külön bináris a **privát programmappában** (5.1, 1. pont)” | D-2/#319: a futó program melletti fájl vagy `CFA4_FETCH` | átírni |
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:465` (7. fejezet, folyamatvezérlés) | „üres `CFA4_FETCH_BIN` a privát útra esik vissza (lib.rs:181)” | a `CFA4_FETCH_BIN` nem létezik (D-2); `locate()`: `lib.rs:253–261` | átírni `CFA4_FETCH`-re |
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:463` (7. fejezet, cfa4-format) | „`SCHEMA_VERSION == 18`” | ma 21 (`lib.rs:505–506`) | „a v17-es fixture az aktuális sémára töltődik; a `v17_to_v18` no-op” |
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:522` (AC-10) | „a v16 betöltődik” | a v17 az utolsó `external` nélküli séma (`fixtures.rs:483–484`) | „a v17 betöltődik” |
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:373` (5.2/4) | TLS „(`models.rs:315–320`)” | a TLS-kód ma `apps/cfa4-fetch/src/main.rs:188–196` | hivatkozás javítása |
| `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md:128` (3.2) | „`LAYERS`: `("external", 2)` és `("fetch", 6)`” | + `("fetch-client", 3)` (`xtask/src/main.rs:212` (régi, 5d1e993: `208`)) | kiegészíteni |

(Az 5.6, 4.5 és 6. fejezet FIOK-szerinti átvezetése a #471-ben megtörtént; a fenti sorok nem tartoztak a #471 hatókörébe.)

#### 7.3 Ami még hiányzik az F3 kilépési kapujához (FINAL 7. fejezet; nem eltérések)

| Hiány | Terv-hely | Javasolt szelet |
|---|---|---|
| Jóváhagyó ablak (Qt6) + `external.fetch.run` + headless elutasítás | 5.3, AC-5 | **F3.5** |
| Naplóíró hívó (minden ágon egy sor), Beállítások ▸ Külső források ▸ Napló + törlés | 5.7, AC-6 | F3.5 (a #650 leírása szerint) |
| `FetchPlan`, `ExternalProvider` (`LocalImporter` trait), a motor oldali kérésépítés | 3.2, 4.6, N-1 | F3.5 vagy külön szelet (DP-4) |
| Kérés- és hostszámláló: 1 kérés/jóváhagyás, 2 egyidejű, 2 s/host | 5.5 | motor, F3.5/F5 |
| Folyamatkezelés keményítése külső kérésekre: `env_clear`, folyamatcsoport, SIGINT→SIGKILL, privát HOME/TMPDIR | 5.1/2–7 | F3.2b, az F3.5 előtt (DP-1) |
| Proxy és `--unprotected` tiltása külső kérésekre | 5.1/3, 6.4, AC-3 | F3.2b (DP-2, DP-5) |
| Helyi TLS-tesztszerver a `cfa4-fetch` tesztjeihez | 7. fejezet | F3.6 (tesztszelet) |
| A speech-letöltés saját leírója és a HF CDN-hostok | 5.2/6, V-12 | külön szelet (DP-10) |
| Az 5. és 7. fejezet szövegjavításai | 6. fejezet fent | docs-PR (DP-8) |

A FINAL 3.8 sorai („8. F3 sor, kilépés/tartalom”) szerint a kilépési kapu még nem teljesült; a „még nem megvalósított” sorokat ez a lista szeletekre bontja.

---

### 8. Döntési pontok

#### 8.1 DP-1 – DP-10 (szó szerint a FINAL-1.0 9. fejezetéből; a szöveg változatlan)

A FINAL-1.0 fejléce szó szerint: „Állapot: JÓVÁHAGYVA – végleges (FINAL-1.0), Horváth István, 2026-12-13 16:11 (Europe/Budapest): mind a 10 döntési pont (DP-1–DP-10) elfogadva, DP-8 docs-PR engedélyezve. Kódfejlesztésre nem ad felhatalmazást (a #34 zár nyitva).”

| DP | Kérdés | Javaslat | Hatás / hatókör | Állapot | Érintett sorok (3. szakasz) |
|---|---|---|---|---|---|
| **DP-1** | A folyamatkezelés (5.1/2b, 3, 3c, 4, 4b, 4c, 7) eltér a tervtől: nincs `env_clear`, folyamatcsoport, SIGINT→SIGKILL, privát `HOME/TMPDIR`, stderr-farok; a kérés- és sorhatár (1 MiB / 64 KiB) más. Kódot vagy tervet igazítsunk? | Külső (oEmbed/probe/ÁSZF-letöltés) kérésekre a tervet kódoljuk meg (`env_clear`, csoport, SIGINT→SIGKILL, privát munkakönyvtár); a stderr-pontot és a 64 KiB/1 MiB határt a terv igazítsa a kódhoz; a normalizált oEmbed-mezők összhatárát a `oembed.rs`-ben korlátozni, hogy a 64 KiB-os sorba beférjen. | kis kódszelet (F3.2b) + tervszöveg | elfogadva (István, 2026-12-13 16:11) | sor: 6, 8, 10, 11, 12, 13, 19, 71 |
| **DP-2** | A `cfa4-fetch` proxyt használ, a terv (6.4) szerint nem szabad; proxy mellett a feloldott cím nem ellenőrizhető. | Külső (`allowed_hosts`-os) kérésnél a proxy legyen tiltva; a modell-letöltés maradjon proxy-képes. A 6. fejezet 4. pontját ennek megfelelően pontosítani. | kódszelet + tervszöveg | elfogadva (István, 2026-12-13 16:11) | sor: 9, 29, 83 |
| **DP-3** | Időtúllépés: a kód 300 s (`STALL`) és 12 órás törzshatár; a terv 120 s. | A modell-letöltés 300 s marad; külső letöltésre 120 s, paraméterezve; a tervet pontosítani. | kis kód + tervszöveg | elfogadva (István, 2026-12-13 16:11) | sor: 22 |
| **DP-4** | A típusok helye: a terv a `cfa4-external` (L2) crate-be tenné a `FetchPlan/FetchRequest/FetchResult` típusokat; a kódban a `cfa4-fetch-client` (L3) `Request/Event` típusai vannak, és a `cfa4-fetch` nem függ a `cfa4-external`-tól. Hol legyen a `FetchPlan`? | A tervet a valós szerkezetre írni (`fetch-client` = IPC-típusok); a `FetchPlan` (leíró alapú kérésterv) és az `ExternalProvider` a motor/`cfa4-external` oldalon maradjon, és a `fetch-client` `Request`-jét állítsa elő (az L2 nem függhet az L3-tól). | tervszöveg + az F3.5 tervének alapja | elfogadva (István, 2026-12-13 16:11) | sor: 62, 63, 69 |
| **DP-5** | A `--unprotected` kapcsoló létezik; AC-3 szerint önlezárás nélkül nem kapcsolódhat. | Külső kérésnél a `--unprotected` ne legyen átadható (`query()` és az F5 útja); a tervben rögzíteni, hogy a kapcsoló csak a felhasználó kifejezett opt-injével, a modell-letöltésre él. | kis kód + tervszöveg | elfogadva (István, 2026-12-13 16:11) | sor: 15, 82 |
| **DP-6** | Az ÁSZF-engedélyes letöltéshez (F5) számított SHA-256 és kötelező `Content-Length` kell; a mostani `FileSpec` előre ismert SHA-t igényel. | Most ne: az F5 tervébe kerüljön új letöltési mód („méret a HEAD-ből, SHA a futás eredménye”); most csak rögzítsük az eltérést. | F5 terv | elfogadva (István, 2026-12-13 16:11) | sor: 24, 47 |
| **DP-7** | IDNA: a kód csak `xn--` alakot fogad. | Tervszöveg módosítása (nem-ASCII host elutasítva); a kód marad. | tervszöveg | elfogadva (István, 2026-12-13 16:11) | sor: 28 |
| **DP-8** | A 6. fejezet szerinti szövegjavítások (5.4/1, 5.2/4, 5.1/7 `.part`-név, 5.7 jogok, 3.2 `fetch-client` sor, 7. fejezet `CFA4_FETCH_BIN` és `SCHEMA_VERSION == 18`, AC-10 „v16”). | Egy külön docs-PR, külön jóváhagyással (a jóváhagyott fő terv módosítása), előzményjegyzettel; a #34 zár tiszteletben tartásával. | docs-PR | elfogadva (István, 2026-12-13 16:11) | sor: 1, 20, 31, 37, 57, 70, 71, 87 |
| **DP-9** | Az F3.3 (#441) és az F3.4 (#650) a D-10 jóváhagyása után olvadt be; az F3 a 3.2 után táblázat nélkül folytatódott. | Utólagos tudomásulvétel: a két szelet tartalma egyezik az 5.4 és 5.7 szövegével; **az F3.5-öt ne kezdjük el ennek a táblázatnak a jóváhagyása előtt**, és a #34 zár alatt a kódfejlesztés külön engedélyt kér. | folyamat | elfogadva (István, 2026-12-13 16:11) | – (folyamat; 5. szakasz) |
| **DP-10** | A speech-letöltés saját leírója/hostlistája (`download:hf-openai-whisper`, HF CDN-hostok), a helyi TLS-tesztszerver, a kérésszámláló korlátok (5.5) és a fejléc-teszt: melyik szelet, és kell-e most? | Javasolt sorrend a jóváhagyás után: F3.2b (keményítés, DP-1/2/5) → F3.6 (helyi TLS-tesztszerver) → F3.5 (jóváhagyó ablak, `external.fetch.run`, naplóíró, számlálók). A HF-hostlista kézi, jelölt futtatással külön. | sorrend | elfogadva (István, 2026-12-13 16:11) | sor: 32, 33, 43, 44, 69, 72 |

Megjegyzés (nem [ellentmondás]): a DP-1 szövege az `ETXTBSY`-ismétlést (5.1/2b) nem nevezi meg, csak a `env_clear`, csoport, SIGINT→SIGKILL, privát munkakönyvtár tételeket; az ismétlés a FINAL 5.1/2b sorában „DP-1” jelzéssel szerepel. A DP-9-hez a 3. szakaszban nincs sor, a folyamati tartalma az 5. szakaszban van.

#### 8.2 DP-11 – DP-21 (István döntései, 2026-12-13 20:39–20:44)

Ezek a két forrás egyesítéséből adódó, a DP-1–DP-10 által le nem fedett pontok. Egyik sem módosítja a DP-1–DP-10 szövegét vagy állapotát. A #23 (HF-hostlista) nem kapott új DP-t, mert a DP-10 lefedi. István 2026-12-13 20:39–20:44 között mind a tizenegyet eldöntötte: az „Állapot” oszlop az elfogadás idejét, a „Javaslat” oszlop az eredeti javaslatot és a döntés szövegét mutatja. A döntések végrehajtása külön engedélyt és (repóírásnál) a kijelölt szereplő munkáját igényli; ez a fájl kódfejlesztésre nem ad felhatalmazást (a #34 zár nyitva).

| DP | Kérdés | Javaslat | Hatás / hatókör | Állapot | Érintett sorok (3. szakasz) |
|---|---|---|---|---|---|
| **DP-11** | F4: a terv 8. fejezete szerint a forrás „látszik a Project panel metaadatában”; a main-en az eredet csak az import-párbeszéd „Show origins” listájában látszik (táblázat #41). | **Eredeti javaslat:** A kódot igazítani: kis Qt-szelet, a Project panel metaadat-nézete az `external.list` alapján mutassa a szolgáltatót, a revíziót és a fájlnevet. Ha István a párbeszéd listáját elégnek tartja, az F4 sort kell módosítani (tervszöveg). <br>**Döntés (István):** a kód igazodjon a tervhez, Qt-szelet az `external.list` alapján jelenítse meg az F4-forrást a projektpanelen. | kód (Qt) – külön fejlesztési engedéllyel (#34) | elfogadva (István, 2026-12-13 20:39) | sor: 95 |
| **DP-12** | F4: a Qt-teszt (`test_qt_external_import.py`) `FakeEngine`-t használ, a terv kilépési kapuja valódi motoros tesztet kér (táblázat #42). | **Eredeti javaslat:** Új Qt-teszt a valódi `cfa4-cli serve` ellen az `external.import` és az `external.list` útra, a `test_qt_gui.py` mintájára; a FakeEngine-teszt kiegészítésként marad. <br>**Döntés (István):** új F4 Qt-teszt a valódi `cfa4-cli serve` ellen; a FakeEngine-es teszt maradhat. | kód (teszt) – külön fejlesztési engedéllyel (#34) | elfogadva (István, 2026-12-13 20:39) | sor: 96 |
| **DP-13** | F4: az `external.import` parancsnak nincs menüútja (`menu: &[]`), a Qt maga szúrja be a File menübe; az Agents DoD menüutat kér (táblázat #43). | **Eredeti javaslat:** Az `external.import` `CommandSpec`-je kapjon `File` menüutat, és a Qt a regiszterből vegye át, hogy a parancsregiszter és a menü egy forrásból jöjjön. <br>**Döntés (István):** az `external.import` kapjon `File` menüutat a regiszterben, és a Qt onnan olvassa. | kód (kis) – külön fejlesztési engedéllyel (#34) | elfogadva (István, 2026-12-13 20:40) | sor: 97 |
| **DP-14** | A három kapcsoló (`external.network.enabled`, `external.download.enabled`, `external.providers.<id>.enabled`) sima `prefs.set`-tel bármely vezérlő klienstől (MCP, CLI, vezérlőcsatorna) állítható, nem `human_only` (táblázat #26). Ki állíthatja őket? | **Eredeti javaslat:** Csak a GUI saját, felhasználói gesztushoz kötött útja állíthassa (R5.12 szerint `human_only`); a megvalósítás módját (külön `human_only` parancs vagy kulcsszűrés a `prefs.set`-en) a fejlesztő javasolja; a terv 5.4 pontja mondja ki. Az R5.12 hatókörének értelmezése (a kapcsoló „emberi döntés”-e) Istváné. <br>**Döntés (István):** a három kapcsoló `human_only` legyen, és a terv 5.4 mondja ki. | kód + tervszöveg | elfogadva (István, 2026-12-13 20:41) | sor: 41 |
| **DP-15** | Az `external.log` ügynöknek, MCP-nek és CLI-nek is olvasható (a naplóban URL-ek vannak, amelyek az érdeklődést mutatják); a terv ezt nem mondja ki (táblázat #33). | **Eredeti javaslat:** Az olvasás legyen a GUI-ra korlátozva (a Beállítások ▸ Napló oldal F3.5-ben), és az 5.7/4 mondja ki; ha István az ügynöki olvasást megtartaná, azt a terv kifejezetten írja le. <br>**Döntés (István):** az `external.log` olvasása csak a GUI-é legyen, és a terv 5.7 mondja ki. | kód + tervszöveg | elfogadva (István, 2026-12-13 20:42) | sor: 59 |
| **DP-16** | A napló az URL-ből levágja a userinfót, a terv ezt nem írja (a 0600/0700 jogok már a DP-8 listájában szerepelnek) (táblázat #32). | **Eredeti javaslat:** Az 5.7/3 pontba a userinfo-levágás is kerüljön be; a DP-8 szövege változatlan marad, a kiegészítés a docs-PR-ba külön jóváhagyással kerülhet. <br>**Döntés (István):** a terv 5.7/3 mondja ki a userinfo levágását; a DP-8 docs-PR-ban. | tervszöveg (docs-PR, külön jóváhagyással) | elfogadva (István, 2026-12-13 20:42) | sor: 57 |
| **DP-17** | Az F4 import bemeneti korlátairól a terv nem szól: 32 MiB fájl, 2 000 000 szó, 256 beszélő, 10⁶ s; oEmbed-JSON-nál `version == "1.0"` és érvényes `type` (táblázat #40). | **Eredeti javaslat:** A korlátok kerüljenek az F2–F6 terv F4 részébe (az R1.14a szerint md-ben, jóváhagyással). <br>**Döntés (István):** az F4 bemeneti korlátai a mostani értékekkel kerüljenek a tervbe; a DP-8 docs-PR-ban. | tervszöveg (docs-PR) | elfogadva (István, 2026-12-13 20:43) | sor: 94 |
| **DP-18** | A #335 leírása az „F3 felmérés 2. fejezetére” hivatkozik, de ez a felmérés md-fájlként a repóban nincs meg (az F2–F6 terv 4. fejezete és 9.3 pontja előírja) (táblázat #51). | **Eredeti javaslat:** A fejlesztőtől kell kérni a fájl helyét; ha nincs, rögzíteni, hogy a jóváhagyott DP-1–DP-10 táblázat (és ez az összevont fájl) pótolja, és a #335 hivatkozását ennek megfelelően jegyezni. <br>**Döntés (István):** a hiányzó F3-felmérést az összevont táblázat pótolja; az F3.5-től a felmérés md kötelező a kód előtt. | folyamat (docs-PR, ha fájl kerül be) | elfogadva (István, 2026-12-13 20:43) | sor: 100 |
| **DP-19** | A #34 zár nyitva van, de nincs benne a coordination 130–132. sora szerinti „Átadva: session_<régi> → session_<új> …” sor, miközben a zárat nyitó (`…CLBSDAPL…`) és a munkát végző (`…CK7eivJw…`) session más. | **Eredeti javaslat:** A #34-be kerüljön átadási sor a két session azonosítójával, a D-10 feltétellel és a DP-1–DP-10 jóváhagyásával. Hogy a két session ugyanaz a munkafolyamat-e, a repóból nem dönthető el [nyitott]. <br>**Döntés (István):** a Javító mester írjon „Átadva:” sort a #34-be. Tartalma: a két munkamenet (…CLBSDAPL…, …CK7eivJw…) és az F3.5 feltétele (az összevont táblázat jóváhagyása és a felmérés md). | folyamat (issue-komment: repóba írás, csak István kérésére) | elfogadva (István, 2026-12-13 20:44) | – (folyamat; 5. szakasz) |
| **DP-20** | A #442 szerint a #441 a 26. köteggel (#660) olvadt be, a #496 szerint a #495 szintén; valójában a #441 a 21. köteggel (#515, 2026-12-12 00:06), a #495 a 22. köteggel (#545, 2026-12-12 01:08). | **Eredeti javaslat:** A gazda fűzzön javító kommentet a két issue-hoz (#441 → köteg 21, #515; #495 → köteg 22, #545). <br>**Döntés (István):** a Javító mester tegyen helyesbítő kommentet a #442-be (#441 → köteg 21, #515) és a #496-ba (#495 → köteg 22, #545). A gazda szövegét nem írja át. | folyamat (issue-komment: repóba írás, csak István kérésére) | elfogadva (István, 2026-12-13 20:44) | – (folyamat; 5. szakasz) |
| **DP-21** | Egyik PR- vagy Gazda-leírásban sincs István szó szerinti jóváhagyása (R1.2a); a köteg-leírások („mehet”, „jóváhagyott feladatsor”) közvetett hivatkozások, és a D-10 feltétele nem szerepel bennük. | **Eredeti javaslat:** A köteg- és Gazda-leírásokban szerepeljen István szó szerinti jóváhagyása és ideje; feltételes jóváhagyásnál (mint a D-10) a feltétel ellenőrzése az indítás előtt. <br>**Döntés (István):** docs-PR egészítse ki a `docs/coordination.md`-t. Minden Gazda-issue és kötegleírás szó szerint, dátummal idézze István jóváhagyását és az ellenőrzött döntési feltételeket; idézet nélkül nincs beolvasztás. | folyamat | elfogadva (István, 2026-12-13 20:44) | – (folyamat; 5. szakasz) |

---

### 9. Javítandó sorok: javasolt lépések egy-egy mondatban (csak ajánlások; 11 sor)

- **6. sor** (FINAL 5.1/2b; új #3): a `run_with` és a `query_with` indítsa a `cfa4-fetch`-et saját folyamatcsoportban (`process_group(0)`), `ETXTBSY`-ismétléssel, legalább a külső kérésekre (DP-1).
- **8. sor** (FINAL 5.1/3; új #4): külső kérésnél `env_clear()`, és csak a `LANG`/`LC_ALL` (esetleg az `SSL_CERT_FILE`/`SSL_CERT_DIR`) menjen át (DP-1).
- **9. sor** (FINAL 5.1/3b; új #5): `allowed_hosts`-os (külső) kérésnél a `cfa4-fetch` hagyja figyelmen kívül a proxy-változókat, és a sandbox csak a 443-at engedje; a modell-letöltés proxy-képessége külön, a tervben rögzített kivétel legyen (DP-2).
- **10. sor** (FINAL 5.1/3c; új #6): a motor hozzon létre privát 0700-s HOME/TMPDIR/munkakönyvtárat, és futás után törölje; ha a szöveg egyszerűsítését választod, az tervmódosítás (DP-1).
- **12. sor** (FINAL 5.1/4b; új #9): a `oembed::normalize` korlátozza a normalizált mezők összméretét úgy, hogy a válaszsor beférjen a 64 KiB-os `MAX_LINE`-ba, vagy a `query_with` a záró sorra magasabb határt engedjen (DP-1).
- **15. sor** (FINAL 5.1/5b; új #11): a `query()`, illetve az F5 letöltési útja ne adhassa át a `--unprotected`-et; a kapcsoló csak a modell-letöltésre éljen (DP-5; a táblázatban az 5.1/5b és az AC-3 sor ugyanaz a hiba).
- **19. sor** (FINAL 5.1/7; új #13): megszakításkor és időtúllépéskor SIGINT a csoportnak, 5 s után SIGKILL; ha a terv egyszerűsítését választod, az külön tervmódosítás (DP-1).
- **82. sor** (FINAL §4 – AC-3 Önlezárás nélkül nem kapcsolódik; új #11): a `query()`, illetve az F5 letöltési útja ne adhassa át a `--unprotected`-et; a kapcsoló csak a modell-letöltésre éljen (DP-5; a táblázatban az 5.1/5b és az AC-3 sor ugyanaz a hiba).
- **95. sor** (új #41): a Project panel metaadat-nézete mutassa az `external.list` eredetét (DP-11, elfogadva 20:39: a kód igazodjon a tervhez).
- **96. sor** (új #42): valódi `cfa4-cli serve` elleni Qt-teszt kell az importra és az `external.list`-re (DP-12).
- **97. sor** (új #43): az `external.import` `CommandSpec`-je kapjon menüutat (`File`), hogy a regiszter és a Qt menü egy forrásból jöjjön (DP-13).

Elfogadható pontosítások (a tervszöveget kell a kódhoz igazítani, külön jóváhagyással, a DP-8 docs-PR-ban): 1, 11, 13, 20, 22, 28, 62, 70, 87. Tervhiányok: a 41. sor (DP-14), az 57. sor (DP-8: 0600/0700, DP-16: userinfo), az 59. sor (DP-15) és a 94. sor (DP-17). A 100. sor ([nyitott]) a DP-18 szerint rendeződik: a hiányzó F3-felmérést az összevont táblázat pótolja. A 33. sor (HF-hostlista) a DP-10 része, besorolása „még nem megvalósított (DP-10)”. A DP-11–DP-21 állapota: elfogadva (8.2 szakasz); a végrehajtás a 12. szakaszban.

---

### 10. Ellenőrzési adatok és korlátok

#### 10.1 A FINAL-1.0 ellenőrzési adatai és korlátai (idézve, 5d1e993-ra)

- `main`: `5d1e9936b5fb8f45af08aed0d2e0ce50ecfd52e0`, 2026-12-13 11:25:18 CET. A fájlokat ezen a SHA-n olvastam (`getFileContents ref=SHA`).
- Teljesen elolvasott fájlok: `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` (5., 7., 8. fejezet, a 0–3., 4.2, 4.5, 9., 10. fejezet vonatkozó részei), `apps/cfa4-fetch/src/main.rs`, `crates/fetch-client/src/{lib,policy,oembed}.rs`, `crates/engine/src/external_import.rs`, `crates/fetch-client/README.md`, `crates/external/README.md`, `crates/account-client/README.md`.
- Részben olvasott fájlok: `external_log.rs` (1–150. sor), `external_prefs.rs` (1–140. sor).
- Szelektíven (keresés, kijelölt részek) olvasott fájlok: `commands.rs`, `security.rs`, `format/src/lib.rs`, `fixtures.rs`, `xtask/src/main.rs`, `sandbox/profile.rs`, `speech/Cargo.toml`, `engine/Cargo.toml`, `threat-model.md`, `control-protocol.md`, `project-files.md`, `descriptor.rs`, `project/src/external.rs`, `confinement.rs`, `fetch-client/src/tests.rs` (tesztnevek).
- **Nem ellenőriztem:** build, tesztfuttatás, a CI-állapot, a Qt-kód tényleges viselkedése, a teljes hívási gráf (a „más `run`/`query` hívó nincs” és „az `append`-nek nincs író hívója” állítás a GitHub kódkeresésre és a PR-leírásokra épül, ami nem teljes körű).
- A GitHub `merge_commit_sha` értékei köteg-beolvasztások miatt több PR-nál azonosak (#335/#337: `b1e574a7`; #299/#650: `6122a864`); a PR-számok és a `merged_at` időpontok a mérvadók.
- A tárolóban semmi nem módosult: csak olvasó hívások (`getBranch`, `getFileContents`, `getGitTree`, `getPullRequest`, `listPullRequestFiles`, `searchPullRequests`, `searchIssues`, `searchCode`, `getIssue`, `listIssueComments`).

#### 10.2 Az új audit ellenőrzési adatai és korlátai (05dcbbb)
- Módszer: friss, sekély `git` klón (`/workspace/cfa4ed-d10`), `gh pr view/diff`, `gh issue view`, `gh api` (csak GET). A klónt `git fetch origin main` és `git ls-remote origin refs/heads/main` ellenőrizte (2026-12-13 20:26 CET: `05dcbbb…`, változatlan).
- Teljesen elolvasott tervek és PR-ok: lásd az 1.2–1.3 szakaszt (a #335, #411, #441, #650, #299, #337, #495 teljes diffje, leírása, kommentjei, review-i és CI-ja).
- A `5d1e993..05dcbbb` különbséget `git diff --stat`-tal néztem; a hivatkozott fájlok közül csak a `commands.rs` (+1 sor a 4146. sorban), az `xtask/src/main.rs` (+8/−1), a `docs/control-protocol.md` (143. sor), a `python/cfa4_qt/main_window.py` és az `account-client/src/lib.rs` (+2 sor a 277. sorban, `pub mod pkce;`) változott; az EXTERNAL-SOURCES tervfájlok nem.
- Nem futtattam buildet, tesztet, CI-t. A kódállítások kódolvasáson alapulnak; a FINAL állításait a GitHub kódkeresésen alapuló részekkel együtt vettem át (lásd 10.1), azokat nem ellenőriztem újra teljes hívási gráfon.
- Az István-jóváhagyások, amelyekre hivatkozom, a repóbeli idézetek (F2–F6 terv, DONTESEK) és a FINAL-1.0 fejléce; a 16:11-es jóváhagyás szövege a /workspace-fájlban van, nem a repóban.
- A két forrásfájlt nem módosítottam.

---

### 11. Ami nem F3, de a kontextushoz tartozik (FINAL 8. fejezet; a #750 állapota frissítve)

- **F2 (jogi kapu):** `data/external-providers/` nincs; a SZOLGALTATOLISTA a jelöltmag (D-6, D-7, D-8).
- **F4:** az S0-import beolvadt (#299); az F4 független az F3-tól (V-8).
- **F5:** nem indult; nulla leírónál nem indul.
- **F6:** blokkolt a PG-4-ig (D-11). Nem érintettem.
- **A1/A2:** A1 (#337) és A2.1 (#495) bent; A2.2 (#750) 2026-12-13 17:43-kor beolvadt (köteg 28, #839; István 20:38 szerint ez az érvényes állapot), az A2.3 (#842) nyitott; a Broker a D-5 szerint blokkolt.
- **#34:** a fejlesztési zár nyitva; ezen az elemzésen nem változtattam.


---

### 12. Végrehajtási csomag

Csak csoportosítás és javaslat; ez a fájl semmit nem hajt végre. Minden tétel külön engedélyt igényel, a repóírásnál István kifejezett kérését. A #34 zár nyitva.

#### 12.1 docs-PR
Tartalom: **DP-8** (a fő terv elavult szövegei, lásd 7.2, benne az 5.7 0600/0700 jogai), **DP-16** (az 5.7/3 mondja ki a userinfo levágását), **DP-17** (az F4 bemeneti korlátai a mostani értékekkel a tervben), **DP-21** (a `docs/coordination.md` kiegészítése: minden Gazda-issue és kötegleírás szó szerint, dátummal idézze István jóváhagyását és az ellenőrzött döntési feltételeket; idézet nélkül nincs beolvasztás).
- **Javaslat: két külön docs-PR.**
  - **docs-PR A (tervszöveg):** DP-8 + DP-16 + DP-17. Mindhárom a CFA4-VIDEO-EXTERNAL-SOURCES-001 tervfájljait érinti, és a DP-8 már engedélyezett docs-PR (István, 16:11).
  - **docs-PR B (folyamat):** DP-21. A `docs/coordination.md` minden projekt közös koordinációs szabálya, nem csak az EXTERNAL-SOURCES tervé; a módosítása más projektek munkameneteit is érinti, ezért külön átnézést és külön jóváhagyást érdemel.
- Miért jobb a kettéválasztás: a két PR hatóköre, érintett fájlja és jóváhagyója más (tervszöveg vs. közös folyamatszabály), és egy visszavonás vagy javítás nem akadályozza a másikat. Ha István egyetlen PR-t szeretne, az is lehetséges, de a koordinációs szabály változása így a tervszöveg-javítások sorsához kötődne.
- A DP-4, DP-7 és a DP-1/DP-2/DP-3/DP-5 tervszöveg-része szintén a fő tervet érinti; ezek bekerülhetnek a docs-PR A-ba, ha István így dönt (nem soroltam be külön).

#### 12.2 Repóírás kommentként (a Javító mester végzi, csak István kifejezett kérésére)
- **DP-19:** a Javító mester írjon „Átadva:” sort a #34-be. Tartalma: a két munkamenet (…CLBSDAPL…, …CK7eivJw…) és az F3.5 feltétele (az összevont táblázat jóváhagyása és a felmérés md).
- **DP-20:** a Javító mester tegyen helyesbítő kommentet a #442-be (#441 → köteg 21, #515) és a #496-ba (#495 → köteg 22, #545). A gazda szövegét nem írja át.

#### 12.3 Kódszeletek (külön fázisengedélyre várnak)
- **DP-1:** folyamatkezelés keményítése külső kérésekre (`env_clear`, folyamatcsoport + `ETXTBSY`-ismétlés, SIGINT→SIGKILL, privát munkakönyvtár, oEmbed-összhatár); a stderr-pont és a 64 KiB/1 MiB határ a tervben igazodik.
- **DP-2:** külső (`allowed_hosts`-os) kérésnél a proxy tiltása.
- **DP-3:** külső letöltésre 120 s haladás nélküli időtúllépés, paraméterezve (a modell-letöltés 300 s marad).
- **DP-5:** külső kérésnél a `--unprotected` ne legyen átadható.
- **DP-11:** Qt-szelet, az F4-forrás megjelenítése a projektpanelen az `external.list` alapján.
- **DP-12:** új F4 Qt-teszt a valódi `cfa4-cli serve` ellen (a FakeEngine-es teszt maradhat).
- **DP-13:** az `external.import` `File` menüútja a regiszterben, a Qt onnan olvassa.
- **DP-14:** a három kapcsoló `human_only` (a terv 5.4 szövegével együtt).
- **DP-15:** az `external.log` olvasása csak a GUI-é (a terv 5.7 szövegével együtt).

**Javasolt sorrend a DP-10 szerint:** F3.2b (keményítés: DP-1, DP-2, DP-5; ide illik a DP-3 külső letöltési időtúllépése is) → F3.6 (helyi TLS-tesztszerver) → F3.5 (jóváhagyó ablak, `external.fetch.run`, naplóíró, számlálók). A HF-hostlista kézi, jelölt futtatással külön.
- Az F4-hez tartozó DP-11, DP-12, DP-13 a DP-10 sorrendjében nem szerepel (az F4 nem F3-szelet); javaslat: az F3.2b-vel párhuzamosan vagy utána, külön fázisengedéllyel.
- A DP-14 és a DP-15 a kapcsolókhoz és a naplóhoz kötődik; javaslat: a DP-15 az F3.5 napló-részével együtt, a DP-14 az F3.2b után, de mindkettő külön fázisengedéllyel.
- Előfeltétel az F3.5-höz (DP-9, DP-18, DP-19): az összevont táblázat jóváhagyása és a felmérés md.
