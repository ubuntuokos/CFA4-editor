# F2e – AMF-képességek AMD-n: végleges terv

Állapot: **jóváhagyva és véglegesítve** (István, 2026-11-29 12:31): **A1, B1, C1, D1, E1**. A fejlesztés az F2e-1-gyel indul.
F2e-3: **H1 jóváhagyva és véglegesítve** (István, 2026-11-29 20:32 és 20:33): új Upscale effekt, lásd az „F2e-3 kiegészítés” részt a végén.

Forrás: `docs/plans/CFA4-FFMPEG-9.1-001.md` F2e sora, D2 (AMF bekerül a buildbe) és D8 (az AMF VQE
helyett: H.264 / HEVC / AV1 hardveres kódolás és dekódolás, `sr_amf`, `vpp_amf` a routerben,
CPU-tartalékkal; a VA-API és a Vulkan út egyenrangú marad).

## Amit ellenőriztem

- A helyi FFmpeg 9.1 build `--enable-amf`-fel készült (`scripts/dev/build-ffmpeg.sh`, AMF SDK
  fejlécek rögzített taggel). Benne van: `h264_amf`, `hevc_amf`, `av1_amf` kódoló; `h264_amf`,
  `hevc_amf`, `av1_amf`, `vp9_amf` dekóder; `vpp_amf`, `sr_amf` szűrő; `amf` hwaccel
  (`ffmpeg -encoders / -decoders / -filters / -hwaccels`).
- A CFA4 FFmpeg-háttere (`crates/ffmpeg`) ma **csak dekódol, csak CPU-n**: a router `ffmpeg`
  útja minden kódolási feladatot elutasít („encoding through FFmpeg is not wired yet”). A háttér
  `unsafe` nélkül, az rsmedia biztonságos API-ján át hívja az FFmpeget.
- A kivitel „Hardware encoding” beállítása ma Off / Auto; az Auto csak az NVENC-et választja
  (saját NVENC-kötés a `crates/platform/src/nvenc` alatt). A VA-API kódolás a katalógusban
  „Planned” (`docs/gaps.md` G5).
- A routerben van `Vendor::Amd` (PCI 0x1002, `amdgpu` meghajtó), de AMD-hez kötött út még nincs.
- **Hardver:** a referenciagépben csak NVIDIA kártya van (RTX A1000, RTX A4000), a CI-ben nincs
  GPU. AMF-et tehát most sehol nem tudunk valódi AMD kártyán kipróbálni.
- Az AMF Linuxon az AMD saját, zárt futásidejű könyvtárát tölti be (az AMD Pro meghajtócsomag
  része), ahogy az NVENC az NVIDIA meghajtóét. Nyílt `amdgpu` + Mesa mellett ez nincs meg; ott a
  VA-API út fut. (Ezt az AMD nyilvános dokumentációja alapján írom; valódi gépen ellenőrizni kell.)

## Döntések

### A – Mi kerüljön bele

- **A1 (javasolt):** a teljes D8, három részben, egymás után:
  - **F2e-1:** AMF hardveres dekódolás (H.264, HEVC, AV1, VP9) az FFmpeg-háttérben, a router
    `amf` dekódoló útjaként.
  - **F2e-2:** AMF hardveres kódolás (H.264, HEVC, AV1) a kivitelben: a Hardware encoding = Auto
    AMD kártyán az AMF-et választja, ha az AMF-runtime betölthető és a beállításokat elfogadja.
  - **F2e-3:** `sr_amf` (felskálázás) és `vpp_amf` (skálázás, színtér) a routerben, CPU-tartalékkal.
- **A2:** csak F2e-1 és F2e-2; a két szűrő a hátralékba kerül.

### B – Melyik úton

- **B1 (javasolt):** az FFmpeg-háttéren át (`*_amf` kódolók és dekóderek, `amf` hwdevice). Ehhez
  az FFmpeg-háttérbe először be kell kötni a kódolást (ma nincs), ez maga is nagyobb munka. Csak
  akkor fut, ha a felhasználó bekapcsolta az FFmpeg-hátteret.
- **B2:** saját AMF-kötés a `crates/platform` alatt (mint az NVENC), az FFmpeg nélkül. Nagyobb és
  `unsafe` kódot igényel, és az AMF futásidejét közvetlenül kell hívni.

Ha a B1-hez az rsmedia biztonságos API-ja nem ad hardvereszköz-kontextust, az `unsafe`-tilalom
miatt vagy az rsmedia mellett az rsmpeg közvetlen hívása kell, vagy egy szűk, felülvizsgált
`unsafe` modul. Ezt az F2e-1 elején mérem fel, és ha szabályt érint, külön szólok.

### C – Tesztelés AMD kártya nélkül

- **C1 (javasolt):** a felhős CI-ben:
  - routerteszt hamis eszközlistával: AMD + AMF-runtime esetén az `amf` út jön, bármelyik
    hiányában a VA-API, a Vulkan vagy a CPU;
  - az FFmpeg-háttér kódoló- és dekódolóútját egy szoftveres FFmpeg-kódolóval ugyanazon a kódúton
    teszteljük, orákulummal;
  - AMF-runtime nélkül a kérés tiszta hibával és CPU-tartalékkal ér véget, sosem összeomlással.
  
  A valódi AMD-s próba (dekódolás bitre, kódolás minősége és sebessége, `sr_amf` / `vpp_amf`
  egyezése a CPU-úttal) sorként bekerül a `docs/development/deferred-physical-tests.md`-be, „nincs
  AMD kártya a referenciagépben” indokkal.
- **C2:** mint C1, de az F2e-2 és F2e-3 csak akkor indul, ha lesz AMD kártyás gép a méréshez.
- **C3:** az egész F2e a hátralékba kerül, amíg nincs AMD hardver.

### D – Menü és beállítás (minden menüs funkció legyen elérhető a menüből)

- **D1 (javasolt):**
  - a File ▸ Export ▸ Media „Hardware encoding” magyarázata és állapotsora kiírja, melyik
    hardveres kódoló jönne (NVENC, AMF vagy egyik sem, és miért);
  - a Settings ▸ Media & Playback ▸ Media Backends lap mutatja az AMF állapotát;
  - az `sr_amf` az Effects menüben, a meglévő felskálázó effekt hardveres útjaként jelenik meg,
    nem külön effektként;
  - a `vpp_amf` belső út, saját menüpont nélkül.
- **D2:** a Hardware encoding Off / Auto mellé explicit „AMF” és „NVENC” választás is kerül.

### E – Reprodukálhatóság

- **E1 (javasolt):** marad a mostani szabály: a Hardware encoding alapból Off, mert a hardveres
  kódolók más streamet adnak, és a kivitel így gépről gépre bájtra azonos. Az AMF ugyanúgy
  opt-in, mint az NVENC.

## Ütemezés és PR-ok

Az F2e-1, F2e-2 és F2e-3 egy-egy PR. Mind kockázatos (`crates/ffmpeg`), ezért mindegyik kap
CodeRabbit-áttekintést, és csak sikeres áttekintés után megy a gazdához. A licencnyilvántartásba
(`docs/licensing.md`) bekerül, hogy az AMF-runtime a meghajtóból, futáskor töltődik be.

## Javaslat egy sorban

**A1, B1, C1, D1, E1:** a teljes D8 három lépésben, az FFmpeg-háttéren át. A felhőben
helyettesítő tesztekkel ellenőrizzük, a valódi AMD-s próba a halasztott fizikai tesztek közé
kerül, a menü a meglévő kiviteli és háttérbeállításokon át éri el.

## Döntésnapló

| Dátum | Döntés |
|---|---|
| 2026-11-29 12:31 | István jóváhagyta: A1 (teljes D8, három részben), B1 (FFmpeg-háttér), C1 (felhős helyettesítő tesztek + halasztott AMD-s fizikai próba), D1 (meglévő kiviteli és háttérbeállítások, `sr_amf` a felskálázó effekt hardveres útja), E1 (Hardware encoding alapból Off). |

## F2e-3 kiegészítés: döntés kell (2026-11-29)

**Amit találtam:** a D1 abból indult ki, hogy a CFA4-ben van egy „meglévő felskálázó effekt”, és az
`sr_amf` ennek a hardveres útja lesz. Ilyen effekt **nincs**: a kódban és a menüben nincs nem-AI
felskálázó, csak a router `ai.upscale` feladata (ez az AI-tervbe tartozik). A nagyítást ma a Motion
effekt végzi bilineáris mintavételezéssel. A `vpp_amf`-nek sincs kész helye: a kivitel és a proxy-
készítés a renderelőben, a kimeneti méreten rajzol, külön skálázó lépés nélkül.

Az `sr_amf` és a `vpp_amf` az FFmpeg szűrőgráfján át (rsmedia `filter`) hívható, `unsafe` nélkül.

### H – Mi legyen az F2e-3

- **H1 (javasolt):** új, nem-AI **„Upscale / Felskálázás”** videóeffekt az Effects ▸ Transform
  menüben (a DaVinci Resolve „Super Scale” klipbeállításához hasonló):
  - paraméterek: 2× / 3× / 4× nagyítás, élesség;
  - **Method:** „Lanczos (CPU)” az alapértelmezett, gépről gépre bájtra azonos (E1 szellemében);
    „AMD super resolution” az `sr_amf`-et kéri az FFmpeg-háttéren át, és ha nem indul (nincs AMD,
    nincs AMF-runtime, ki van kapcsolva az FFmpeg-háttér), a Lanczos fut, az effekt pedig kiírja,
    miért;
  - a `vpp_amf` belső út: a proxykészítés kicsinyítésének hardveres útja AMD-n (a proxynak nem kell
    bájtra azonosnak lennie), CPU-tartalékkal; saját menüpont nélkül;
  - tesztek: Lanczos-orákulum, AMF nélkül a tartalék bájtra azonos, a valódi AMD-s próba a
    halasztott fizikai tesztek közé kerül.
- **H2:** nincs új effekt: csak a `vpp_amf` megy be (proxy-kicsinyítés), az `sr_amf` a hátralékba
  kerül, amíg nincs mihez kötni.
- **H3:** az egész F2e-3 a hátralékba kerül; jön az F2a.

Amíg a válasz megérkezik, a közös alapot írom (szűrőgráf-hívás az FFmpeg-háttérben,
CPU-tartalékkal), ez mindhárom esetben kell vagy ártalmatlan.

**Döntés (István, 2026-11-29 20:32 UTC): H1.** Új „Upscale” effekt (Effects ▸ Transform), Lanczos (CPU) alapértelmezés, „AMD super resolution” (`sr_amf`) Lanczos-tartalékkal; `vpp_amf` a proxy-kicsinyítés belső hardveres útja CPU-tartalékkal.
