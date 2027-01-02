# Localization parity

> **Nem cél / Non-goal (2026-10-30):** a Windows-, macOS- és Android-paritás nem cél. A CFA4 kizárólag Ubuntu/Kubuntu 26.04 AMD64-re készül; a célalkalmazás más platformokon elérhető funkciói csak a Linuxra átültethető részükben számítanak. Az Apple-formátumok (ProRes, Apple Log, QuickTime/MOV) támogatása formátum, nem platform, ezért marad. / Windows, macOS and Android parity is not a goal; CFA4 targets Ubuntu 26.04 AMD64 only. Apple formats stay supported.

> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-11-10 · **Change:** minor (all catalogs in the top-level `i18n/`; Hungarian complete in both frontends) · **Target:** Adobe Premiere Pro 2026 (26.5.2)

Per-language status of CFA4's interface. Premiere 26.5.2 ships 10 interface languages (the
installed bundle's `.lproj` folders): German, English, Spanish, French, Italian, Japanese, Korean,
Portuguese (Brazil), Russian, Simplified Chinese.

## How it works

Edit ▸ Language (also Settings ▸ General, `general.interfaceLanguage`) switches the interface and
persists across restarts; System Language (the default) follows the OS's or browser's preferred
languages and falls back to English. Commands `app.language.<english|japanese|spanish|portuguese|ukrainian|chinese|german|russian|french|indonesian|italian|korean|hungarian|british|australian>`
are reachable over the control channel. One catalog per language,
the top-level `i18n/<code>.tsv`, used by the Qt GUI (format in the header of `es.tsv`; owner decision 2026-11-09: every CFA4 translation lives there); UI code wraps strings in
`tl!("…")` / `tlf!("…{name}", name)`, and registry names (effects and their parameters, settings,
commands, panels, workspaces, presets) are translated where they are drawn. Searches match the
displayed labels as well as English sources. Tests fail when a `tl!` literal, a menu label or a
registry name has no Spanish entry; `zh-cn.tsv` must also cover every `tl!` literal and menu
label; `ja.tsv`, `fr.tsv`, `pt-br.tsv` and `de.tsv` have the same entries but are not yet required by tests
(French and German must cover the core menus, Brazilian Portuguese every menu label, and neither may keep an
entry without a Spanish one). Engine error messages, the
control channel, the CLI and MCP stay English.

Fonts come from an external font directory (`CFA4_FONTS_DIR`, all
official releases) or an installed system face; without one, switching to Japanese or Chinese is
refused with a message (Simplified and Traditional Chinese alike). Simplified Chinese is picked for
`zh`, `zh-CN`, `zh-SG`, `zh-Hans`; Traditional Chinese for `zh-TW`, `zh-HK`, `zh-MO`, `zh-Hant`. Ukrainian uses the bundled Cyrillic interface fonts. Vertical text in titles
is supported. The interface is not mirrored right to left; only captions (timeline blocks, the
Text panel list when not being edited) are laid out in reading order. The title engine
(`crates/text`, harfrust + bidi) lays out right to left, but Arabic titles are reported broken (#395).

## New strings: complete catalog rule (owner decision 2026-12-19; unified 2026-12-21)

Nobody wants an application that mixes languages, so a **new** interface string is not done until the whole catalog has it: all **32 full** catalogs (`i18n/<code>.tsv` except `en-gb`/`en-au`; the US-English source is in the code, and `en-gb`/`en-au` list only the spellings that differ) at **100%**. Owner decision 2026-12-21 unifies this across all CFA4 plans: every full catalog must be at **100%** under `python/tests/test_i18n_complete.py`, superseding earlier 98% or `hu`/`es`-only wording. There is no "translated into two or three languages" state. `python/tests/test_i18n_complete.py` enforces 100% coverage for every key in `i18n/required/*.keys` and every Qt literal added since `origin/main`, rejects a translation that is a copy of the English source, checks placeholders and British spellings (`en-gb.tsv`), and keeps the number of Qt strings a catalog lacks from growing (`i18n/required/baseline-missing.json`, shrink-only ratchet). Strings added by AI translation without native review are marked in the project's plan (CFA4-ACCEL-G5-REMAINING-001, D12). Pre-existing historical gaps are tracked and steadily reduced via `i18n/required/baseline-missing.json`.

## Machine pre-translation (L-14, plan CFA4-FEJLESZTESI-ELLENOR-001 point 19; owner decision 2026-12-29)

`hu` and `es` rows are human-reviewed. In another language a machine pre-translation is allowed (L-14), and the
catalog says so in its header: `# machine-translated-rows: N` (N = rows not yet reviewed by a native speaker).
`scripts/ci/i18n_check.py` then says REVIEW REQUIRED (it never blocks) when N is above 20 % of the catalog's rows,
when `hu` or `es` declares any, or when `docs/development/deferred-physical-tests.md` has no row naming the
catalog (R1.15). The PR description names the machine pre-translation. N is lowered as rows are reviewed.

## Status

Measured 2026-10-10 by counting entries in each catalog. The denominator is the union of all
catalogs' sources (**3,498 strings**); strings not yet wrapped in `tl!` and engine messages are
not in it, so real coverage is somewhat lower than shown. Estimates calibrated from #449 (Japanese,
whole interface, one PR) at ~4–8 h per language for the catalog plus tests.

| Language | Code | UI strings | Dialogs / tooltips / help | Script support | Native review | Status | To `full` |
|---|---|---|---|---|---|---|---|
| English (US) | en | 3,498 (100%, source) | yes; no help docs in-app | Latin | n/a | **full** | — |
| English (UK) | en-gb | the source with British spelling where it differs (`en-gb.tsv`: colour, centre, favourite, -ise…; ~200 entries); System Language picks it for `en-GB` and `en-IE` | as English | Latin | not recorded | **full** | — |
| English (Australia) | en-au | the British catalog plus `en-au.tsv` (Australian differences; none yet); System Language picks it for `en-AU` and `en-NZ` | as English | Latin | not recorded | **full** | — |
| Simplified Chinese | zh-cn | 3,485 (99.6%) | dialogs, Settings, effects, shortcuts, status; engine errors English | CJK font fallback; system IME via winit | not recorded | partial | 6–10 h + review |
| Spanish | es | 3,496 (99.9%) | as above | Latin | not recorded | partial | 4–8 h + review |
| Hindi | hi | 0 (0%) | — | **no Devanagari shaping in the interface** | — | none | 30–50 h (shaping in UI + catalog + fonts) |
| Arabic | ar | 0 (0%) | — | **no RTL interface layout**; fallback fonts and shaping in the interface, captions in reading order, other text in the interface's left-to-right run order; titles broken (#395) | — | none | 40–70 h |
| French | fr | 3,526 (same entries as Spanish) | as Spanish | Latin (bundled fonts) | not recorded; welcome | partial (#498) | review |
| Portuguese (Brazil) | pt-br | 3,541 (same entries as Spanish) | as Spanish | Latin (bundled fonts) | not recorded; welcome | partial (#859) | review |
| Indonesian | id | 3,541 (same entries as Spanish); must cover the core menus, no entry without a Spanish one | as Spanish | Latin (bundled fonts); System Language also maps the legacy `in` code | not recorded; welcome | partial (#867) | review |
| Japanese | ja | 3,487 (99.7%) | as zh-cn; system-font kanji may pick the Chinese fallback (#547) | CJK fonts, vertical title text | not recorded | partial | 4–8 h + review |
| German | de | 3,590 (same entries as Spanish); must cover the core menus, no entry without a Spanish one | as Spanish | Latin (bundled fonts) | menus yes (#630); the rest not recorded, welcome | partial | review |
| Korean | ko | 3,573 (same entries as Spanish) | as Spanish | installed system Hangul font (Noto Sans CJK KR, NanumGothic…); refused without one | not recorded; welcome | partial (#508) | review; Hangul in extra-fonts for the web |
| Vietnamese | vi | 0 (0%) | — | Latin with stacked diacritics (font coverage to check) | — | none | 6–12 h + review |
| *Other shipped:* Italian | it | 3,573 (same entries as Spanish); must cover the core menus, no entry without a Spanish one | as Spanish | Latin (bundled fonts) | not recorded; welcome | partial | review |
| *Other shipped:* Ukrainian | uk | 4,081 (every entry of the Spanish catalog and the Qt GUI strings; the original menu section first, then the rest from #827 and this catalog); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Cyrillic (bundled) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Russian | ru | 4,081 (as Ukrainian); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Cyrillic (bundled) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Hungarian | hu | 4,072 (every entry of the Spanish catalog and the Qt GUI strings); the tests require it to stay complete (`hungarian_covers_the_whole_interface`) | as Spanish | Latin with ő/ű (bundled fonts, `hungarian_renders_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Polish | pl | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 570 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin with ą ę ł ś ź ż (bundled fonts, `complete_languages_render_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Turkish | tr | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 500 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin with ç ğ ı İ ö ş ü (bundled fonts, `complete_languages_render_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Dutch | nl | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 503 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin with é ë ï ö (bundled fonts, `complete_languages_render_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Czech | cs | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 566 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin with č ř š ž ů (bundled fonts, `complete_languages_render_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Vietnamese | vi | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 561 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin with tone marks ơ ư ạ ế (bundled fonts, `complete_languages_render_with_bundled_fonts`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Traditional Chinese | zh-hant | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 520 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Han, needs a Chinese face like Simplified (`cjk.rs`; refused without one) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Greek | el | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 523 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Greek script (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Swedish | sv | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 424 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Serbian (Latin) | sr-latn | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 482 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin script, ekavian; Serbian locales that name the Latin script (`sr-Latn`, `@latin`) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Bulgarian | bg | 4,072 (every entry of the Spanish catalog and the Qt GUI strings; 451 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Cyrillic; verbal-noun commands | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Georgian | ka | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 407 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Georgian script; needs an extra-fonts or installed Georgian face | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Danish | da | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 351 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Finnish | fi | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 375 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Lithuanian | lt | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 158 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Croatian | hr | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 149 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Kazakh | kk | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 144 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Cyrillic (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Slovenian | sl | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 144 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Estonian | et | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 177 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Latin (bundled fonts) | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Serbian (Cyrillic) | sr | 4,073 (every entry of the Spanish catalog and the Qt GUI strings, transliterated from sr-latn; 482 from craft-i18n); the tests require it to stay complete (`complete_languages_cover_the_whole_interface`) | as Spanish | Cyrillic (bundled fonts); `sr`, `sr-RS`, `sr-Cyrl` and other Serbian locales | not recorded; welcome | **full** (catalog) | review |
| *Other shipped:* Telugu | te | 4,073 (every entry of the Spanish catalog and the Qt GUI strings; 197 from craft-i18n) | as Spanish | Telugu script: Qt shapes it with an installed Telugu face (Noto Sans Telugu, Lohit Telugu…) | not recorded; welcome | **full** in the Qt GUI (catalog) | — |

UI strings are catalog entries (the non-comment lines of `i18n/<code>.tsv`; English counts the
source strings in the code), so the rows were measured at different times: at this change the
Spanish and German catalogs both have 3,590 entries, German every Spanish one. Strings added
later may stay English in German until translated; only the core menus are required.

Premiere also ships Italian and Russian, which we now cover like Spanish.

**Localization dimension:** 9 of the 12 key languages near-complete (English, Spanish, Japanese,
Simplified Chinese, French, Portuguese (Brazil), Indonesian, Korean, German), 3 none (Hindi, Arabic,
Vietnamese); against Premiere's 10 languages we cover all 10. **~35%, 150–230 h** for all twelve to `full` plus Italian and Russian, of which the script
work (RTL and complex shaping in the interface) is the largest and least parallel part.
Every language needs native-speaker review (human).

**Not supported languages (owner decision 2026-12-20, `CFA4-FINAL-PLAN` L-22).** Hindi (`hi`) and Arabic (`ar`) are **not supported
languages**: they are not in `LANGUAGES` (`python/cfa4_qt/i18n.py`) and have no catalog. The rows above stay for the record. Adding one
needs a new owner decision and its own plan (RTL interface layout, Devanagari shaping, fonts; #395 for Arabic titles).

**Updates (L-26).** There is no apt repository or Flathub entry; an update is the replacement of the released package, checked
against `SHA256SUMS.txt`, and the interface makes no network update check.

## DeckLink (CFA4-DECKLINK-001 §10.1)

State of the DeckLink texts (F1a.11; updated in F7.8, F8.2 and the Qt6 panels). The host and the engine give machine codes and English text; the interface translates what the user sees.

| Surface | Status |
|---|---|
| `io.*` methods of `cfa4-cli serve` (F1a.9) | no interface text yet: control channel, errors and MCP stay English; no `tl!` string and no menu entry exist, so no catalog row is due |
| `RecordReport.lost` (F1a.8) | machine codes (`dropped_frames`, `format_change`, `markers`) with English detail; the interface text for them comes with the recording status in the Qt6 panels |
| `AFD:` row of the Info panel (F3.4.5) | the signal name of SMPTE ST 2016-1, the same in every language; a row `AFD:` → `AFD:` in all 32 full catalogs (`i18n/required/CFA4-DECKLINK-001.keys`), none in `en-gb`/`en-au`; the read-only marker is the Metadata panel's existing one |
| "Desktop Video not installed" guidance, busy card, tally, signal state | not written yet (F1b, F7.8); each needs a `tl!`/`tlf!` string and the complete catalog rule above |

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2027-01-01 | minor | DS8a (CFA4-DESIGN-SYSTEM-001 §11.12): two theme names, "Charcoal" and "Classic" (`theme.THEMES`), in all 32 full catalogs (own words, AI translation, no native review; the Hungarian "Szén" and "Klasszikus" are for the owner to read); en-gb and en-au spell them the same. |
| 2027-01-01 | minor | DS8b (CFA4-DESIGN-SYSTEM-001 §11.12): two workspace names, "Viewer Focus" and "Bin and Monitors" (`window_menu.PRESET_WORKSPACES`), in all 32 full catalogs (own words, AI translation, no native review; the Hungarian names are for the owner to read); en-gb and en-au spell them the same. |
| 2027-01-02 | minor | CFA4-DECKLINK-001 F3.4.5: the `AFD:` row of the Info panel in all 32 full catalogs (`i18n/required/CFA4-DECKLINK-001.keys`); `AFD` joins the technology names of `test_i18n_complete.py` |
| 2026-12-24 | minor | DS5 (CFA4-DESIGN-SYSTEM-001): the new CFA4 theme's name is the product name "CFA4", which every catalog already has (en-gb and en-au spell it the same); the design package's labels are checked against `es.tsv` and `hu.tsv` by `test_design_contrast.py` |
| 2026-12-24 | minor | CFA4-FFMPEG-SKILL F4: 97 new interface strings of the Media Operations / Job Monitor panel (`i18n/required/CFA4-FFMPEG-SKILL-F4.keys`) in all 32 full catalogs and 6 British spellings in `en-gb`. AI translation, no native review (plan CFA4-FFMPEG-SKILL-PLAN-001 "Nyelvi támogatás" L11; fixes come as targeted issues, CFA4-ACCEL-G5-REMAINING-001 D12) |
| 2026-12-20 | minor | Hindi and Arabic recorded as not supported languages (FINAL-PLAN L-22); no update repository, update by package replacement (L-26) |
| 2026-11-10 | minor | Polish (pl) added, complete: 4,072 entries (570 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Turkish (tr) added, complete: 4,072 entries (500 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Dutch (nl) added, complete: 4,072 entries (503 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Czech (cs) added, complete: 4,072 entries (566 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Vietnamese (vi) added, complete: 4,072 entries (561 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Traditional Chinese (zh-hant) added, complete: 4,072 entries (520 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI; zh-TW, zh-HK, zh-MO and zh-Hant locales now pick it |
| 2026-11-10 | minor | Greek (el) added, complete: 4,072 entries (523 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Swedish (sv) added, complete: 4,072 entries (424 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-10 | minor | Serbian, Latin script (sr-latn) added, complete: 4,072 entries (482 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI; every Serbian locale uses it until a Cyrillic catalog exists |
| 2026-11-11 | minor | Bulgarian (bg) added, complete: 4,072 entries (451 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Georgian (ka) added, complete: 4,073 entries (407 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI; egui adds an extra-fonts or installed Georgian face (none is bundled) and otherwise keeps English, like Korean; one new string in every complete catalog |
| 2026-11-11 | minor | Danish (da) added, complete: 4,073 entries (351 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Finnish (fi) added, complete: 4,073 entries (375 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Lithuanian (lt) added, complete: 4,073 entries (158 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Croatian (hr) added, complete: 4,073 entries (149 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Kazakh (kk) added, complete: 4,073 entries (144 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Slovenian (sl) added, complete: 4,073 entries (144 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Estonian (et) added, complete: 4,073 entries (177 imported from craft-i18n), in egui's Edit ▸ Language, Settings, System Language and the Qt GUI |
| 2026-11-11 | minor | Serbian in Cyrillic script (sr) added, complete: 4,073 entries, transliterated from sr-latn (482 imported rows from craft-i18n); Serbian locales now get Cyrillic unless they name the Latin script (`sr-Latn`, `@latin`), in egui and the Qt GUI |
| 2026-11-11 | minor | Telugu (te) added, complete: 4,073 entries (197 imported from craft-i18n), in the Qt GUI only (View ▸ Language, System Language for `te` locales); egui cannot shape Telugu, so it is not offered there (owner decision 2026-11-11) |
| 2026-11-11 | minor | Russian (ru) and Ukrainian (uk) complete: 4,081 entries each (the translations of #827 moved into the top-level catalogs, the 33 strings still missing added); 8 new strings from main (Smart Cut audio, tracker, DCP naming) in every complete catalog |
| 2026-11-10 | minor | English (UK) and English (Australia) added (US English is the source, shown as English (US)); de, es, fr, it, ja, ko, zh-cn, pt-br and id completed (718 entries) |
| 2026-11-10 | minor | Every catalog moved to the top-level `i18n/` (owner decision 2026-11-09), one per language for egui and the Qt GUI (the Qt-only strings in a "Qt GUI" section; where the two had translated the same string differently, the Qt GUI's wording was kept); Hungarian (hu) completed (1,572 new entries) and added to egui's Edit ▸ Language, Settings and System Language |
| 2026-10-27 | minor | Ubuntu 26.04 only: the macOS app-menu entries (Settings, Hide CFA4, Hide Others) and macOS hints left the catalogs; Korean font list names Linux fonts |
| 2026-10-13 | minor | German (de) covers the whole interface: every entry of the Spanish catalog (3,590); the tests require the core menus and the macOS app menu and reject entries without a Spanish one |
| 2026-10-11 | minor | German (de) ships the menus (#630): 371 of 3,498 strings (10.6%), native-reviewed; dimension now 2 menus-only, 5 none |
| 2026-10-10 | major | Created from ROADMAP.md's "Interface localization" section; catalog coverage measured (es 3,496, ja 3,487, zh-cn 3,485, pt-br 348, uk 351 of 3,498); the 12-language table and script-support gaps added |
