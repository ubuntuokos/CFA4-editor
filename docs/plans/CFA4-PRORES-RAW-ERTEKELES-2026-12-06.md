# Jóváhagyásra: a ProRes RAW dekóder bekötésének értékelése

Ez nem kerül PR-ba, és nem terv: értékelés és ajánlás. Ha István dönt, a döntés után kerül a docs/camera-raw.md-be és a CFA4-PROCODEC-002 11.4-es sorába (R1.14a szerint előbb jóváhagyás).

Jelölés: **[E]** ellenőrzött elsődleges forrásból, ebben a munkamenetben; **[K]** következtetés; **[?]** nem ellenőriztem.
Források: FFmpeg git-tagek n8.0, n9.0.2, n9.1 (`libavcodec/prores_raw.c/.h`, `vulkan_prores_raw.c`, `Makefile`, `Changelog`, `allcodecs.c`, `isom_tags.c`, `libavutil/pixfmt.h`, `hwcontext_vulkan.c`), crates.io-index, a CFA4-editor repó (main, `cc0cf1b1`).

## 1. Röviden

1. A javaslat tényállításai az FFmpeg-oldalon nagyrészt igazak, a CFA4-oldalon nem illenek a szabályainkhoz: a példakód `ffmpeg-next`-et és `unsafe`-ot használ, a repóban viszont egyetlen FFmpeg-kötés van (`cfa4-ffmpeg`, rsmedia/rsmpeg), és `unsafe` csak a `crates/platform`-ban lehet.
2. **Ajánlás: az 1. út, de a meglévő `cfa4-ffmpeg`/`cfa4-route` útvonalon, nem `ffmpeg-next`-tel.** A natív Rust port (2. út) később, külön döntéssel, mert a repó szabályai megengedik. A Vulkan-megosztás (3. út) most nem: `unsafe`-ot és Vulkan-réteget kíván, ami a repóban nincs.
3. Az, hogy a „ProRes RAW natív dekóder kihagyva, tiszta szoba miatt” (plan-proposals/procodec-raw-sorrend-2026-11-28.md 2. pont) nem áll összhangban a repó szabályaival, lásd 4. szakasz. Ezt István döntésére hagyom.
4. A „minden más réteg kész” nem egyezik a repóval: debayer csak a `crates/dng`-ben van (CPU, DNG-hez), `PixelData`-ban nincs Bayer-típus, és nincs Vulkan-függőség a `Cargo.toml`-ban (5. szakasz).

## 2. Mi igaz a javaslatból

| Állítás | Állapot |
|---|---|
| FFmpeg 8.0 óta van `prores_raw` dekóder és Vulkan hwaccel | **[E]** Changelog (n8.0, n9.1) „ProRes RAW decoder”, „ProRes RAW Vulkan hwaccel”; a `Makefile`-ban `CONFIG_PRORES_RAW_DECODER`, `…_VULKAN_HWACCEL` n8.0-ban, n9.0.2-ben és n9.1-ben is |
| „FFmpeg 9.0-s verzió” tartalmazza | **[E]** n9.0.2 és n9.1 tartalmazza; a CFA4 jelenlegi pinje 9.1 (`packaging/ffmpeg-version.env`), a 9.0.2 már nem cél |
| Kimenet Bayer, RGGB 16 bit | **[E]** a kód egyetlen pixelformátumot használ: `AV_PIX_FMT_BAYER_RGGB16` (LE gépen `…16LE`), 16 bites, egy sík |
| Konténer `aprn`/`aprh` | **[E]** `isom_tags.c`: `aprn` = ProRes RAW, `aprh` = ProRes RAW HQ; a parser a profilt is beállítja |
| `ffmpeg-next = "9.0"` létezik | **[E]** crates.io-index: 9.0.0 és 9.1.0 kiadva, nincs visszavonva |
| Vulkan compute gyorsítás, `AV_PIX_FMT_VULKAN` kimenet | **[E]** a hwaccel `.p.pix_fmt = AV_PIX_FMT_VULKAN`, `VK_QUEUE_COMPUTE_BIT`; két compute shader (dekódolás + IDCT); a Vulkan-képforma a Bayer RGGB16-ot `VK_FORMAT_R16_UNORM` egy síkra képezi |
| `lowres` fél/negyed felbontáshoz | **Nem igaz [E]**: a `prores_raw.c`-ben nincs `lowres`/`max_lowres`, a dekóder nem támogatja. A javaslat kommentelt sora hatástalan és `unsafe` |
| „Golomb-Rice / Exp-Golomb, tile-onként párhuzamos, 4 sík interleave” | **Részben [E]**: vannak `ff_prores_raw_{dc,ac,rn,ln}_cb` kódtáblák és csempék, a dekóder slice- és frame-szálas; az IDCT közvetlenül Bayer-pufferbe ír (`idct_put_bayer`), külön interleave-lépés nincs. A bitfolyam pontos leírását nem vezettem le **[?]** |
| A dekóder „visszafejtett” | **[?]** nem ellenőriztem; Apple nem publikált bitfolyam-specifikációt (docs/camera-raw.md is ezt írja) |

Extra, ami a javaslatból hiányzik **[E]**: a dekóder minden képkockához `AVRawColorParams` oldaladatot csatol (fehérszint, `wb_red`, `wb_blue`, `gain`, `wb_cct`). Ez nélkül a debayer után a színek hibásak lennének; az adaptertől ezt is át kell vinni.

## 3. Licenc és szabályok

- **Licenc [E]:** `prores_raw.c`, `prores_raw.h`, `vulkan_prores_raw.c` és a n8.0-s `prores_raw.comp` fejléce LGPL-2.1-or-later (Paul B Mahol, Lynne). GPL-3-kompatibilis (R3.1). A n9.1-es shader-fájlok nevét és fejlécét nem tudtam letölteni **[?]**; a Vulkan-hwaccel `.c` fejléce LGPL. A segédfájlokat (`proresdsp.c`, `proresdata.c`, ahonnan az IDCT jön) fájlonként külön kell ellenőrizni (platform.md: FFmpeg-átvétel előtt fejlécellenőrzés).
- **1. út (FFmpeg bekötése):** a repó szabálya szerint az FFmpeg dinamikusan linkelt GPL-3 build, a `cfa4-ffmpeg` crate-en át, másolt FFmpeg-forrás nélkül, a `cfa4-route` routeren át, hívó nem hív hátteret közvetlenül (R5.2, platform.md Media backends, ADR 0005). Ez teljesen megfelel. Az `ffmpeg-next` ezzel szemben **második kötés [K]**: nincs a `Cargo.toml`-ban (`rsmedia`, `rsmpeg`, `rusty_ffmpeg` van, vendorolva), a `cargo deny` licencét és az ADR 0005-öt újra kellene nyitni, és a példa `unsafe`-ja tilos (R2.3). Az `ffmpeg-next` licencét nem ellenőriztem **[?]**.
- **2. út (natív Rust port):** a docs/rules/assets.md §2 szerint meglévő implementáció portolása megengedett, ha a licenc engedett és a docs/licensing.md §5 átvett-kód nyilvántartásba sor kerül; a docs/camera-raw.md eleve „port of the FFmpeg decoder”-t ír a ProRes RAW-ra (11.4, 30–50 óra). Precedens: `crates/dv`, `realvideo`, `realaudio`, `cavs` mind LGPL FFmpeg-portok, „owner-approved exception” jelzéssel (licensing.md). Tehát a port szabálytalan nem, de **tulajdonosi kivétel-jóváhagyás kell**, mint azoknál.
- **Kockázat [?]:** Apple ProRes RAW-ra vonatkozó szabadalmi vagy jogi igényt nem vizsgáltam; az FFmpeg LGPL-je a szerzői jogot fedi, a szabadalmat nem.
- **3. út (Vulkan megosztás):** az `AVVulkanDeviceContext`-nek a saját `VkInstance`/`VkDevice` átadása nyers mutatókat jelent: `unsafe` kell, ami csak a `crates/platform`-ban engedett (R2.3), a `cfa4-ffmpeg` pedig explicit `unsafe`-mentes. Az FFmpeg-API ezt a célt támogatja **[?]** (ebben a munkamenetben nem olvastam a `hwcontext_vulkan.h`-t). A shader (`.comp`) kiemelése SPIR-V-be újabb átvétel (nyilvántartás + fejlécellenőrzés), és a shader az FFmpeg saját pufferleíróira (push constant, device address, csempe-tábla) épül **[K]**, vagyis a kiemelés nem egy fájl, hanem a `vulkan_prores_raw.c` logikájának újraírása.

## 4. A tiszta szoba ellentmondás

A procodec-raw-sorrend-2026-11-28.md úgy indokolja a kihagyást, hogy az FFmpeg táblái „a tiszta szoba szabály miatt (AGENTS.md §2) nem olvashatók és nem portolhatók”. A repóban:
- az AGENTS.md §2 a „soha ne omoljon össze”; a tiszta szoba a `docs/rules/assets.md` §2, és az **Adobe**-kódra vonatkozik (R4.1, R4.6);
- ugyanott: portolás megengedett engedélyezett licenc + nyilvántartás mellett;
- a PROCODEC-002 11.0 és a camera-raw.md éppen azt mondja, hogy a ProRes RAW az első natív formátum, mert van LGPL dekódere.

Vagyis a három dokumentum ütközik. **[K]** A javaslat (md) indoka a szabályok szerint nem tartható; a döntést (kihagyás vagy port) a tulajdonos hozhatja, R0.2 szerint újabb döntés felülír régebbit.

## 5. Kimenet, adapterprotokoll, debayer, Vulkan-megjelenítés

- **Kimenet [E]:** egy síkú 16 bites Bayer RGGB, 65535-re normalizálatlan: a fehérszint az oldaladatban van.
- **Adapterprotokoll (11.1) [E repó]:** a `crates/rawadapter` host `PixelData::Rgb16` képkockát vár (az adapter debayerel/dekódol); Bayer-kimenet nincs benne. A protokoll csöveken visz át (nincs megosztott memória, ADR 0001).
- **Debayer [E repó]:** csak `crates/dng/src/demosaic.rs` (DNG, CPU). `PixelData`-ban nincs Bayer-változat. Következmény **[K]**: akár az 1., akár a 2. út előtt kell vagy (a) egy `PixelData::Bayer16` + CFA-minta + fehérszint/WB-metaadat a `cfa4-frame`-ben és a debayer újrahasznosítása a `crates/dng`-ből, vagy (b) a ProRes RAW dekóder kimenetét az FFmpeg-rétegen belül a `dng` demosaicjével RGB16-ra alakítani, és a már működő `Rgb16` úton adni tovább. (b) kisebb.
- **Vulkan/Qt6 megjelenítés [E repó]:** a `Cargo.toml`-ban nincs Vulkan-, wgpu- vagy ash-függőség; a Qt GUI a motort `cfa4-cli serve`-en át hajtja, tehát a képkocka folyamatok között vándorol. Ezért a 3. út (közös `VkDevice`) a mai architektúrában nem értelmezhető **[K]**; GPU-tól a képkockák CPU-ra olvasódnak vissza.
- **Teljesítmény [?]:** nincs mérésem; a referenciagépen (docs/development/reference-machine.md) mérni kell, mielőtt a Vulkan-út megéri a bonyolultságot (R5.5 teljesítménykapu). A CPU-dekóder slice- és frame-szálas **[E]**.

## 6. A jelenlegi FFmpeg-build

- `scripts/dev/build-ffmpeg.sh` Vulkant akkor kapcsol be, ha a Vulkan-fejlécek ≥ 1.4.317 és van `glslc` **[E repó]**; a Vulkan-hwaccel ekkor várhatóan elérhető, de a CFA4 előre fordított 9.1-es buildjében (`ffmpeg-9.1-cfa4-1`) megvan-e, nem ellenőriztem **[?]**. Egy parancs eldönti: `ffmpeg -decoders | grep prores_raw`, `ffmpeg -hwaccels`.
- A CPU-dekóder (`prores_raw`) Vulkan nélkül is fordul **[K]** (a Vulkan-hwaccel csak `CONFIG_…_VULKAN_HWACCEL` mögött).
- A `crates/ffmpeg` még `rsmedia`-ra támaszkodik, amely Bayer képformátumot nem ismer **[K]** (a `crates/media`/`ffmpeg` kódjában nincs Bayer-kezelés); a `rsmpeg` közvetlen hívása kell az `AV_CODEC_ID_PRORES_RAW`-hoz és az oldaladathoz.

## 7. Ajánlás és sorrend

**A. Most (alacsony kockázat):** ProRes RAW az FFmpeg-úton, `cfa4-ffmpeg` + `cfa4-route`:
1. mintafájl-ellenőrzés: kell valódi `aprn`/`aprh` klip, István szállítaná, vagy ffmpeg-gel nem generálható (kódoló nincs) **[E: nincs `prores_raw` kódoló az FFmpegben, csak dekóder]**, tehát a teszthez külső minta kell;
2. `cfa4-ffmpeg` bővítése: a RAW-klip Bayer16 + `AVRawColorParams` kinyerése (`rsmpeg`-en át, `unsafe` nélkül);
3. a Bayer16 → RGB16 a `crates/dng` demosaicjével (vagy `PixelData::Bayer16` külön döntéssel), a metaadat a 11.1-es `RawClip` útján;
4. oracle-teszt a pinelt ffmpeg CLI-vel (ez már a repó szabálya).

**B. Később, külön döntéssel:** natív Rust port (11.4, 30–50 óra) tulajdonosi kivétellel és nyilvántartással, ha FFmpeg nélküli telepítés is kell.

**C. Nem javaslom most:** `ffmpeg-next` második kötésként; közös Vulkan-eszköz; a shader kiemelése.

## 8. Döntés kell Istvántól

1. Az 1. út (FFmpeg a `cfa4-ffmpeg`-en át, `ffmpeg-next` nélkül) mehet-e, és a ProRes RAW kikerüljön-e a „kihagyva” állapotból?
2. A natív port (2. út) szóba jöhet-e később mint tulajdonosi kivétel?
3. Tisztázzuk-e a tiszta szoba indoklást (4. szakasz), és a RAW-sorrend md-ből vegyük-e ki?
4. Mintaklip (`aprn`/`aprh`) szállítható-e?

Ellenőrizetlen, de fontos: az Apple-szabadalmi helyzet, a n9.1 shader-fájlok fejléce, az előre fordított FFmpeg Vulkan-támogatása, a teljesítmény.
