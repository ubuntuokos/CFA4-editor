# Upstream-szinkron nyilvántartás

A CFA4-UPSTREAM-SYNC-001 terv (`docs/plans/CFA4-UPSTREAM-SYNC-001.md`) nyilvántartása. Az upstream a
`NOTICE`-ban megnevezett szülőprojekt; a PR-számok az upstream tárolóra vonatkoznak. Az upstream
márkanevét a `test_independence.py` miatt `[upstream]` helyettesíti.

| Mező | Érték |
| --- | --- |
| Leválási pont | upstream `v0.10.0` = `cdf43fd`, 2026-10-20 |
| Utolsó átvett upstream címke | `v0.15.0` (az U0 lezárva, 2026-11-08) |
| Utolsó osztályozott upstream címke | `v0.21.1` (U1 gépi előosztályozás, 2026-12-24) |
| Nyitott U0-PR-ok | nincs: az U0 minden PR-ja beolvasztva (2026-11-08) |
| CFA4 `main`, amelyhez az alkalmazhatóságot mértük | `b93bf62` (2026-11-01) |

## Hogyan készült (U0-0, 2026-11-01)

- **PR-lista:** a `v0.10.0..v0.15.0` git-történetből, a „tesztelt köteg” merge-ök (#3240, #3288)
  belső tételeivel együtt. 254 upstream PR.
- **Kategória:** a terv 4. fejezete szerint, szabályalapú első kör után kézzel javítva. „C+D” = a motorrész
  C, a felületi rész D (a Qt6 GUI-ba).
- **Alkalmazhatóság:** minden PR változását a CFA4 neveire írtuk át, és `git apply --check`-kel
  mértük a CFA4 `main`-en: „tisztán” = változtatás nélkül alkalmazható, „kézi port” = adaptálni kell,
  „már megvan” = visszafelé alkalmazható, vagyis a CFA4-ben már benne van. A tisztán alkalmazható tétel
  is portolandó: a végrehajtó PR a CFA4 szabályai szerint ellenőrzi (teszt, `cargo xtask ci`).
- **„Már megvan” ellenőrzés tartalmi szinten:** a kézi port tételeknél a végrehajtó köteg PR-ja
  nézi meg, hogy a CFA4 a saját fejlesztésével nem oldotta-e már meg ugyanazt; ha igen, a sor
  „már megvan” lesz.
- **U0-kötegek:** U0-A1 videodekóderek, U0-A2 konténerek és bitfolyam, U0-A3 feliratok, interchange,
  beszéd, szöveg, vezérlés, U0-A4 a motor többi része (engine, render, export, projekt, GPU stb., a
  0.15 robusztussági tételeivel), U0-B hibajavítás és teljesítmény, U0-C új motorképesség, U0-D
  Qt6-felület, U0-E fordítások.

## Összesítés

| Kategória | PR |
| --- | --- |
| A | 100 |
| B | 62 |
| C | 8 |
| C+D | 18 |
| D | 13 |
| E | 2 |
| F | 49 |
| köteg | 2 |
| **Összesen** | **254** |

| U0-köteg | PR |
| --- | --- |
| U0-A1 | 20 |
| U0-A2 | 17 |
| U0-A3 | 29 |
| U0-A4 | 34 |
| U0-B | 61 |
| U0-C | 8 |
| U0-C, U0-D | 18 |
| U0-D | 13 |
| U0-E | 2 |

Átveendő tételek alkalmazhatósága a CFA4 `main`-re: tisztán alkalmazható 101, kézi port 101, már megvan 1.

## Tételek

Sorrend: kiadás (legújabb elöl), azon belül kategória, majd PR-szám. A „Döntés” és „Állapot” mezők
értékei a terv 6. fejezetében.

| Upstream kiadás | Upstream PR | Cím (upstream) | Kat. | Döntés | Alkalmazhatóság | U0-köteg | CFA4 PR | Állapot |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0.15.0 | #3338 | #2798: contain Symphonia audio decoder panics | A | átvesz | kézi port | U0-A2 | #448 | lezárva |
| 0.15.0 | #3344 | Reject non-PCM WAVE_FORMAT_EXTENSIBLE files in parse_wav | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.15.0 | #3417 | Refuse non-finite colour components in effects.setParam | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.15.0 | #3548 | gpu: create wgpu instances without OpenGL so concurrent device setup cannot deadlock (#3418) | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.15.0 | #3594 | File safety: Make Offline with deleteFiles only removes the media file the item was linked to | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.15.0 | #3659 | Reject out-of-range SCC timecode fields | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.15.0 | #3347 | speech: a pause inside a word's span ends the word (#3346) | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.15.0 | #3405 | engine: Duplicate puts the copy in the bin of its source (#3368) | B | átvesz | kézi port | U0-B | #610 | lezárva |
| 0.15.0 | #3409 | engine: effects.addKeyframe keeps an explicit time at the out point and says what it did (#3386) | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.15.0 | #3416 | Shorten atomic_write temp names so long project names still save | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3423 | Export: preserve optional binary transparency in animated GIFs (#3396) | B | átvesz | kézi port | U0-B2b | #535 | lezárva |
| 0.15.0 | #3432 | Strip UTF-8 byte order mark when parsing .cube LUT files | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3440 | Fix trim_caption moving edges of captions shorter than one frame | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3452 | fix(codecs): frame lookup inside a frame with one timestamp unit per frame | B | átvesz | kézi port | U0-B | #701 | lezárva |
| 0.15.0 | #3470 | Export: write fast-start MP4 files for upload compatibility (#3459) | B | átvesz | kézi port | U0-B | #610 | lezárva |
| 0.15.0 | #3471 | frame: move rotated chroma buffers instead of cloning (#3468) | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3474 | Media cache: a folder of its own inside a custom location (fixes #2772) | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.15.0 | #3565 | Fix graphics template width scaling across canvas sizes (#3415) | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3590 | Audio Track Mixer: a fader moved during playback in Read mode keeps its level | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.15.0 | #3591 | Synchronize: Clip > Synchronize (Audio) works on long stereo clips | B | átvesz | kézi port | U0-B2b (a #3080 után) | #701 | lezárva |
| 0.15.0 | #3607 | render: convert the CPU monitor frame to sRGB bytes in vectorised batches | B | átvesz | kézi port | U0-C, U0-D (a #3608-cal) | #705 | lezárva |
| 0.15.0 | #3627 | fix(engine): accept time objects for timeline.place sourceIn and duration | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.15.0 | #3637 | Free decoder frame caches and plane pools when an export ends | B | átvesz | kézi port | U0-B2b | #535 | lezárva |
| 0.15.0 | #3535 | control: say why the control server is not serving (#3436) | C | átvesz | kézi port | U1-C19 | #593 | ágon, PR a #1931 után |
| 0.15.0 | #3631 | Add timeline.delete alias and document headless clip removal | C | már megvan | kézi port | – | #537 | lezárva |
| 0.15.0 | #3402 | #3364: warn about one-frame In/Out exports | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #538 | lezárva |
| 0.15.0 | #3433 | feat(text): strikethrough for graphic text | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #541 | lezárva |
| 0.15.0 | #3522 | Timeline: grouped clips select together | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #545 | lezárva |
| 0.15.0 | #3587 | Effect Controls: an effect dropped on the panel is applied to the clip it shows | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #546 | lezárva |
| 0.15.0 | #3608 | render: a monitor frame that is one opaque video picture goes straight to sRGB bytes | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #705 | lezárva |
| 0.15.0 | #3327 | Project panel search finds names holding every typed word | D | átvesz (Qt6) | kézi port | U0-D | #547 | lezárva |
| 0.15.0 | #3523 | Captions: File ▸ Export ▸ Captions… asks for the file format (#3365) | D | átvesz (Qt6) | kézi port | U0-D | #548 | lezárva |
| 0.15.0 | #3584 | Program Monitor: Snap in Program Monitor applies to video clip Motion drags | D | átvesz (Qt6) | kézi port | U0-D | #549 | lezárva |
| 0.15.0 | #3588 | Effect Controls: Font and Font Style of a text layer are picked from drop-downs | D | átvesz (Qt6) | kézi port | U0-D | #550 | lezárva |
| 0.15.0 | #3373 | Declare the UI languages to AppKit so the open and save panels are translated | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.15.0 | #3422 | web: Keep WebCodecs enabled after media read errors | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.15.0 | #3527 | Grant network access so update checks can reach GitHub | F | kihagy: önfrissítő (nem kell) | kézi port | – | – | lezárva |
| 0.15.0 | #3534 | Honor CARGO_BUILD_TARGET in FreeBSD packaging for aarch64 release builds | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.15.0 | #3596 | contributors: add names for marshiyar | F | kihagy: upstream dokumentáció / közösség | kézi port | – | – | lezárva |
| 0.15.0 | #3645 | CI: workflows only call [upstream] at @main | F | kihagy: upstream CI és kiadási folyamat | kézi port | – | – | lezárva |
| 0.15.0 | #3663 | Update prompt shows the app icon and accent color instead of a letter | F | kihagy: önfrissítő (nem kell) | kézi port | – | – | lezárva |
| 0.15.0 | #3668 | UPD.1: honor app pretend versions in update checks | F | kihagy: önfrissítő (nem kell) | kézi port | – | – | lezárva |
| 0.15.0 | #3726 | fix(flatpak): allow reading launcher version pins | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.14.0 | #1915 | edit: reject repeated clip identities in move plans | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.14.0 | #2287 | fix(interchange): OTIO export stops writing nested-sequence copies past a limit | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.14.0 | #2394 | Fix TTML/DFXP export overflow for cue times near i64::MAX | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.14.0 | #2888 | security(av1): reject non-increasing grain points | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.14.0 | #3080 | security(media): bound generator frames, imported audio dimensions, and render images | A | átvesz | kézi port | U0-A4b | #701 | lezárva |
| 0.14.0 | #3307 | captions: bound MCC export work to scheduled data (#2811) | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.14.0 | #3349 | Audio Track Mixer: mixer.meterInputOnly refuses parameters that are not an object | A | átvesz | kézi port | U0-C, U0-D (a #3227-tel) | #706 | lezárva |
| 0.14.0 | #1103 | fix(engine): Unlink a selection that also holds unlinked clips | B | átvesz (azonos a #2011-vel) | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #1845 | fix(engine): clip.audioChannels no longer resets channels on a channels-less call | B | átvesz (azonos a #2483-vel) | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #1869 | PNG Sequence writes RGB files when Include Alpha Channel is off | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.14.0 | #1950 | fix(media): time Counting Leader beeps by source frame rate | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #1986 | fix(engine): Close Gap with no gap selected closes the sequence's gaps | B | átvesz (azonos a #2008-vel) | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2008 | fix(engine): Close Gap with no gap selected closes the sequence's gaps (#1986) | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2011 | fix(engine): Unlink a selection that also holds unlinked clips (#1103) | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2387 | #2343: saving a project creates its previews folder only when there are previews | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2427 | Keep '#' inside a quoted .cube TITLE when parsing | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2483 | fix(engine): clip.audioChannels no longer resets channels on a channels-less call (#1845) | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2588 | Lay out Motion's auto points in the sequence frame when applied | B | átvesz (azonos a #2597-vel) | kézi port | U0-B2a | #460 | lezárva |
| 0.14.0 | #2597 | Centre Transform's auto points in the clip's picture on apply and reset (#2588) | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.14.0 | #2638 | Stop writing an empty ref for FCPXML titles and adjustment layers | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #2653 | Stop writing an empty ref for FCPXML titles and adjustment layers (#2638) | B | átvesz (azonos a #2638-vel) | kézi port | U0-B1 | #458 | lezárva |
| 0.14.0 | #3190 | Stop reading on-the-hour times with a spurious "zero" | B | átvesz | kézi port | U0-B | #610 | lezárva |
| 0.14.0 | #3216 | frame: 10-bit Y'CbCr normalisation through per-code tables | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #3229 | Fit typewriter transition grid and caret to the layer's content | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #3235 | Enable only the Alt-selected side of a linked clip | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #3239 | UI tests: wait up to 120 seconds for background work instead of a fixed number of frames | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.14.0 | #3241 | codecs: the rayon deadlock test allows 120 s between two answered frame requests | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.14.0 | #3244 | Frame workers: a replaced frame server's workers end and release its cache and media pool | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.14.0 | #3252 | text, ui: font coverage tests probe faces without keeping every font file loaded | F | kihagy: csak teszt, át nem vett betűkészlet-változásokra épül | kézi port | – | – | lezárva |
| 0.14.0 | #3286 | Keep draft-decoder counter assertions in one test | F | kihagy: az upstream közös tesztbináris-gondja, a CFA4-ben minden tesztfájl külön folyamat | kézi port | – | – | lezárva |
| 0.14.0 | #3321 | fix(av1): drop the duplicate strictly_increasing and its test | B | átvesz (a #2888 és #3081 duplikátumát szünteti meg) | tisztán | U0-A1 | #446 | lezárva |
| 0.14.0 | #3456 | Speed up H.264 export by a fifth with byte-identical output | B | átvesz | kézi port | U0-B2b | #702 | lezárva |
| 0.14.0 | #1841 | #1545: effects.apply answers with the applied instances (clip, index, effect) | C | már megvan | tisztán | – | #537 | lezárva |
| 0.14.0 | #1870 | #1216: a cap on the CPU threads an export uses (maxThreads) | C | már megvan | kézi port | – | #537 | lezárva |
| 0.14.0 | #2415 | #2340: uncompressed QuickTime video (raw 24-bit RGB, 2vuy, v210) decodes | C | már megvan | kézi port | – | #537 | lezárva |
| 0.14.0 | #3281 | Report parameter and accepted value from effects.setParam | C | már megvan | kézi port | – | #537 | lezárva |
| 0.14.0 | #3209 | Program: drag a marquee or Shift-click to select several mask vertices, and move them together | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #552 | lezárva |
| 0.14.0 | #3211 | Lift and Extract put the removed range on the clipboard | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #553 | lezárva |
| 0.14.0 | #3224 | engine: keep linked edit points together in Trim Mode (#3085) | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #554 | lezárva |
| 0.14.0 | #3301 | Alt-drag of a clip edge trims only that side of a link | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #555 | lezárva |
| 0.14.0 | #2445 | ime: an edit that ends while composing commits the marked text | D | átvesz (Qt6) | kézi port | U0-D | #557 | lezárva |
| 0.14.0 | #3226 | i18n(fr): translate the 42 strings French still lacked | E | átvesz | kézi port | U0-E | #536 | lezárva |
| 0.14.0 | #634 | Linux: default to XWayland for file drag-and-drop on Wayland desktops | F | kihagy: winit/egui-specifikus | kézi port | – | – | lezárva |
| 0.14.0 | #2054 | docs: add structured issue intake and security reporting guidance | F | kihagy: upstream dokumentáció / közösség | tisztán | – | – | lezárva |
| 0.14.0 | #2549 | Panels: move onto [upstream]'s shared docking | F | kihagy: közös UI-könyvtár / egui-migráció | kézi port | – | – | lezárva |
| 0.14.0 | #3249 | Migrate [upstream] to egui 0.37 with current editing changes preserved | F | kihagy: közös UI-könyvtár / egui-migráció | kézi port | – | – | lezárva |
| 0.14.0 | #3298 | feat: startup update prompt modal and direct self-updating | F | kihagy: önfrissítő (nem kell) | kézi port | – | – | lezárva |
| 0.14.0 | #3322 | build: pin craft-update to [upstream] main (495e597) | F | kihagy: önfrissítő (nem kell) | kézi port | – | – | lezárva |
| 0.14.0 | #3325 | chore(deps): refresh safe dependency bumps | F | kihagy: függőségek a CFA4 saját ütemében (cargo deny) | kézi port | – | – | lezárva |
| 0.14.0 | #3329 | chore: resolve SonarCloud maintainability issues | F | kihagy: csak SonarCloud-refaktor | kézi port | – | – | lezárva |
| 0.14.0 | #3331 | Captions: the font picker test allows glyphs the interface fonts lack | F | kihagy: upstream betűkészlet-tároló | kézi port | – | – | lezárva |
| 0.14.0 | #3335 | refactor: use method paths instead of closures (S1612) | F | kihagy: nem illik a CFA4 irányához | kézi port | – | – | lezárva |
| 0.14.0 | #3336 | refactor: clear S9045 and S107 new-code issues | F | kihagy: nem illik a CFA4 irányához | kézi port | – | – | lezárva |
| 0.14.0 | #3337 | test: split fuzz sweeps into helpers (S3776) | F | kihagy: csak upstream egui-teszt | kézi port | – | – | lezárva |
| 0.14.0 | #3340 | Text tool: the IME preedit and its active clause show on the video, through [upstream]'s composer | F | kihagy: közös UI-könyvtár / egui-migráció | kézi port | – | – | lezárva |
| 0.14.0 | #3345 | Menus: the hover test draws with the app's fonts, so it passes on macOS | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.14.0 | #3410 | refactor: shared module layout (craft-contrib#20) | F | kihagy: nem illik a CFA4 irányához | kézi port | – | – | lezárva |
| 0.14.0 | #3412 | ci: require nextest 0.9.150 | F | kihagy: csak upstream egui-teszt | kézi port | – | – | lezárva |
| 0.14.0 | #3419 | Windows installation policy: [upstream] | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.14.0 | #3426 | Enforce Rust coding standards via Clippy | F | kihagy: a CFA4 saját lint-szabályai | kézi port | – | – | lezárva |
| 0.14.0 | #3445 | refactor(ui): use [upstream]'s ComboBox for every dropdown | F | kihagy: közös UI-könyvtár / egui-migráció | kézi port | – | – | lezárva |
| 0.14.0 | #3288 | Merge 15 open PRs verified on a packaged build (tested batch) | köteg | gyűjtő merge: tételei külön sorban | kézi port | – | – | lezárva |
| 0.13.0 | #2600 | Reject non-hex characters in colour hex parsing | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2630 | Reject signed fields in SCC timecode parser | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2636 | Reject signed fields inside multi-field timecodes | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2709 | #2679: effects.setParam refuses values outside the parameter's range | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2764 | control: Require session-token authentication before dispatching requests | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #2866 | fix(speech): bound Whisper model metadata allocations | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2867 | fix(speech): contain and verify downloaded model artifacts | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #2868 | fix(control): bound synthetic pointer events | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2869 | security(engine): confine stored media filesystem access | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2870 | security(text): bound text and phonemizer work | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #2871 | security(tts): make malformed-token scanning linear | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2876 | security(text): keep font scans within configured folders | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2878 | security(frame): bound decimation sampling work | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2879 | security(captions): bound malformed text processing | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2880 | security(bitstream): cache RBSP stop-bit lookup | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2881 | security(format): preserve permissions on atomic replacement | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2883 | security(codecs): avoid quadratic MPEG timestamp lookup | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2884 | security(hevc): bound specification equation parsing | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2885 | security(project): scan malformed caption markup once | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2886 | security(project): validate graphic templates in linear time | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2887 | security(engine): bound graphic template thumbnails | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2890 | security(codecs): deduplicate hardware parameter-set checks | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2891 | security(speech): bound diarization clustering work | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2892 | security(engine): validate imported sequence settings | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2894 | security(h264): enforce long-term DPB limits | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2896 | security(captions): bound TTML inline span output | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2897 | security(captions): bound TTML speaker labels | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2898 | security(mpegts): avoid repeated audio buffer drains | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2899 | security(codecs): cap GOP cache frame retention | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2900 | security(text): bound transformed glyph masks | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2901 | security(render): bound embedded LUT resolution | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2902 | security(ui): bound export folder elision work | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2903 | security(export): confine metadata-derived names | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2904 | security(mpeg2v): index picture extensions linearly | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2905 | security(opus): validate direct multistream headers | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2906 | security(h264enc): cache second-pass plan sums | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2908 | security(videotoolbox): bound reorder buffering | F | kihagy: macOS VideoToolbox, a CFA4 csak Linux | kézi port | – | – | lezárva |
| 0.13.0 | #2910 | security(interchange): bound imported track indices | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2911 | security(matroska): compose stripped private data once | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2913 | security(exr): validate chunks before frame allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2914 | security(dnx): validate fields before frame allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2915 | security(h264): bound hostile picture allocation | A | átvesz | kézi port | U0-A1 | #446 | lezárva |
| 0.13.0 | #2916 | security(apv): validate tile payload before allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2917 | security(av1): require unique complete tile coverage | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2918 | security(tts): verify Kokoro checkpoint before parsing | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2919 | security(automation): isolate bridge screenshots | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #2920 | codecs: walk open-GOP leading pictures back in a loop, not by recursion | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2922 | security(proxies): reserve outputs atomically | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2925 | security(avi): bound OpenDML index work | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2926 | security(remix): bound analysis resources | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2928 | security(bench): isolate temporary export outputs | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2929 | security(vp8): bound frame allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2930 | security(vp9): bound frame allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2931 | security(prores): bound decoded plane storage | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2932 | security(avi): bound framed audio scans | A | átvesz | kézi port | U0-A2 | #448 | lezárva |
| 0.13.0 | #2933 | security(isobmff): bound metadata expansion | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2934 | security(aaf): bound materialized streams | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2935 | security(mpeg2v): bound access-unit output | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2938 | security(platform): bound hybrid replay output | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2939 | security(hevc): validate slice payload before allocation | A | átvesz | kézi port | U0-A1 | #446 | lezárva |
| 0.13.0 | #2941 | security(captions): bound burn-in overlays | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2942 | security(render): bound expanded frame plans | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2943 | security(render): bound burn-in text rasters | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.13.0 | #2944 | security(export): bound image overlay decoding | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2946 | security(omf): bound metadata expansion and traversal | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2948 | security(mxf): bound recovery and PCM edit units | A | átvesz | kézi port | U0-A2 | #448 | lezárva |
| 0.13.0 | #2949 | security(mxf): share resolved descriptor metadata | A | átvesz | kézi port | U0-A2 | #448 | lezárva |
| 0.13.0 | #2950 | security(ogg): bound recovery scanning | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2952 | security(dng): bound tile decoding and IFD traversal | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2953 | fix(bitstream): reject invalid length-prefixed NAL widths | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.13.0 | #2955 | fix(captions): bound TTML XML nesting | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2956 | fix(interchange): confine embedded audio output names | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #2957 | fix(media): validate HDR scanlines before frame allocation | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #2983 | fix: harden saves, CLI file I/O and AV1 tooling (SonarCloud security/reliability) | A | átvesz | kézi port | U0-A4b | #700 | lezárva |
| 0.13.0 | #2989 | CTL2807: release idle control connections after bounded socket waits | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #3007 | tools: quit the super-linear regex scans in the spec table extractors (SonarCloud S8786) | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #3078 | security: harden developer tools, scripts, and testkit against hostile input | A | átvesz | kézi port | U0-A4b | #700 | lezárva |
| 0.13.0 | #3079 | security(interchange): harden FCPXML cycle detection, XML DTD entities, and imported formats | A | átvesz | kézi port | U0-A3 | #452 | lezárva |
| 0.13.0 | #3081 | security(codecs): validate VP9 empty tiles and AV1 film grain scaling points | A | átvesz | tisztán | U0-A1 | #446 | lezárva |
| 0.13.0 | #3082 | security(audio): bound sequence sample rates and AAF/OMF export channel buffers | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.13.0 | #3083 | security(engine): require local trust for ingest destinations | A | átvesz | tisztán | U0-A4 | #456 | lezárva |
| 0.13.0 | #2586 | Escape tab/newline/CR in XML attribute values | B | átvesz | tisztán | U0-B | #610 | lezárva |
| 0.13.0 | #2601 | Fix false overlaps for empty time ranges | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2629 | Keep WebVTT cues whose identifier starts with NOTE | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2662 | Use chrono instead of hand-rolled UTC conversion | B | átvesz | kézi port | U0-B2b | #535 | lezárva |
| 0.13.0 | #2861 | Regression tests for #130, #703, #1084 and #1309 | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2864 | Raise a loaded project's next_id past the ids already in it | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2991 | [upstream] #293: finish ProRes alpha runs | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.13.0 | #2992 | HEVC2797: share immutable gray rows across unavailable references | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.13.0 | #2993 | REC2792: retain recovery candidates when discard fails | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2995 | Only materialise kept frames when filling an H.264 frame_num gap | B | átvesz | kézi port | U0-B2a | #460 | lezárva |
| 0.13.0 | #3004 | control: preserve MCP pointer input defaults (#2784) | B | átvesz | kézi port | U0-B | #610 | lezárva |
| 0.13.0 | #3072 | Don't treat pieces with different settings as through edits | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #3088 | Keep WebVTT cues whose identifier is STYLE or REGION | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #3236 | Timeline: a transition stays within its clips after a regular trim | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.13.0 | #2819 | M8: Fujifilm F-Log, F-Log2 and F-Log2 C colour spaces (F-Gamut / F-Gamut C) | C | már megvan | kézi port | – | #537 | lezárva |
| 0.13.0 | #3038 | media: import animated WebP as a clip | C | már megvan | kézi port | – | – | lezárva |
| 0.13.0 | #3040 | Timeline: Option-drag duplicates captions | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #559 | lezárva |
| 0.13.0 | #3041 | Edit: Copy, Cut and Paste work on captions selected in the Timeline | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #699 | lezárva |
| 0.13.0 | #3075 | History: the panel menu deletes redoable actions and clears the history | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #562 | lezárva |
| 0.13.0 | #3087 | Timeline: the work area bar, with Set Work Area Bar In and Out Point | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #563 | lezárva |
| 0.13.0 | #3115 | effect controls: drag a transition's cut to move it with the transition | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #596 | lezárva |
| 0.13.0 | #3155 | Timeline: a Rolling Edit drag stops at the roll's limits | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #564 | lezárva |
| 0.13.0 | #3212 | Timeline: Show Duplicate Frame Markers marks media frames used more than once | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #565 | lezárva |
| 0.13.0 | #3227 | Audio Track Mixer: Show/Hide Tracks and Meter Input(s) Only are commands with Premiere's keys | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #601 | lezárva |
| 0.13.0 | #3233 | Monitors: Transparency Grid shows the picture's transparent areas | C+D | átvesz (motor + Qt6) | kézi port | U0-C, U0-D | #566 | lezárva |
| 0.13.0 | #2862 | Scroll the timeline clip menu when it is taller than the screen (#2852) | D | átvesz (Qt6) | kézi port | U0-D | #579 | lezárva |
| 0.13.0 | #2940 | Project panel: a clip dropped on New Item makes a sequence from it (fixes #2855) | D | átvesz (Qt6) | kézi port | U0-D | #581 | lezárva |
| 0.13.0 | #3011 | meters: drop to silence right after Stop | D | átvesz (Qt6) | kézi port | U0-D | #567 | lezárva |
| 0.13.0 | #3039 | Timeline: the Razor tool cuts captions | D | átvesz (Qt6) | kézi port | U0-D | #560 | lezárva |
| 0.13.0 | #3042 | Text panel: the Captions list follows the playhead | D | átvesz (Qt6) | kézi port | U0-D | #561 | lezárva |
| 0.13.0 | #3062 | Say why H.265 and AV1 are unavailable without a hardware encoder | D | kihagy: a CFA4-nek beépített H.265- és AV1-kódolója van (`Format::has_builtin_encoder`), a formátum sosem elérhetetlen | kézi port | – | – | lezárva |
| 0.13.0 | #3243 | Follow-ups to #3240: alpha upload table, duplicate markers off the UI thread, cut drag over the clips | D | már megvan (Qt6): az alfa-feltöltést a Qt maga végzi (`Format_RGBA8888_Premultiplied`); a duplikált jelölőket a motor külön folyamatban számolja, a Qt aszinkron válaszra vár, így a felületet nem állítja meg; a vágásvonal fogása a #596 óta a klipsorokon át ér (`cut_rect`) | kézi port | – | – | lezárva |
| 0.13.0 | #3012 | i18n: missing translations never fail; xtask ci prints the missing list | E | kihagy: az egui-felület be van fagyasztva (D1), a Qt6-nak saját katalógustesztje van (#536 döntése) | kézi port | – | – | lezárva |
| 0.13.0 | #2435 | Build: use craft-media for bitstream, isobmff and matroska | F | kihagy: külső könyvtárra átállás (D6: a javításait figyeljük) | kézi port | – | – | lezárva |
| 0.13.0 | #2563 | CI: run cargo xtask ci on pull requests and pushes to main | F | kihagy: upstream CI és kiadási folyamat | tisztán | – | – | lezárva |
| 0.13.0 | #2576 | i18n test: leave installed right-to-left faces out of the Japanese check | F | kihagy: csak upstream egui-teszt | kézi port | – | – | lezárva |
| 0.13.0 | #2609 | fix(engine): resolve stored media paths with [upstream]'s resolve_absolute | F | kihagy: upstream CI és kiadási folyamat | kézi port | – | – | lezárva |
| 0.13.0 | #2610 | Packaging: pin the signing client and appimagetool, and check their hashes | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.13.0 | #2646 | Fonts: pin [upstream] bfcbf71; [upstream]_REQUIRED fails without [upstream]_DIR | F | kihagy: upstream betűkészlet-tároló | kézi port | – | – | lezárva |
| 0.13.0 | #2860 | CI: xtask ci in the dev profile, one test binary per crate, nextest | F | kihagy: csak upstream egui-teszt | kézi port | – | – | lezárva |
| 0.13.0 | #2937 | CI: run the gate through [upstream]' shared gate.yml; FreeBSD nightly and on release | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.13.0 | #2971 | ci(deps): bump Swatinem/rust-cache | F | kihagy: függőségek a CFA4 saját ütemében (cargo deny) | kézi port | – | – | lezárva |
| 0.13.0 | #2988 | Import: numbered embedded-audio names keep the path's separators on Windows | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.13.0 | #3003 | packaging: use [[ for bash conditional tests (SonarCloud S7688) | F | kihagy: csak SonarCloud-refaktor | kézi port | – | – | lezárva |
| 0.13.0 | #3014 | release: the git-sources gate moves into [upstream] (storytold/[upstream]#78) | F | kihagy: upstream CI és kiadási folyamat | kézi port | – | – | lezárva |
| 0.13.0 | #3026 | ci(sonar): don't cancel superseded runs on main, so coverage is published | F | kihagy: csak SonarCloud-refaktor | kézi port | – | – | lezárva |
| 0.13.0 | #3113 | relink tests: no unused index_folder import on Windows | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.13.0 | #3240 | Merge 6 open PRs (tested batch) | köteg | gyűjtő merge: tételei külön sorban | kézi port | – | – | lezárva |
| 0.12.0 | #2753 | Reject TTML offset times that have no integer digits | A | átvesz | tisztán | U0-A3 | #452 | lezárva |
| 0.12.0 | #2756 | Speak the minus sign of negative currency amounts in TTS normalizer | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.12.0 | #2757 | Keep file URL hosts that only start with "localhost" | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.12.0 | #2832 | Read the a of a.m. and attached am as the letter name A | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.12.0 | #2572 | dev_icon: write the MimeType line the packaged .desktop file has | F | kihagy: a CFA4 saját .desktop azonosítója | kézi port | – | – | lezárva |
| 0.11.0 | #1795 | Hostile-input hardening for video decoders (AV1 panic + oversize allocation, MPEG-2 allocation) and fuzz tests | A | átvesz | kézi port | U0-A1 | #446 | lezárva |
| 0.11.0 | #1987 | codecs: avoid duration-sized silence allocation for damaged MP4 audio | A | átvesz | tisztán | U0-A2 | #448 | lezárva |
| 0.11.0 | #2023 | engine: preserve existing files when AAF/OMF imports embedded audio | A | átvesz | kézi port | U0-A4 | #456 | lezárva |
| 0.11.0 | #2720 | security: enforce HTTPS on curl downloads (SonarCloud S6506) | A | már megvan: a CFA4 csomagolószkriptjei nem töltenek le curl-lel | kézi port | – | – | lezárva |
| 0.11.0 | #2723 | security: validate CLI paths/args in dev tools (SonarCloud S2083/S8707/S8705) | A | átvesz | kézi port | U0-A1 | #446 | lezárva |
| 0.11.0 | #1955 | Order auto-saves by real time so rotation keeps the newest | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.11.0 | #2388 | #2342: CLI file.exportMedia waits for the export before the process exits | B | átvesz | tisztán | U0-B1 | #458 | lezárva |
| 0.11.0 | #2724 | fix: use async file I/O in async MCP screenshot handler (SonarCloud rust:S7493) | B | átvesz | tisztán | U0-B | #610 | lezárva |
| 0.11.0 | #2555 | Re-open a failed audio output while playing instead of going silent for good | D | átvesz (Qt6) | kézi port | U0-D | #602 | lezárva |
| 0.11.0 | #1943 | fix(macos): ask to save on Cmd-Q instead of quitting outright | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.11.0 | #2006 | fix(macos): ask to save on Cmd-Q instead of quitting outright (#1943) | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.11.0 | #2157 | ci: switch to shared nix workflow from [upstream] | F | kihagy: nem Linux x86_64 cél vagy más csomagolás | kézi port | – | – | lezárva |
| 0.11.0 | #2368 | docs: add SonarCloud and CodeRabbit badges to README | F | kihagy: csak SonarCloud-refaktor | kézi port | – | – | lezárva |
| 0.11.0 | #2594 | Skip CodeRabbit reviews on Dependabot PRs | F | kihagy: upstream CI és kiadási folyamat | tisztán | – | – | lezárva |
| 0.11.0 | #2763 | README: the app icon above the title | F | kihagy: upstream dokumentáció / közösség | kézi port | – | – | lezárva |

## U1: a `v0.15.0..v0.21.1` kiadások (2026-12-24)

Gépi előosztályozás: a kategória a PR címéből és az érintett fájlokból, az alkalmazhatóság `git apply --check`-kel
készült (CFA4 `main` `7940d904`, átnevezés után, csak a motor- vagy egui-kód). A végrehajtó köteg minden sort
kézzel ellenőriz, és a kategóriát javíthatja. A C, C+D, D és E tételek István döntésére várnak (D2).
A `v0.20.0` óta az upstream a kodek- és konténer-crate-ek nagy részét egy külső kodekkönyvtárba vitte; annak
változásai nincsenek ebben a táblában, mert a D6 csak a craft-media bitstream/isobmff/matroska részét fedi.

| Kategória | PR |
| --- | --- |
| A | 48 |
| B | 72 |
| C | 152 |
| C+D | 34 |
| D | 40 |
| E | 2 |
| F | 61 |
| **Összesen** | **409** |

| Upstream kiadás | Upstream PR | Cím (upstream) | Kat. | Döntés | Alkalmazhatóság | Köteg | CFA4 PR | Állapot |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0.21.1 | #5604 | Release: [upstream] v0.21.1 (hotfix for #5568) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #1388 | M6.5: bound null-monitor transport and throttle preview polling | A | átvesz (Qt6) | kézi port | – | – | tervezett |
| 0.21.0 | #2474 | fix(media): bound decoded animated GIF and APNG frames in shared cache | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #2708 | fix(media): bound decoded animated GIF and APNG frames in shared cache | A | átvesz | kézi port | – | – | tervezett |
| 0.21.0 | #2954 | fix(format): reject oversized persisted media dimensions | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.21.0 | #4756 | test: allow bounded coverage overhead in pin-chain stress test | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #4777 | test: bound coverage-slowed performance checks | A | átvesz | tisztán | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #4795 | Interchange: bound XML nesting and node counts | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #4796 | engine: cap project files at 256 MiB on every read | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #4866 | dng: use shared bounded classic TIFF reader | A | átvesz | kézi port | – | – | tervezett |
| 0.21.0 | #4867 | dng: use shared bounded raw strip and tile decoder | A | átvesz | kézi port | – | – | tervezett |
| 0.21.0 | #4868 | dng: use shared bounded opcode envelopes | A | átvesz | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.21.0 | #4881 | Use shared bounded SFNT metadata discovery | A | átvesz | tisztán | – | – | tervezett |
| 0.21.0 | #4926 | Stills: share strict PSD PackBits rows without allocation overhead | A | átvesz | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.21.0 | #4927 | Stills: bound YCbCr TIFF metadata before typed array allocation | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #5194 | test: keep the pin-chain time bound out of coverage runs | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.21.0 | #2119 | export: GPU-rendered SDR exports read back the finished sRGB RGBA8 frame (1.6x faster NVENC export) | B | halaszt: a CFA4 GPU-kódja nagyon eltér; GPU nélkül nem próbálható ki | kézi port | – | – | tervezett |
| 0.21.0 | #2218 | fix(fcpxml): import and export adjust-conform (fit by default) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.21.0 | #2255 | fix(interchange): FCPXML connected clip with an unusable lane is reported, not silently dropped | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.21.0 | #2366 | perf(ui): Trim Monitor pictures at a cut inside one take stop cancelling each other | B | kihagy: a Qt6 vágómonitor nem vonja vissza egymás képkéréseit | kézi port | – | – | lezárva |
| 0.21.0 | #2838 | Fix clippy expect_used under --all-features and the no-threads build (#2813) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.21.0 | #3820 | fix(ui): underline the active dock tab | B | kihagy: a Qt6 téma már kiemeli az aktív fület | kézi port | – | – | lezárva |
| 0.21.0 | #3834 | fix(ui): make active panel tabs visually distinct | B | kihagy: a Qt6 téma már kiemeli az aktív fület | kézi port | – | – | lezárva |
| 0.21.0 | #4075 | platform tests: take NVENC_SERIAL in every NVENC test, fixes hangs under plain cargo test | B | kihagy: nem alkalmazható a CFA4-re | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4083 | platform tests: take NVENC_SERIAL in every NVENC test, fixes hangs under plain cargo test | B | kihagy: nem alkalmazható a CFA4-re | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4276 | test(ui): align performance harness clock with worker yields | B | kihagy: egui teljesítményteszt | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4712 | media: stabilize odd-sized YCbCr TIFF oracle fixtures | B | átvesz | a fájl nincs a CFA4-ben | U1-B | #1931 | PR nyitva |
| 0.21.0 | #5029 | fix(interchange): report unusable FCPXML lanes on the live import path | B | kihagy: a #2255 átvétele lefedi | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #5074 | Fix PSD merged row decoding and memory use (#778) | B | kihagy: nem alkalmazható a CFA4-re | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #3067 | 媒体路径相对项目文件存储 | C | átvesz | kézi port | U1-C18 | – | ágon, PR a #1931 után |
| 0.21.0 | #3070 | Store media paths relative to the project file | C | átvesz | kézi port | U1-C18 | – | ágon, PR a #1931 után |
| 0.21.0 | #3214 | platform: read VA-API pictures through vaDeriveImage | C | vár: GPU-s mérés a referenciagépen (D12) | kézi port | – | – | vár |
| 0.21.0 | #3222 | platform: export a decoded VA-API surface as DMABUF (Linux) | C | vár: GPU-s mérés a referenciagépen (D12) | kézi port | – | – | vár |
| 0.21.0 | #3953 | export: say which encoder ran, and when hardware encoding fell back to software (#3952) | C | átvesz | kézi port | U1-C22 | – | ágon, PR a #1931 után |
| 0.21.0 | #4657 | export: mix the loudness range once and refine over the stored mix | C | már megvan | kézi port | – | – | lezárva |
| 0.21.0 | #4661 | export: APV 4:4:4 profiles carry full-resolution chroma (#4656) | C | átvesz | kézi port | U1-C15 | – | ágon, PR a #1931 után |
| 0.21.0 | #4669 | export: mix the loudness range once and refine over the stored mix | C | átvesz | kézi port | U1-C14 | – | ágon, PR a #1931 után |
| 0.21.0 | #4674 | Updates: take the [upstream]-libs crates from [upstream]-libs main at 47b6bbad | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4709 | Captions and exact time formats come from [upstream]-libs | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4710 | codecs: resampled audio does not depend on where a read starts | C | átvesz | kézi port | U1-C15 | – | ágon, PR a #1931 után |
| 0.21.0 | #4741 | export: parts of a job reuse the frame renderers of the previous part | C | vár: mérés után (D13) | kézi port | – | – | vár |
| 0.21.0 | #4742 | codecs: use shared craft-video VP8 decoder | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4745 | interchange: use shared EDL parser and writer | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4748 | Test numbered WebP sequence import | C | átvesz | tisztán | U1-C11 | – | ágon, PR a #1931 után |
| 0.21.0 | #4752 | Audio: decode standalone MP3 with craft-audio | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4754 | test: locate CLI executable in relocated nextest archives | C | kihagy: a felső projekt CI-jéhez tartozó tesztigazítás | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4773 | refactor(codecs): route MJPEG through craft-jpeg | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #4779 | Move [upstream] H.264 encoding to [upstream]-libs | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4799 | interchange: retry FCPXML media truncated by layout depth | C | átvesz | kézi port | U1-C23 | – | ágon, PR a #1931 után |
| 0.21.0 | #4815 | cfb: use shared craft-cfb without changing AAF mapping | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4841 | markers: validate markers.add durationFrames | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.21.0 | #4846 | codecs, export: DNxHD / DNxHR from craft-video; remove crates/dnx ([upstream]-libs #778) | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4847 | refactor(media): cut TGA decoding over to [upstream]-libs | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #4848 | media: DPX stills from craft-dpx ([upstream]-libs #778) | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4849 | codecs: HE-AAC through craft-audio's SBR decoder; drop local upsampler, ADTS and LATM glue ([upstream]-libs #778) | C | kihagy: HE-AAC SBR a külső könyvtárból (D7: onnan csak A és B) | kézi port | – | – | lezárva |
| 0.21.0 | #4852 | media: use shared range-backed WAV reader and writer | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4853 | interchange: use shared Bento container for OMF | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4854 | interchange: use shared PCM essence wrappers | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4856 | interchange: use shared OMF schema reader and writer | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4857 | export: use shared streaming PCM file encoding | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #4858 | interchange: use shared AAF schema reader and writer | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4860 | export: use shared OpenEXR scanline writer | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4861 | export: use shared Targa and DPX writers | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4862 | codecs: use shared Y4M stream parser | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #4863 | codecs: use shared interleaved PCM decoder | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4864 | export: use shared ADTS configuration and header | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4865 | dng: use shared lossless JPEG decoder | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4869 | Use shared DNG processing and camera metadata | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4870 | Use shared CinemaDNG capture metadata | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4871 | Use shared typed DNG opcode parameters | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4872 | Route OTIO through shared timeline interchange | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4873 | Route FCPXML through shared timeline interchange | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4874 | Route FCP7 XML through shared timeline interchange | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4875 | Use shared uncompressed video decoding | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4876 | Preserve the diagnostic limit in shared EDL parsing | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4877 | Use shared JPEG metadata and sample conversion | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4878 | Use shared video and audio codec configuration parsing | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4879 | Use shared DVD and Blu-ray LPCM decoding | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4880 | Use shared native project file grammar | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4882 | Use shared JSON-RPC line adapter for MCP | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4883 | Use shared authenticated control protocol | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #4899 | interchange: read and write ALE through craft-timeline | C | kihagy: átállás külső könyvtárra, ALE a CFA4-ben saját (D7) | kézi port | – | – | lezárva |
| 0.21.0 | #4900 | Preserve tolerant optional OTIO marker color imports | C | kihagy: a külső könyvtárra átállás utáni igazítás; a CFA4 saját OTIO-olvasója marad (D7) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #4904 | project: resolve pin target indices once per layout | C | vár: mérés után (D13) | kézi port | – | – | vár |
| 0.21.0 | #4924 | Stills: replace local Radiance HDR decoder with craft-hdr | C | kihagy: a meglévő HDR-olvasó cseréje külső könyvtárra (D7) | kézi port | – | – | lezárva |
| 0.21.0 | #5005 | engine: migrate legacy still sizes and Motion anchors on open | C | kihagy: függ az állóképek EXIF-tájolásától, ami nincs a CFA4-ben; ha az bekerül, újra kell dönteni | kézi port | – | – | lezárva |
| 0.21.0 | #5006 | Export: software MJPEG through shared JPEG encoder | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.21.0 | #5069 | still: decode PSD composite via craft-psd Merged | C | átvesz: a D csoport PSD-tétele viszi, saját Rust-olvasóval (terv 13.2) | a fájl nincs a CFA4-ben | – | – | tervezett (D) |
| 0.21.0 | #5132 | media: use shared OpenEXR scanline inflation | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #5134 | Delegate [upstream] media cancellation to the shared request context | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #5171 | export: use the shared writer for 8-bit PNG stills | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #5174 | export: use shared craft-png writer for 16-bit PNG stills | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | tisztán | – | – | lezárva |
| 0.21.0 | #5192 | 778: use the shared writer for 16-bit RGBA TIFF stills | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #5319 | Move craft-fcproj-format to [upstream]-libs 33fb95c7 and use its shared schema v19 | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.21.0 | #1311 | Double-click the value graph to add a keyframe | C+D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.21.0 | #2351 | Slip Monitor: a live four-up in the Program monitor while slipping | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #2726 | Script: organize takes against screenplay lines | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #3215 | gpu: 10-bit video uploads as its codes, with no half-float conversion | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #3232 | ui: Lumetri Scopes computed off the UI thread | C+D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.21.0 | #3318 | Move the example control port off 9876 and report collisions clearly | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4763 | Use shared ProRes codec in [upstream] | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4793 | Properties panel: a text property change applies to every selected text clip (#4625) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4917 | Pin [upstream]-libs crates to [upstream]-libs main dc6adc3f | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #5090 | Adopt the shared AGENTS.md (RFC-0072) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #5214 | [upstream]: move to [upstream]-libs next (minimal port) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #5350 | ui: rename the Graphics and Titles menu to Graphics | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #1854 | #1540: engine.execute over the control channel never opens a parameter dialog | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #2359 | Add a hex field to colour parameters in Effect Controls | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #2425 | #2421: the layout in use when the app closes comes back at the next launch, saved workspace or not | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #3077 | Export: play and scrub the selected range before exporting | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #3218 | ui: playback on a slow source - short queue, newest picture | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4578 | #2960: target narrow gaps in context menus | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4655 | playhead: stepping or an edit-point jump stops playback | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4760 | Project panel: Reveal in Project brings back a list scrolled sideways | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4774 | tests: a ruler press while stopped is not counted across the scrub linger | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.21.0 | #4782 | Project panel: Reveal in Project scrolls to the source clip | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4836 | playhead: stepping or an edit-point jump stops playback | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.21.0 | #4837 | tests: a ruler press while stopped is not counted across the scrub linger | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.21.0 | #1681 | Pin craft-timeline and craft-captions to [upstream]-libs main | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #2577 | CI: prove the GPU tests run on lavapipe; fail when they skip | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #3714 | bs: Add Bosnian (bs) to the interface languages | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #3725 | Export: background jobs render on threads of their own, at lowered priority on macOS (ADR 0002) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4649 | CI (Windows): clippy and tests of the crates with Windows-only code | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4686 | CI: use the shared git-sources check | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4746 | Open update release notes in the desktop browser | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4751 | ci: provision fonts for coverage tests | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4816 | docs: bring ROADMAP.md and parity assessment current through 2026-11-15 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4829 | CI: build the web release with [upstream]-fonts | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4905 | Contributors: add gmrmad1's name for the About window | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4906 | dng: pin craft-raw to the bounded lossy-tile allocation ([upstream]-libs #1884) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #4925 | Stills: integrate shared YCbCr TIFF decoder and contributor orientation work | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5051 | chore(dng): bump craft-raw and craft-tiff to [upstream]-libs main | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5054 | chore(interchange): bump craft-aaf and craft-timeline to [upstream]-libs main | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5149 | deps: align the shared media cancellation context | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5158 | chore: bump craft-media-source to 6a061a30 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5159 | media: use shared animated-image signature detection | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5191 | chore(deps): update shared pins without changing [upstream] schema v17 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5201 | ci(release): forward [upstream]_SERVICES_DISPATCH_TOKEN secret | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5207 | ci(release): publish scheduled nightly prereleases | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5209 | revert: restore scheduled release.yml dry-run on main | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5225 | packaging(linux): support co-installable nightly packages | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5251 | Use the shared nightly launcher template | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5256 | Switch on supervised nightlies on the nightly-signer branch | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5283 | Nightly: stop blocking a refused launch on macOS | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5312 | ci: notify [upstream]-services on release state changes | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5340 | Roll out nightly signing pin, macOS Resources/docs layout, and profile reopen fix | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5351 | ci(nightly): enable all signed Linux package formats (deb, rpm, appimage, flatpak, oci, arch) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.21.0 | #5352 | ci: pin [upstream]/[upstream]-common-actions to @main universally | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.1 | #4170 | audio: bound project-driven buffer sizes before allocating | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.20.1 | #4229 | codecs: bound the search for a random-access sample and honour cancellation in it | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.20.1 | #4260 | tests: write artifacts into a fresh private temp folder instead of a predictable name | A | átvesz | kézi port | – | – | tervezett |
| 0.20.1 | #4264 | engine, ui: default screenshot, session log and voice-over folders go in a private temp folder | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.20.1 | #4187 | codecs: evict interior GOP cache frames when both ends are protected | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.20.1 | #4104 | audio-dsp: validate stored remix plans so pieces cannot stack on one output | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.20.1 | #4225 | render: refuse mixer graphs whose latency or compensation delays are absurd | C | átvesz | kézi port | U1-C2 | – | ágon, PR a #1931 után |
| 0.20.1 | #4659 | export: say what each deflate table test proves | C | kihagy: csak tesztmegjegyzés | kézi port | – | – | lezárva |
| 0.20.1 | #4666 | export: OpenEXR ZIP/ZIPS reuses the deflate hash tables across a frame's chunks | C | átvesz | kézi port | U1-C14 | – | ágon, PR a #1931 után |
| 0.20.1 | #4676 | Audio codecs and Ogg come from [upstream]-libs | C | kihagy: átállás a felső projekt közös külső könyvtárára (D7: onnan csak A és B javítás jön) | kézi port | – | – | lezárva |
| 0.20.1 | #4672 | ci: run Harden-Runner on every job | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.1 | #4675 | Updates: take craft-update from [upstream]-libs main at 6e03f65bf | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.1 | #4678 | Fix Flatpak updates and bump to 0.20.1 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.1 | #4684 | CI: nightly release dry run | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.0 | #4191 | project: index pin targets and bound pin chains | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.20.0 | #4211 | mpeg2v: stop decoding pictures once an access unit has overflowed | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.20.0 | #4218 | render: bound Lightning, Write-on, Warp Stabilizer smoothing and Simple Text work | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.20.0 | #4237 | render: cap the effect scale a mismatched stored media width can produce | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.20.0 | #4238 | audio-dsp, aac, dng: bound the remix joint loop, the encoder's batch copying, pack depth and tag merging | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.20.0 | #4263 | codecs, dng: refuse a LATM payload longer than its frame and a raw sample vector shorter than its image before | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.20.0 | #3000 | #2633: the scrub playhead no longer waits for the audio device | B | kihagy: az egui hangkimenetét érinti, Windows-mérés | kézi port | – | – | lezárva |
| 0.20.0 | #4208 | hevc: a failed decode call keeps only the newest queued pictures | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.20.0 | #4233 | engine: stream Render Audio previews to disk instead of sizing buffers from the segment length | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.20.0 | #2558 | #2553: fall back to the integrated GPU when the chosen one can't draw to the window | C | kihagy: a felső alkalmazás saját ablakának indítása, a CFA4-ben nincs megfelelője (egui nincs) | kézi port | – | – | lezárva |
| 0.20.0 | #4107 | cfb: look children up through a sorted per-storage name index | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.20.0 | #4184 | engine: size proxy and scene-detect work from the media, not stored durations | C | átvesz: függ a #1931 beolvadásától | kézi port | – | – | tervezett |
| 0.20.0 | #4194 | export: write a reserved GIF output through its handle | C | átvesz: függ a #1931 beolvadásától | kézi port | – | – | tervezett |
| 0.20.0 | #4227 | render: do not give style runs without glyphs a colour group, and hold graphic shadow values to their range | C | átvesz | kézi port | U1-C2 | – | ágon, PR a #1931 után |
| 0.20.0 | #4230 | av1: refuse a chunk that shows an absurd number of pictures | C | átvesz: függ a #1931 beolvadásától | kézi port | – | – | tervezett |
| 0.20.0 | #4240 | engine: hold each clip once in Frame Hold Options and stop Project Manager folder walks following links | C | átvesz | kézi port | U1-C3 | – | ágon, PR a #1931 után |
| 0.20.0 | #4243 | media, engine, export, cli: read only regular files, and check before opening | C | átvesz | kézi port | U1-C2 | – | ágon, PR a #1931 után |
| 0.20.0 | #4616 | Graphics start: a failed fallback goes back up, and the error lists every mode tried (#2581) | C | kihagy: a felső alkalmazás saját ablakának indítása, a CFA4-ben nincs megfelelője (egui nincs) | kézi port | – | – | lezárva |
| 0.20.0 | #4617 | Graphics start: test the mode in a child process first, so a hanging driver moves on or reports (#1061, #2634) | C | kihagy: a felső alkalmazás saját ablakának indítása, a CFA4-ben nincs megfelelője (egui nincs) | kézi port | – | – | lezárva |
| 0.20.0 | #4560 | #2960: grey out Ripple Delete on a gap a sync-locked clip blocks | C+D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.20.0 | #4235 | ui: do not size waveform peak buffers from a claimed duration | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.20.0 | #4261 | xtask: bound the parity reference walk and report grouping, and the preview server's threads | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.0 | #4585 | Docs: fix Ultra Key article in the monitor eyedropper comment | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.0 | #4644 | tools: split spec table cells by line instead of a backtracking regex (SonarCloud S8786) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.20.0 | #4662 | Release: [upstream] v0.20.0 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.19.0 | #4047 | ogg: keep demuxing past many damaged pages, warn when recovery gives up | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.19.0 | #4049 | ogg: Opus timing cannot overflow on extreme granule positions | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.19.0 | #4065 | ogg: keep demuxing past many damaged pages, warn when recovery gives up | A | már megvan: tartalma a #4047 sorában (U1-A2) | kézi port | – | – | lezárva |
| 0.19.0 | #4067 | ogg: Opus timing no longer overflows on extreme granule positions | A | már megvan: tartalma a #4049 sorában (U1-A2) | kézi port | – | – | lezárva |
| 0.19.0 | #1077 | #1065: DNG raw settings, faster decode, opcode lists, lossy JPEG DNG | B | halaszt: DNG kodek, külön vizsgálatot igényel | kézi port | – | – | tervezett |
| 0.19.0 | #1354 | fix(ui): Effect Controls consumes Clear and Ripple Delete even with no target | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.19.0 | #3110 | perf(av1): CDEF on padded rows per 64x64 filter block | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.19.0 | #3114 | perf(av1): full-pel copy path for motion compensation | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.19.0 | #3116 | perf(av1): loop restoration per stripe with row buffers and box sums | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.19.0 | #3184 | perf(h264): dequantise and place residual coefficients while decoding them | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.19.0 | #3207 | perf(h264enc): diamond sub-pel refinement and ordered P partition search | B | halaszt: kézi átírást igényel | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.19.0 | #3283 | codecs: read 2 KiB instead of 16 KiB of each picture for AVC reordering at open | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.19.0 | #4046 | ogg: CRC-32 slice-by-16, open() 3-5x faster | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4050 | mpa: faster synthesis filterbank, Layer I/II decode about 2.5x faster, output bit-identical | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4052 | ac3: read bits through the shared BitReader instead of one bit at a time | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4059 | ogg: CRC-32 slice-by-16, open() 3-5x faster | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4062 | flac: per-order predictor kernels and merged partition sums, encoding ~1.6x faster, output byte-identical (#40 | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4063 | mpa: faster synthesis filterbank, Layer I/II decode ~2.5x faster, output bit-identical | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4068 | ac3: read bits through the shared BitReader instead of one bit at a time | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.19.0 | #4539 | Fix #4538: remove unused AV1 row-band setter | B | kihagy: a CFA4 használja ezt a beállítót | tisztán | – | – | lezárva |
| 0.19.0 | #1413 | #65: CommandSpec carries which target keys a command takes by name | C | átvesz | kézi port | U1-C16 | – | ágon, PR a #1931 után |
| 0.19.0 | #3108 | chore(av1): remove dead code, the unused bitstream dependency and hand-copied spec tables | C | kihagy: csak belső átrendezés, képességet nem ad | kézi port | – | – | lezárva |
| 0.19.0 | #3147 | audio-dsp: narrow the public API to what other crates use | C | kihagy: csak belső átrendezés, képességet nem ad | kézi port | – | – | lezárva |
| 0.19.0 | #3148 | audio-dsp: two channels per complex FFT in the STFT effects | C | vár: mérés után (D13) | kézi port | – | – | vár |
| 0.19.0 | #3149 | audio-dsp: phaser, click remover and binauralizer recover from NaN and inf input | C | átvesz | kézi port | U1-C6 | – | ágon, PR a #1931 után |
| 0.19.0 | #3152 | audio-dsp: every effect recovers from one NaN or inf input sample | C | átvesz | kézi port | U1-C6 | – | ágon, PR a #1931 után |
| 0.19.0 | #3153 | audio-dsp: crossfade convolution reverb impulse changes | C | átvesz | tisztán | U1-C6 | – | ágon, PR a #1931 után |
| 0.19.0 | #3180 | h264: intra prediction from a u8 edge line with per-mode loops | C | vár: mérés után (D13) | kézi port | – | – | vár |
| 0.19.0 | #3205 | h264enc: honour threads: 1, reuse MbInfo buffers, add raw-YUV bench | C | átvesz | kézi port | U1-C17 | – | ágon, PR a #1931 után |
| 0.19.0 | #3294 | vp9: best-fit buffer pool, no clearing of recycled strip planes and mode info | C | átvesz | tisztán | U1-C5 | – | ágon, PR a #1931 után |
| 0.19.0 | #993 | #977: MP3 export with a clean-room Layer III encoder | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #1880 | Naming: Color Grading and Video Scopes for Lumetri; External Video Output | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #1962 | Timeline: box selection and Select All include captions | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #3547 | Enable Feet + Frames (35mm / 16mm) and Frames display formats | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4093 | New Item and File > New put the item in the open bin | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4127 | Lumetri: export a clip's grade as a .cube LUT | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4307 | New Item and File > New make the item in the open bin | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4309 | Lumetri: export a clip's grade as a .cube LUT | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #1400 | #1354: Backspace in Effect Controls removes the selected effect, not the clip | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4060 | captions: the export dialog lets you choose the caption track | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.19.0 | #4094 | Number fields: no change is applied when a step hits the range limit | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4220 | captions: the export dialog lets you choose the caption track | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.19.0 | #4306 | Number fields: Up/Down step the value while typing in it | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4381 | Effect Controls: Scale Width is greyed out while Uniform Scale is on | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4407 | Effect Controls: Scale Width is greyed out while Uniform Scale is on | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4541 | Lumetri LUT export: export the clip the panel shows and name what the LUT leaves out | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.19.0 | #4416 | Release: refresh contributor credits for each release (#4415) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.19.0 | #4420 | [upstream]-web: window.[upstream] takes its request functions from craft-web-api | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.19.0 | #4537 | Updates: the updater reports installing, ready, installed and failed, and installs at exit | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.19.0 | #4565 | Updates: take craft-update from [upstream]-libs main at 1b34eba41 | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4029 | Interchange export: saturate timecodes and PCM fields on hostile project values | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.18.0 | #4048 | ogg: bound the packet list open() builds at 256 MiB | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4101 | dnx: cap decoded frame memory and reject repeated scan line indices | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4110 | captions: bound caption outline dilation work | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.18.0 | #4115 | security(mcp): bound queued parse-error replies so unread output stalls input | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.18.0 | #4121 | captions: cap the CEA-708 text an MCC import retains | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4140 | project: bound the speaker index a transcript word may carry | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.18.0 | #4186 | render: bound subclip recursion in the preview cost estimate | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.18.0 | #4199 | media: validate offline slate audio before allocating silence | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.18.0 | #4200 | render: cap Long Shadow and Glint lengths at the picture extent | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4203 | codecs: cap the decoded samples a standalone file or Vorbis stream keeps in memory | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4214 | media: bound still pixel count and YCbCr TIFF strips before allocating | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.18.0 | #4216 | interchange: refuse repeated AAF storage ownership and bound weak paths, Bento names and FCP7 link lists | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.18.0 | #4228 | codecs: bound AVI window copying, packet reads, H.264 head collection and decoded-packet caches | A | átvesz | kézi port | U1-A4 | #1806 | PR nyitva |
| 0.18.0 | #1684 | Speed/Duration ▸ Maintain Audio Pitch time-stretches a clip's audio instead of resampling it | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #2845 | interchange: AAF/OMF audio tracks keep their names | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #3938 | M10.7: fix per-character Stroke and Stroke 2 controls | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #3954 | fix(timeline): the Mix row's level sets the Mix fader (#3765) | B | kihagy: a Qt6-ban a Mix sor csak olvasható | kézi port | – | – | lezárva |
| 0.18.0 | #3994 | codecs: an MP4 edit rounded to the movie timescale keeps the last frame | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.18.0 | #4003 | fix(ui): Remove Attributes says that ticked attributes are removed (#3789) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4012 | fix(#3653): Timeline clicking it brings the Program monitor to the front of its group | B | kihagy: a Qt6-ban a Program monitor középen van, nem takarható füllel | kézi port | – | – | lezárva |
| 0.18.0 | #4016 | fix(ui): shortcuts need exactly their modifiers | B | kihagy: a QShortcut pontos módosítókat vár | kézi port | – | – | lezárva |
| 0.18.0 | #4030 | lumetri.presetThumbnails: write through the host and keep the grid to the presets | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4038 | captions: TTML export writes the track language, import keeps it (#4025) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4070 | fix(render): an opaque 8-bit still becomes the canvas, not a region over a zero-filled one | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4112 | interchange: an OTIO item at a sample rate no longer sets the sequence rate (#4111) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4118 | fix(timeline): a marquee takes only the track rows its own pane shows (#2978) | B | kihagy: a Qt6 idővonalon nincs kijelölőkeret | kézi port | – | – | lezárva |
| 0.18.0 | #4190 | flac: consume encoder batches by offset instead of draining per frame | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4198 | engine: do not keep opened sources in relink search results | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.18.0 | #4201 | engine: keep a shortcut preset named "active" from replacing the active set | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.18.0 | #3341 | feat(web): a host bridge for embedding pages, ?host=parent and data-host="page" | C | kihagy: webes beágyazás, nem célplatform (R5.1) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.18.0 | #3343 | feat(web): a host bridge for embedding pages, ?host=parent and data-host="page" | C | kihagy: webes beágyazás, nem célplatform (R5.1) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.18.0 | #3844 | Preserve same-second autosave snapshots | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #3936 | Only decode percent escapes made of hex digits in file URLs | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #3946 | cli: a missing project stops a save in place before it opens | C | átvesz: függ a #3926-tól | a fájl nincs a CFA4-ben | U1-C21 | – | ágon, PR a #1931 után |
| 0.18.0 | #3949 | #3948: Time interpolation applies when a clip's frame rate differs from the sequence's | C | átvesz | kézi port | U1-C5 | – | ágon, PR a #1931 után |
| 0.18.0 | #3959 | #626: unsupported H.264 fails as unsupported at any slice QP | C | már megvan | kézi port | – | – | lezárva |
| 0.18.0 | #3983 | Read TTS fractions with denominator 1 as "over one" | C | átvesz | kézi port | U1-C5 | – | ágon, PR a #1931 után |
| 0.18.0 | #3987 | interchange: AAF top-level composition carries the registered Usage_TopLevel (#3986) | C | átvesz | kézi port | U1-C7 | – | ágon, PR a #1931 után |
| 0.18.0 | #3996 | interchange: EDL media relinked with Align Timecode lands on the file's own time (#3990) | C | átvesz | kézi port | U1-C8 | – | ágon, PR a #1931 után |
| 0.18.0 | #4000 | interchange: EDL clips named only by clip name are missing, not made offline (#3997) | C | átvesz | kézi port | U1-C7 | – | ágon, PR a #1931 után |
| 0.18.0 | #4004 | Import by a relative path: '..' climbs out of the document folder, and media paths are resolved once (#3998, # | C | átvesz | kézi port | U1-C5 | – | ágon, PR a #1931 után |
| 0.18.0 | #4018 | Image-sequence export reports the stills it wrote, not the path it was given | C | átvesz | kézi port | U1-C10 | – | ágon, PR a #1931 után |
| 0.18.0 | #4020 | engine: AAF/OMF export takes bitDepth as "24" too, and refuses anything but 16 or 24 (#4019) | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #4036 | captions: SCC and MCC export name the characters they drop or replace (#4023) | C | átvesz | kézi port | U1-C8 | – | ágon, PR a #1931 után |
| 0.18.0 | #4041 | project: ducking.against takes the type names setType takes (#4039) | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #4066 | ogg: stop reading when the packet list passes 256 MiB | C | átvesz: függ a #1931 beolvadásától | kézi port | – | – | tervezett |
| 0.18.0 | #4089 | media: say which colour values no tag gave (#4086) | C | átvesz | kézi port | U1-C15 | – | ágon, PR a #1931 után |
| 0.18.0 | #4105 | captions: escape a TTML cue's unclosed '<' tail in one pass | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4106 | avi: hold child chunks to their container so lists cannot overlap | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4108 | dng: budget SubIFD references before reading and queueing them | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4109 | apv: size the auxiliary alpha frame only after its tiles decode | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4116 | engine: timeline.move reads a time object and names an entry it cannot use (#4113) | C | átvesz | kézi port | U1-C13 | – | ágon, PR a #1931 után |
| 0.18.0 | #4117 | engine: the Metadata panel's Out Point is the last frame kept (#4114) | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #4120 | audio-dsp: the full-rate sync peak sets the polarity, not the coarse one (#4119) | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.18.0 | #4122 | gpu: export draws Push transitions on the GPU | C | átvesz | kézi port | U1-C11 | – | ágon, PR a #1931 után |
| 0.18.0 | #4123 | edit: look up higher-track transcript coverage by binary search | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4133 | interchange: EDL and OMF export reports name the video tracks they leave out (#4132) | C | átvesz | kézi port | U1-C12 | – | ágon, PR a #1931 után |
| 0.18.0 | #4168 | engine: merge imported presets through a name index | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4183 | engine: leave unselected items' source graphics out of a selection export | C | átvesz | kézi port | U1-C3 | – | ágon, PR a #1931 után |
| 0.18.0 | #4188 | hevc: do not carry the previous segment's entry points into dependent slices | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4189 | tts: look for a pause marker's closing bracket only a marker's length ahead | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4192 | dng: reject zero or over-16-bit sample depths before unpacking | C | átvesz | tisztán | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4195 | speech: validate the Whisper attention head count | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4204 | h264: refuse slices that overlap macroblocks the picture already decoded | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4221 | text: lay out overlapping runs, visual runs and wrapped lines without rescanning | C | átvesz | kézi port | U1-C2 | – | ágon, PR a #1931 után |
| 0.18.0 | #4223 | project: cut the speaker name copied into each derived transcript word | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4224 | edit: search transcript phrases in one pass | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4231 | h264, hevc: refuse a decode call that starts an absurd number of pictures | C | átvesz | kézi port | U1-C1 | – | ágon, PR a #1931 után |
| 0.18.0 | #4245 | export: pick the cheaper resample axis order and refuse short sources in the 8-bit conversions | C | átvesz | kézi port | U1-C15 | – | ágon, PR a #1931 után |
| 0.18.0 | #4255 | logging: escape control characters in a log message so it stays one record | C | átvesz | tisztán | U1-C3 | – | ágon, PR a #1931 után |
| 0.18.0 | #1580 | #1221: H.264 High 10 and High 10 Intra export in the built-in encoder | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #2632 | Drag and drop folders in project media | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #2719 | Import Premiere .prfpset files and add Presets folder context menu | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #3032 | render, gpu: adjustment layers composited on the GPU | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #3484 | render: turn display-rotated video on the GPU (#3467) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #4010 | Name Apple Intermediate Codec and show why a clip is unreadable (part of #3646) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #4087 | gpu: the off-screen instance reads wgpu's flag variables (#4084) | C+D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.18.0 | #1665 | Projects: Open Project asks to save unsaved changes first | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #3708 | Monitor: full-screen Program monitor cinema mode (#3652) | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.18.0 | #4234 | About: credits tables fit without side-scrolling and their columns resize | D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.18.0 | #4356 | Timeline: a dragged transition snaps like a trimmed clip (#4328) | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.18.0 | #3964 | i18n(zh-cn): translate the 41 strings the report listed as missing | E | tulajdonosi döntés | – | – | – | tervezett |
| 0.18.0 | #3090 | docs: explain video fades and audio volume keyframes (#2973) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #3935 | Reject '+'-signed audio channel numbers in EDL import | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #3960 | i18n(ru): translate the 64 strings the missing-translations report listed (#1674) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #3961 | Strip leading BOM in WebVTT parse even without a signature | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4002 | macOS: keep AppKit's Touch Bar observers when AccessKit drops (no crash on quit) | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4102 | web: check MP4 sample extent before allocating its buffer | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4103 | web: load only a same-origin http(s) app in the WebCodecs read-error harness | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4212 | mxf: resolve a source package's repeated track references once | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4303 | Pass the Linux signing key to the release workflow | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.18.0 | #4370 | Copy the shared house rules into AGENTS.md | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.17.0 | #3680 | dng: bound lossless-JPEG decoding by the data it has and reject shared tile bytes | A | átvesz | kézi port | U1-A2 | – | PR nyitva |
| 0.17.0 | #3673 | fix(graphics): Style buttons show and toggle the Type-tool selection | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.17.0 | #3768 | Bokeh Blur: gather through a kernel of whole-pixel weights, 5x faster on the GPU | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.17.0 | #3806 | Timeline: the playhead glides during playback instead of jumping a frame at a time | B | halaszt: a Qt6 idővonal teljes újrarajzolása kellene 10 ms-onként; külön lejátszófej-réteg nélkül nem éri meg | kézi port | – | – | tervezett |
| 0.17.0 | #3854 | fix(ui): a project file dropped on the window opens it (#3843) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.17.0 | #3871 | fix(ui): the Project panel's Zoom sizes List thumbnails and the Freeform canvas (#3774) | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.17.0 | #3900 | fix(ui): Save Arrangement refuses an unknown bin (#3774 follow-up) | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.17.0 | #3303 | Apply background mask tracking in headless sessions | C | átvesz | kézi port | U1-C9 | – | ágon, PR a #1931 után |
| 0.17.0 | #3603 | Parse AVI stream numbers as decimal | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3688 | render: Luma Key can key out brights (#2648) | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3721 | G13: TikTok, Instagram Reels and YouTube Shorts export presets | C | átvesz | kézi port | U1-C7 | – | ágon, PR a #1931 után |
| 0.17.0 | #3743 | text: count trailing spaces at a hard line end into the alignment width | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3747 | effects: give 4-Color Gradient a position for each colour | C | átvesz | kézi port | U1-C7 | – | ágon, PR a #1931 után |
| 0.17.0 | #3781 | Ignore leading byte order mark in SRT parser | C | átvesz | tisztán | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3783 | Read sub-dollar amounts without a zero major unit in TTS | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3790 | Reject zero, negative and non-finite FPS in ALE import | C | átvesz | kézi port | U1-C4 | – | ágon, PR a #1931 után |
| 0.17.0 | #3792 | Refuse non-finite curve coordinates in effects.setParam | C | átvesz | kézi port | U1-C11 | – | ágon, PR a #1931 után |
| 0.17.0 | #3827 | Clamp negative EDL dissolve/wipe durations to 0 on import | C | átvesz | kézi port | U1-C11 | – | ágon, PR a #1931 után |
| 0.17.0 | #3839 | Handle sub-two 3D LUT sizes | C | átvesz | tisztán | U1-C11 | – | ágon, PR a #1931 után |
| 0.17.0 | #3872 | Serialize bridge render_frame calls so parallel requests get their own frame (#3837) | C | átvesz | kézi port | U1-C13 | – | ágon, PR a #1931 után |
| 0.17.0 | #3899 | engine: mask discard test checks the cancel flag, not the worker's timing | C | átvesz | kézi port | U1-C11 | – | ágon, PR a #1931 után |
| 0.17.0 | #3926 | cli: --save runs on one project take turns, so no edit is lost | C | átvesz | kézi port | U1-C20 | – | ágon, PR a #1931 után |
| 0.17.0 | #3930 | Read decades like 1990s as plural years in TTS normalizer | C | átvesz | tisztán | U1-C11 | – | ágon, PR a #1931 után |
| 0.17.0 | #3776 | History: each step shows the icon of the tool or command that made it | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.17.0 | #3816 | Export: the time left counts down between batches; the status bar shows it once a second, in place | C+D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.17.0 | #3735 | Effect Controls: double-clicking a property's name resets it | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.17.0 | #3744 | ui: say where the project was saved in the status bar | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.17.0 | #3749 | Focus the Source monitor when a clip is opened in it (#3669) | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.17.0 | #3795 | Play/Stop once per Space press, not on key repeat | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.17.0 | #3897 | ui: media browser test re-maximizes after Shift+O opens Source | D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.17.0 | #3784 | i18n(sv): translate 49 new strings | E | tulajdonosi döntés | – | – | – | tervezett |
| 0.16.0 | #512 | fix(gpu): the export device avoids Intel's crashing Vulkan driver too | A | kihagy: nem Linux x86_64 cél | kézi port | – | – | lezárva |
| 0.16.0 | #1716 | cfb: reject NUL in entry names, checked sector arithmetic, allocation-free name compare | A | átvesz | tisztán | U1-A1 | – | PR nyitva |
| 0.16.0 | #1996 | Properties: the Style row's buttons show the selected characters' bold, italic, caps and underline | A | átvesz (Qt6) | kézi port | – | – | tervezett |
| 0.16.0 | #2024 | fix(shortcuts): dialog commands the engine defaults can be bound to a key | A | átvesz (Qt6) | kézi port | – | – | tervezett |
| 0.16.0 | #936 | fix(export): a failed encoder factory does not stop the next one | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #1424 | ui: keep the waveform anchored while a remix drag previews | B | kihagy: a Qt6-ban nincs remix-húzás előnézet | tisztán | – | – | lezárva |
| 0.16.0 | #1644 | fix(linux): add an "All files" filter to the Open Project dialog | B | kihagy: a Qt6 megnyitóablakban már van All files | kézi port | – | – | lezárva |
| 0.16.0 | #1700 | fix(codecs): read the frame rate phone clips average to | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #1701 | fix(codecs): read AC-3/E-AC-3 MP4 layout from dac3/dec3 | B | kihagy: a CFA4 7.1-es olvasása már helyes; az átvétel 6 csatornára rontaná | kézi port | – | – | lezárva |
| 0.16.0 | #1887 | fix(timeline): preview every track a Project drop fills | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2036 | fix(interchange): an imported document lands in the current bin | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2066 | fix(captions): VTT parse decodes the writer's cue-text arrow escape | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2103 | fix(engine): enable Reveal Nested and Join Through Edits only when they can act | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2106 | fix(ui): disable the Project panel's Clear and Automate buttons with nothing selected | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2223 | fix(timeline): Track Select tools skip locked tracks | B | átvesz | tisztán | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2659 | fix(ui): submit clip dialogs on Enter key | B | kihagy: a QDialog kezeli az Entert | tisztán | – | – | lezárva |
| 0.16.0 | #2670 | fix(export): lock export settings and cancel active job on button click | B | kihagy: a Qt6 export sorba kerül, nincs zárolandó ablak | kézi port | – | – | lezárva |
| 0.16.0 | #2780 | h264/hevc: reject huge ue(v) fields instead of wrapping past range checks | B | halaszt: kézi átírást igényel | kézi port | – | – | tervezett |
| 0.16.0 | #2801 | test: track tile coverage in the AV1 regression fixture | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #3023 | timeline: Edit Marker keeps a duration the user did not change | B | kihagy: a Qt6-ban nincs markerszerkesztő ablak | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.16.0 | #3465 | render: add a Three-Way Color Corrector effect | B | átvesz | kézi port | U1-B | #1931 | PR nyitva |
| 0.16.0 | #2873 | edit: ripple sync-locked captions with deleted items | C | átvesz | tisztán | U1-C15 | – | ágon, PR a #1931 után |
| 0.16.0 | #3030 | platform: VideoToolbox export takes the RGBA pictures and converts them itself | C | kihagy: macOS (R5.1) | a fájl nincs a CFA4-ben | – | – | lezárva |
| 0.16.0 | #3171 | hevc: SAO border lines through the vectorised edge run | C | vár: mérés után (D13) | kézi port | – | – | vár |
| 0.16.0 | #3200 | h264enc: pay back single-pass VBR/CBR overshoot within a short clip | C | már megvan | kézi port | – | – | lezárva |
| 0.16.0 | #3367 | edit: slip on frame-held no-length media has no floor either | C | átvesz | kézi port | U1-C15 | – | ágon, PR a #1931 után |
| 0.16.0 | #1435 | Add shared custom colors and complete marker editing | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3094 | graphics: gradient stops in Properties can carry opacity | C+D | tulajdonosi döntés | a fájl nincs a CFA4-ben | – | – | tervezett |
| 0.16.0 | #3388 | timeline: address review of the Track Select caption move | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3746 | Integration: backlog round r1 (244 PRs) | C+D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #1445 | ui: highlight selected items in the project bin | D | tulajdonosi döntés | tisztán | – | – | tervezett |
| 0.16.0 | #2443 | [upstream]App::toast is gone; engine toasts reach the status bar | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3372 | Properties: the arrow keys move the caret in a number field | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3374 | ui: Thai fallback font for file and clip names | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3431 | ui(lumetri): a plain click places a point on the curve | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3563 | timeline: a box selection follows the audio scroll and the scroll its rows were laid out at | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3573 | effects: add Set as Default Transition to the Effects panel context menu | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3633 | ui: draw a floating panel's menu in its own window | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3655 | Select the whole value when a single-line text field gains focus | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #3671 | Source monitor: no Move range hand until both In and Out are set | D | tulajdonosi döntés | kézi port | – | – | tervezett |
| 0.16.0 | #1953 | fix(macos): Edit menu copy and paste go to the graphic text being edited | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #2116 | docs: record the PSD import in the parity doc and gaps | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #2814 | docs(platform): update FFI architecture decision | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #3361 | render: document and pin Responsive Design - Time scope | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #3755 | docs: tidy agent, contributor and asset docs | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #3756 | Updates: shared check-result dialog from craft-update | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #3814 | packaging(flatpak): add OCI image build and GHCR publishing helper | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |
| 0.16.0 | #3821 | ci(xtask): print the i18n report without recompiling the workspace | F | kihagy: nem Linux x86_64, CI, kiadás, dokumentáció vagy infrastruktúra | – | – | – | lezárva |

### U1 külső kodekkönyvtár (D7): A és B átvételek (2026-12-24)

A `v0.21.1`-hez rögzített állapotig (`a4db799`, a könyvtár neve és címe a `NOTICE`-ban), csak javítás és a
regressziós tesztje; a könyvtár függőségként nem került be. Az egui-kódot nem érinti.

| Terület | Átvéve (A/B) | Nem vettük át (ok) | Állapot |
| --- | --- | --- | --- |
| AV1, HEVC, H.264, VP9 dekóder | memória- és képszámkorlát, túlcsordulás, átfedő szelet, pánikvédelem | új funkciók és gyorsítások | PR nyitva |
| VP8, MPEG-2, APV, DNx, FFV1, H.264 kódoló | szegmenstérkép, elutasított egység, alfa, ismétlődő szkennsor, kontextuskorlát, VBR/CBR túllövés | ProRes dekóder szigorítás (nincs összeomlási út) | PR nyitva |
| AAC, Opus, PCM, LATM, ADTS, FLAC | csatornakiosztás, sérült folyam, SILK mid-only, korlátos elrejtés | SBR (nincs SBR dekóder), HE-AAC jelzés | PR nyitva |
| Matroska, ISOBMFF, Ogg, MPEG-TS/PS, MXF, FileReader, TGA/DPX | keretek és költségkeretek, ReferenceBlock, óra, csonka fájl, FIFO, hibatűrő foglalás | TGA 256 MiB összkorlát (elutasítana mai nagy képeket), EXR/TIFF/HDR (saját, már korlátos kód) | PR nyitva |
