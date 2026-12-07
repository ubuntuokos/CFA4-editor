# OpenUSD forrásbuild (G-USD-1 (b)): zárójelentés és G-USD-1 kérelem

**Dátum:** 2026-11-27. **Státusz:** István 2026-11-28 0:17-kor válaszolt a négy kérelemre (lásd a „Döntések” fejezetet); a G-USD-1 lezárása a végén. Terv: `CFA4-PIXAR-DONOR-001-EGYESITETT-1.1.md`, melléklet: `CFA4-OPENUSD-SOURCEBUILD-001-0.1.md`. Kód: PR #1898 (a Gazda olvasztja be, Gazda-issue #1900).
Minden mérés **egy** gépen készült (felhős konténer, gcc 13.3, Ubuntu 24.04, 4 mag), nem a referenciagépen.

## Kapuk
| Kapu | Állapot | Bizonyíték |
|---|---|---|
| SB-G1 forrás-rögzítés | **kész** | `packaging/usd-version.env`, két külön letöltésben azonos SHA-256; a címke-aláírás ellenőrzött, szint „tofu” (D-SB-4, nem hivatalos hitelesítés) |
| SB-G2 licenc- és eredetaudit | kész, **a te jóváhagyásodra vár** | `docs/audit/CFA4-OPENUSD-SOURCEBUILD-001-S2-AUDIT-2026-11-27.md`, SBOM; nem licencszkenner, az imaging/usdImaging ágat nem olvastam |
| SB-G3 reprodukálható build | **kész** (korlátokkal) | két build, 1212 fájl azonos hash; azonos telepítési prefix kell; más fordítóval/hoszttal nem próbáltam |
| SB-G4 csak oneTBB + rendszerkönyvtár | **kész** | `ldd`: csak libtbb, libstdc++, libm, libgcc_s, libc |
| SB-G5 csomagolási próba | **részben** | tar.gz (11,8 MB) és .deb (8,0 MB) kész, bájtazonos két futásban, teszttel; **AppImage és Flatpak nincs** (Flatpakhoz a D-SB-3 forrástükör kell); a .deb-et nem telepítettem, `lintian` nem futott |
| SB-G6 sandbox + fuzz | **kész** (korlátokkal) | 7 500 + 2 500 mutált fájl, nincs találat; Landlock/seccomp tesztek; mélység-, memória-, időkorlát; nem lefedettség-vezérelt; mély hivatkozáslánc csak memória/idő-korláttal védett |
| SB-G7 TOST-1.0 §6 + GPL-3 | **NYITOTT, István** | jogi értelmezést nem adok |
| SB-G8 nincs automatikus letöltés | **kész** átnézéssel | a letöltő szkriptet csak kézzel (`--yes`) és a kézi `cfa4-usd-build.yml` hívja; cargo, CI, telepítő nem |
| SB-G9 képidő-mérés a referenciagépen | **NYITOTT** | fizikai mérés kell, vagy a `docs/development/deferred-physical-tests.md` sora |

## Mit nem tudok
- A 26.04-es (újabb GCC) fordítást nem mértem: a kézi workflow (`cfa4-usd-build.yml`) kész, de még nem futott.
- A teljes `cargo xtask ci` clippy-lépése ebben a konténerben nem futott (hiányzó `alsa` fejlécek); az új crate-ek, az xtask, a `fmt` és a `layers` külön zöldek.
- Az `AppRun`/AppImage és a Flatpak SB-G5-ös követelménye nyitott.

## Kérelem
G-USD-1 **nem zárható**, amíg az SB-G7 és SB-G9 nyitott, az SB-G2 nincs jóváhagyva, az SB-G5 pedig csak részben teljesül. Kérem:
1. az SB-G2 audit jóváhagyását (vagy kifogásait);
2. SB-G7 döntést (TOST-1.0 §6 és GPL-3.0-or-later kompatibilitás, OpenUSD és OpenSubdiv);
3. SB-G9: mérés a referenciagépen, vagy a halasztás felvétele a `deferred-physical-tests.md`-be;
4. SB-G5: elfogadod-e a tar.gz + .deb szintet most, az AppImage-et és a Flatpakot pedig a D-SB-3 forrástükör döntéséig halasztva.
Az U2, F3 és a nézet csak a saját kapuik után indulhat; ezekhez nem nyúltam.

## Döntések (István, 2026-11-28 00:17: „1. jóváhagyom 2. hozd meg a döntést 3. halasztunk 4. elfogadom”)
1. **SB-G2 audit: jóváhagyva** (a „nem olvastam” korláttal együtt).
2. **SB-G7: a döntést István rám bízta; meghoztam.** Döntés: a TOST-1.0 (az Apache-2.0 azzal az egy eltéréssel, hogy a 6. szakasz a Pixar védjegyeit nem engedi) **elfogadva**, az OpenSubdiv „Modified Apache 2.0”-ja is (ott is csak a védjegyek eltérnek). Indok: az Apache-2.0 kód beépíthető GPL-3.0-or-later műbe; az USD ráadásul külön folyamatban fut, nem linkelt a CFA4 programba; a 6. szakasz csak a Pixar nevének és védjegyeinek használatát korlátozza, és a CFA4 ezeket csak a licenc szerinti eredetjelzésre használja. Feltételek: a licenc- és NOTICE-szövegek mindig a csomagban vannak; a Pixar nevét és védjegyét termékként, névként vagy ajánlásként nem használjuk. **Ez nem jogi vélemény**, hanem a tulajdonosi döntés rögzítése a delegálásod alapján; a CFA4 kiadási tilalma (RELEASE HOLD) alatt marad, és **kiadás előtt jogi átnézés** javasolt.
3. **SB-G9: halasztva.** A sor felvéve: `docs/development/deferred-physical-tests.md` (2026-11-28, „OPENUSD SB-G9”).
4. **SB-G5: elfogadva tar.gz + .deb szinten.** Az AppImage és a Flatpak a CFA4 forrástükör döntéséig (D-SB-3) halasztva.

## G-USD-1 állapot
SB-G1…G8 zárt (SB-G5 a fenti szinten, SB-G7 a fenti döntéssel), SB-G9 a szabály szerint feljegyezve: a terv §11 mércéje szerint **a G-USD-1 teljesül**, **ha István a (b) utat auditáltnak fogadja el**; ezt az 1. pont (SB-G2 jóváhagyás) tartalmazza. Az U2 többi feltétele (render C0, U2-A1…A5) változatlan; az U2 nem indult.
