# CFA4-NYILT-TITKOSITAS-001 — Nyílt titkosítás az exportban: fájlszintű AES-256 és MPEG-CENC (terv 1.0, jóváhagyva)

Állapot: **jóváhagyva** (István, 2026-12-12: „Jóváhagyom véglegesítsd”). A 8. fejezet négy kérdésére az ajánlott válaszok érvényesek: RustCrypto, E1 előbb majd E2, DASH/HLS-titkosítás nincs benne (külön döntéssel később). A terv nem kerül implementáló PR-ba.
Issue: #653. Kapcsolódik: CFA4-AACS-001 (az AACS kikerül a nyilvános repóból; ez a terv a szabad, szabadalommentes alternatíva) és CFA4-BLURAY-001 (a lemezre írás titkosítatlan marad).
Dátum: 2026-12-12.

## Rövidítések
| Rövidítés | Jelentése |
|---|---|
| AES-256 | Advanced Encryption Standard, 256 bites kulcs |
| GCM | Galois/Counter Mode, hitelesítő (AEAD) üzemmód: titkosít és észleli a módosítást |
| CTR / CBC | Counter és Cipher Block Chaining üzemmód |
| CENC | Common Encryption, az MPEG közös titkosítási szabványa (ISO/IEC 23001-7) |
| KDF / Argon2id | Jelszóból kulcsot képző függvény; az Argon2id a jelenlegi ajánlott, memóriaigényes változat |
| AEAD | Authenticated Encryption with Associated Data |
| PSSH | Protection System Specific Header, a CENC-doboz, amely a kulcsot kezelő rendszert nevezi meg |
| DRM | Digital Rights Management, jogkezelő rendszer (kulcsszerverrel, licenccel); ez a terv **nem** DRM |

## 1. Cél és határ
- A felhasználó a **saját** kész videóját jelszóval vagy saját kulccsal lezárhatja. A kulcsot a felhasználó generálja és kezeli; nincs kulcsszerver, licenc, jogdíj, kulcs a repóban.
- Két, egymástól független út: **E1** fájlszintű titkosítás (minden kimenetre), **E2** MPEG-CENC az MP4/fMP4 kimenetre (szabványos lejátszókban kulccsal játszható).
- **Nem cél:** AACS vagy bármely más másolásvédelem; harmadik fél védett tartalmának feloldása; kulcskinyerés; DRM-integráció (Widevine, FairPlay, PlayReady). Ezek a CFA4-ban nincsenek, és a licenc- és jogi okokat a CFA4-AACS-001 rögzíti.
- Lemezre írás (BDMV, DVD) marad titkosítatlan (CFA4-BLURAY-001).

## 2. Mit kap a felhasználó
Export panelen (Qt6, `python/cfa4_qt/panels/export.py`) egy „Titkosítás” szakasz: kikapcsolva (alap), „Jelszóval (fájl)” vagy „Kulccsal (CENC, csak MP4)”. Kikapcsolva a kimenet **bájtra azonos** a mostanival. A jelszó/kulcs sosem kerül a projektfájlba, naplóba, parancssor-előzménybe vagy automatizálási állapotba; csak futás közben a memóriában él, használat után nullázódik.

## 3. E1 — fájlszintű AES-256-GCM (CFA4ENC formátum)
1. **Formátum** (nyilvános leírás `docs/formats/cfa4enc.md`, angolul): fejléc (azonosító, verzió, KDF-paraméterek, só, alap-nonce), majd 64 KiB-os szakaszok, mindegyik AES-256-GCM-mel, szakaszonként egyedi nonce (alap-nonce + sorszám) és a sorszám + „utolsó szakasz” jelző a hitelesített kiegészítő adatban (levágás és átrendezés észlelése).
2. **Kulcs:** Argon2id (memória, iteráció, párhuzamosság a fejlécben), 256 bites kulcs. A jelszó minimális hossza a felületen jelezve; gyenge jelszóról figyelmeztetés.
3. **Hol:** új `crates/crypt` (L0, csak RustCrypto-crate-ektől és `thiserror`-tól függ) a titkosítás/visszafejtés streaminggel (nem tölti be a fájlt a memóriába); az export a kész kimenetet a `.cfa4enc` fájlba csomagolja (`<név>.mp4.cfa4enc`); az eredeti, titkosítatlan ideiglenes fájl biztonságosan törlődik.
4. **Megnyitás:** a CFA4 import a `.cfa4enc` fájlt jelszó után ideiglenes, titkosítatlan másolat nélkül streamelve olvassa (`cfa4-io-core` olvasó-adapter); parancssor: `cfa4-cli decrypt`. Szabványos lejátszó nem nyitja meg, ez a konstrukció ára; erre a felületen figyelmeztetés van.
5. **Függőségek (Rust, GPL-3-kompatibilis):** RustCrypto `aes`, `aes-gcm`, `argon2`, `zeroize`, `rand_core`/`getrandom` (MIT vagy Apache-2.0). A libsodium és az OpenSSL **nem** kerül be: C-kód (R5.4, Rust először) és külön buildfüggőség. `cargo deny check` zöld kell legyen.
6. **Hibakezelés:** rossz jelszó, sérült vagy levágott fájl `Result` hiba, soha nem összeomlás (R2.1, R2.4); a hitelesítés bukása után semmi nem íródik ki a hibás szakaszból.

## 4. E2 — MPEG-CENC az MP4 kimenetre
1. **Séma:** `cenc` (AES-128-CTR) alapnak, mert a lejátszók és az ffmpeg ezt támogatja; `cbcs` (AES-128-CBC mintás) opcióként, ha az orákulum igazolja. (A CENC szabvány AES-128; a 256 bites kulcs ott nem része a szabványnak. Az „AES-256” tehát E1-re vonatkozik.)
2. **Hol:** a `cfa4-isobmff` író kiegészítése: `sinf`/`frma`/`schm`/`schi`/`tenc`, mintánkénti `senc` + `saiz`/`saio`; videónál alcsomagos titkosítás (a NAL-fejlécek tiszták, a hasznos adat titkosított), hangnál teljes minta. `pssh` csak a felhasználó által megadott rendszer-azonosítóval, alapból nincs.
3. **Kulcs:** a felhasználó adja meg (32 hex karakter kulcs + kulcsazonosító), vagy a CFA4 generál és kiír egy kulcsfájlba, amelyet a felhasználó őriz. Kulcs a kimeneti fájlba nem kerül.
4. **Ellenőrzés (orákulum):** `ffmpeg -decryption_key` visszafejti, a dekódolt kép/hang megegyezik a titkosítatlan exportéval; `ffprobe` felismeri a védett sávot; rossz kulccsal a kép értelmetlen, nem összeomlás. Az ffmpeg 9.1 csak teszt.
5. **Nem része:** DASH/HLS manifesztumok titkosítása (HLS AES-128, DASH CENC): külön fejezet lehet, ha István kéri (nyitott kérdés 3).

## 5. Rétegek és szabályok
- `crates/crypt` L0 (R5.9, `cargo xtask layers` bővítése), `unsafe` és `unwrap` nélkül (R2.2, R2.3); minden bemenetből jövő szám ellenséges (R2.4); háttérmunka `catch_unwind` alatt (R2.5).
- Új motorparaméterek (`encryption`, `encryptionScheme`), `ExportSettings` új mezői `#[serde(default)]`; a jelszó/kulcs paraméter **nem szerializálódik** (nincs `Serialize`, nincs `Debug` kimenet).
- Qt6 felület automatizálási azonosítókkal; a jelszómező az automatizálási és vezérlőcsatorna-állapotban nem látszik (R5.7). Szövegek az `i18n/*.tsv`-be (R5.8).
- Licenc: új függőségekről sor a `docs/licensing.md`-ben, ha szükséges (R3.1); nincs fizetős rész (R3.4).
- Minden crate teszttel és README-vel. Minden lépés külön PR (R1.6), friss `main`-ből.

## 6. Lépések
| Lépés | Tartalom | Átvétel |
|---|---|---|
| E1a | `crates/crypt`: formátum, KDF, streaming AES-256-GCM, formátumleírás | körbejárás-teszt (titkosít→visszafejt azonos), hibás jelszó, levágott/módosított fájl, nagy fájl memóriahasználata |
| E1b | Export-bekötés, import-olvasó, CLI `decrypt`, Qt6 szakasz, i18n | bájtazonos kimenet kikapcsolva; jelszó nem látszik naplóban/állapotban |
| E2a | CENC író az `isobmff`-ben (`cenc`), kulcskezelés | ffmpeg-orákulum: visszafejtett kép/hang azonos |
| E2b | Qt6 CENC sor, kulcsfájl, i18n; `cbcs` ha az orákulum igazolja | ffprobe és kulcs nélküli lejátszás-teszt |
Méret nagyságrendje: E1 kb. 14–18 ügynökóra, E2 kb. 14–18 ügynökóra.

## 7. Kockázat
Saját formátum (E1) karbantartási teher és nincs szabványos olvasó; ezért a formátum nyilvános és egyszerű (ismert primitívek). A CENC alcsomag-határok és az `senc` hibás értelmezése a fő hibalehetőség; az ffmpeg-orákulum fogja meg. Kriptográfiai kód külső felülvizsgálat nélkül marad: csak ismert, auditált RustCrypto-primitíveket használunk, saját primitívet nem írunk. A felületen ki van mondva: elfelejtett jelszó/kulcs esetén az adat nem állítható vissza.

## 8. Döntések (István, 2026-12-12: jóváhagyva)
1. A terv jóváhagyva (E1 és E2, DRM nélkül, kulcs a felhasználónál).
2. RustCrypto (tiszta Rust) a libsodium/OpenSSL helyett.
3. DASH/HLS-titkosítás nem része; később külön döntéssel.
4. Sorrend: E1 előbb, E2 utána.

## Változásnapló
| Dátum | Változás |
|---|---|
| 2026-12-12 | Első változat (jóváhagyásra). |
| 2026-12-12 | Jóváhagyva (István); a 8. fejezet döntésekké alakítva. |
