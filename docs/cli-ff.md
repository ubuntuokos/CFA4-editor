# `cfa4-cli ff`: ffmpeg-kapcsolók leképezése (FF-0)

**Állapot:** FF-0 (táblázat), FF-1 (`--dry-run`), FF-2 (végrehajtás, kilépési kódok) és FF-3 (ffmpeg-orákulum teszt, `apps/cfa4-cli/tests/ff_oracle.rs`) kész.
**Terv:** [`docs/plans/OXIMEDIA-FOLLOWUP-2026-11-15.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/OXIMEDIA-FOLLOWUP-2026-11-15.md) §4 és §7 (jóváhagyva).
A táblázat a támogatott kör javaslata; a tervbe nem kerül új funkció jóváhagyás nélkül (coordination §2.10).

`cfa4-cli ff` nem az ffmpeg újraírása, hanem fordítóréteg a meglévő engine-parancsokhoz. A kapcsolókból
`file.import`, `file.newSequence` (`fromItems`) és `file.exportMedia` hívások lesznek, ugyanazon az úton, amelyet a
`cfa4-cli export` is használ. A háttérmotorokat (FFmpeg, GStreamer) a CLI nem hívja közvetlenül, csak a `cfa4-route`
routeren át (R5.2).

## Alapelvek

1. **Nem támogatott kapcsoló hiba**, nem csendes figyelmen kívül hagyás: kilépési kód 2, a kapcsoló nevével.
2. **Idő `Tick`-ben** (R5.10): az `-ss`, `-to`, `-t` szövegét egész-aritmetika alakítja `cfa4_time::Tick`-re
   (`Tick::from_rational`), f64 másodperc nélkül.
3. **Ellenséges bemenet** (R2.4): minden érték korlátos; hibás érték `Err`, nem összeomlás.
4. **`--dry-run`** kiírja az előállított engine-hívásokat JSON-ban, és nem hajt végre semmit.
5. A kapcsolók **kimenet-központúak**, mint az ffmpegben: az `-i` előtti/utáni helyzet és az utolsó fájlnév számít.

## Leképezés

Állapot: **T** támogatott, **S** szűken támogatott, **N** nem támogatott (hibaüzenettel).

| ffmpeg | CFA4-megfelelő | Áll. | Eltérés, megjegyzés |
|---|---|:-:|---|
| `-i fájl` | `file.import` `paths`, majd `file.newSequence` `fromItems` | T | Egy bemenet. Több `-i` `-map` nélkül: N (hiba). A sorozat a bemenet méretével és sebességével jön létre. |
| `-c:v kodek` | `file.exportMedia` `format` / `settings` | S | Csak a `cfa4-cli codecs` listájában szereplő, exportálható kodek; egyéb: hiba a lista említésével. |
| `-c:a kodek` | `audioCodec` (`aac`, `pcm`, `flac`, `opus`, `ac3`, `mp2`, `auto`) | T | `pcm_*` változatok egy `pcm`-re képződnek; a bitmélység külön a konténertől függ. |
| `-c copy`, `-c:v copy`, `-c:a copy` | smart-render / átcsomagolás | N | Egyelőre nem támogatott: kilépési kód 2 és hibaüzenet, nem csendes újrakódolás. A smart-render / átcsomagolás későbbi tervmódosítás (jóváhagyással). |
| `-b:v` | `bitrateKbps` (+ `bitrateMode`) | T | `k`/`M` utótag ellenőrzötten; a `vbr1Pass` módot adja. |
| `-b:a` | – | N | Még nem támogatott: kilépési kód 2 és hibaüzenet (a hangbitráta külön `audio` beállítás lenne, ha a motor ismeri; tervmódosítás kell). |
| `-crf N` | `bitrateMode: "crf"`, `crf` (0..51) | T | Ugyanaz a skála H.264/HEVC-nél; más kodeknél a CFA4 saját minőségskálája lehet (`quality` 0..100): a leképezést kodekenként a tesztek rögzítik. |
| `-preset név` | `preset` | S | Az ffmpeg sebesség-preset (`fast`, `slow`…) **nem** azonos a CFA4 export-presetjével. FF-1-ben csak az ismert export-presetek nevei fogadhatók el; az ffmpeg-nevek hibát adnak. |
| `-s WxH`, `-vf scale=W:H` | `width`, `height` | T | Csak egész, pozitív érték; `-1`/`-2` (arányőrző): FF-1-ben a bemenetből számolva, vagy N. |
| `-vf` egyéb szűrő | – | N | Csak a `scale` ismert; minden más szűrő hiba. |
| `-r tört/szám` | `fps` | S | A motor `fps`-paramétere f64; a kapcsoló racionális értéket fogad (`30000/1001`), és csak a hívás határán alakul át. Pontos racionális paraméter bevezetése FF-1-ben javaslandó (jóváhagyással). |
| `-ss idő` | `range: "custom"`, `startSeconds` / `startTime` | S | Kimeneti oldali (`-i` utáni) jelentés. A bemenet előtti `-ss` (gyors keresés) nem támogatott. Az engine `startTime`/`startFrame`/`startTimecode` formáit használjuk, nem az f64 másodpercet. |
| `-to idő`, `-t időtartam` | `endSeconds` / `endTime` | S | Mint az `-ss`; a `-t` az `-ss`-hez adva `Tick`-ben. |
| `-an` | `audio: false` | T | |
| `-vn` | hang-formátum (`wav`, `aiff`, `aac`, `flac`) | S | Csak ha a kimenet kiterjesztése hangformátum; egyébként hiba. |
| `-f formátum` | `format` | S | Az engine formátumlistája (`h264`, `hevc`, `prores`, `dnxhr`, `mxf-op1a`, `wav`…); az ffmpeg-konténernevek (`mp4`, `mov`, `matroska`) a kodek-/kiterjesztés-párosból következnek; nem leképezhető név: hiba. |
| `-y` / `-n` | felülírás engedélyezése / tiltása | T | Alapérték: meglévő kimenet esetén hiba (nem interaktív), `-y`-nal felülír. |
| `-map 0:v:N`, `0:a:N` | – | N | Még nem támogatott: kilépési kód 2 és hibaüzenet. A sávválasztás későbbi tervmódosítás. |
| `-metadata kulcs=érték` | – | N | Még nem támogatott: kilépési kód 2 és hibaüzenet. |
| `-hide_banner`, `-loglevel`, `-nostdin` | – | T | Elfogadott, hatás nélküli (szkript-kompatibilitás). Csak ez a három hatástalan kapcsoló; minden más ismeretlen hiba. |
| `-filter_complex`, `-f lavfi`, hálózati kimenet, több kimenet | – | N | Nem cél (terv §7.4). |

## Hibaüzenet-szerződés és gépi kimenet (CFA4-FF-CLI-001 §8, NY-3, NY-7)

- A hibaüzenetek, a súgó és a jelzések **angolok** és nem fordíthatók (R5.8, `docs/localization-parity.md`); a `cfa4-cli` nem olvas nyelvi környezeti változót.
- Használati hiba alakja: `cfa4-cli: ff: <kapcsoló>: <ok>`, kilépési kód 2. Egy elutasított kapcsoló (nem támogatott, hiányzó, hibás vagy túl hosszú érték) neve mindig az üzenet elején áll; a szerződést az `ff_args.rs` tesztje rögzíti. Az ok szövege javítható, a kapcsoló neve és a kód nem.
- A `--dry-run` JSON `schema_version` mezője 1; szerkezeti változás új szám és új golden-teszt.
- A `cfa4-cli help` `ff` szakasza és ez a táblázat ugyanazt a kapcsolólistát adja: a `help_and_doc_list_every_accepted_option` teszt bukik, ha eltérnek.
- A csomagolt felhasználó referenciája az angol `cfa4-cli help` (a csomag nem szállítja a `docs/` mappát).
- **Flatpak:** a sandbox csak a `home`, `/media`, `/run/media` és `/mnt` útvonalat látja; más útvonal bemenete vagy kimenete futási hiba (kód 1). Hívás: `flatpak run --command=cfa4-cli io.github.ubuntuokos.cfa4 ff …`.
- **Kodekek az alapcsomagban:** az x264/x265 nincs benne (`docs/licensing.md` §7), ezért `-c:v libx264` az alapcsomagban hibát ad a `cfa4-cli codecs` említésével; a restricted csomagváltozatban a lista szerint működik.

## Kilépési kódok (FF-2)

| Kód | Jelentés |
|---|---|
| 0 | sikeres |
| 1 | futási hiba (export, bemenet nem olvasható) |
| 2 | használati hiba (ismeretlen vagy nem támogatott kapcsoló, hibás érték) |

## Ismert nyitott pontok (FF-1 előtt eldöntendő)

- **Egy `-i` → sorozat:** a `file.import` kötegbe tölt; az `ffmpeg`-szerű átkódoláshoz a CLI a `file.newSequence`
  `fromItems` hívással csinál sorozatot. A pontos viselkedést (méret, sebesség, hangcsatornák átvétele) FF-1 teszteli.
- **`-r` és az f64 `fps`:** a motor paramétere f64; ha ez kerekítési eltérést okoz a törtsebességeknél (`30000/1001`),
  tervmódosítási javaslat kell a racionális paraméterre (R1.2, jóváhagyással).
- **`-ss` pontossága:** képkocka-határra igazítás és a keresési viselkedés eltérése az ffmpegtől az orákulum-tesztben
  (FF-3) rögzítendő.

## Hivatkozások

- Meglévő CLI: [`apps/cfa4-cli/src/main.rs`](../apps/cfa4-cli/src/main.rs) (`export`, `import`), [`args.rs`](../apps/cfa4-cli/src/args.rs).
- Engine-paraméterek: `file.import`, `file.newSequence`, `file.exportMedia` ([`crates/engine/src/commands.rs`](../crates/engine/src/commands.rs)).
- Kodeklista: `cfa4-cli codecs`; FFmpeg-orákulum: [`docs/ffmpeg.md`](ffmpeg.md).
