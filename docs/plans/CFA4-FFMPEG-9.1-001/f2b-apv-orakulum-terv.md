# F2b – FFmpeg APV-kódoló mint második orákulum (terv jóváhagyásra)

**Dátum:** 2026-11-27 · **Állapot:** JÓVÁHAGYVA (István, 2026-11-27 23:49: „a javaslataid elfogadom”: A igen, B lavapipe-pal próbálva)
**Alap:** `docs/plans/CFA4-FFMPEG-9.1-001.md` F2b sora (R6), [kovetkezo-lepesek.md](kovetkezo-lepesek.md) (JÓVÁHAGYVA), ADR 0003 A1

## Cél
A `crates/apv` ma csak egy irányban van ellenőrizve: amit a saját kódolónk ír, azt az FFmpeg APV-dekódere visszaolvassa (`crates/apv/tests/oracle.rs`). Az F2b a másik irányt adja hozzá. Az FFmpeg 9.1 kódolójával készült APV-folyamot a **saját dekóderünk** olvassa vissza, és bitre egyeznie kell az FFmpeg saját dekódolásával. Így a dekóderünk egy tőlünk független kódoló kimenetén is ellenőrizve lesz, az OpenAPV mellett.

A termékbe nem kerül semmi: ez csak teszt, és ha nincs meg az eszköz, a teszt kihagyja magát.

## Első lépés: melyik kódoló érhető el (ellenőrzés)
Az FFmpeg 9.1-ben az APV-kódolás a terv szerint az `apv_vulkan`, és ehhez Vulkan-eszköz kell. A CI-futókon nincs GPU. Ezért az első lépés az, hogy megnézem, a CI-buildben és a prebuilt `ffmpeg-9.1-cfa4-1`-ben milyen APV-kódoló van (`ffmpeg -encoders`). Két eset lehet:

| Eset | Teendő |
|---|---|
| **a)** Van szoftveres APV-kódoló (pl. `liboapv`) | A teszt CI-ben is fut, GPU nélkül |
| **b)** Csak `apv_vulkan` van | A teszt Vulkan-eszközzel fut. CI-ben ez a Mesa **lavapipe** szoftveres Vulkan lehet, ha az FFmpeg Vulkan-kódolója elindul rajta. Ha nem indul, a teszt csak GPU-s gépen fut, és a CI-ben kihagyott futás egy sort kap a `deferred-physical-tests.md` listába |

Az eredményt a PR-ban nem, hanem ebben a fájlban rögzítem, mielőtt a kódolás elkezdődik.

**Eredmény (2026-11-27, az FFmpeg 9.1 forrásából):** két APV-kódoló van, az `apv_vulkan` (az FFmpeg saját kódolója, minden APV-profilt tud: 422/444/4444 10 és 12 bit, 400 10 bit) és a `liboapv` (ez maga az OpenAPV, tehát nem új, független forrás). Ezért az F2b az `apv_vulkan`-t használja, vagyis a b) eset áll fenn. A CI FFmpeg-buildjében ma nincs Vulkan (`--disable-autodetect`), és a prebuilt kiadásról ez helyben nem ellenőrizhető. A CI-build `--enable-vulkan --glslc=glslc` kapcsolót kap, futáskor pedig a lavapipe-ot használja (`mesa-vulkan-drivers`). A CI-cache revíziója `v10` lesz, ami a #1125 `v9`-e után még egy, kb. 2 órás újraépítést jelent.

## A teszt (új fájl: `crates/apv/tests/ffmpeg_encode_oracle.rs`)
1. Szintetikus képkockák (a meglévő `synthetic_frame` mintájára), legalább a 422-10 és 444-10 profillal, és ha a kódoló tudja, a 4444-gyel is.
2. Az FFmpeg 9.1 kódolja `.apv`-be (`-f apv`).
3. Két dekódolás ugyanabból a fájlból: a saját `decode_frame` és az FFmpeg APV-dekódere. A kettőnek **bitre** egyeznie kell.
4. A `probe` (profil, méret, bitmélység) egyezik a kért beállításokkal.
5. Kihagyás: ha nincs 9.1-es ffmpeg, APV-kódoló vagy Vulkan-eszköz, akkor a `cfa4_testkit` szokásos `*_or_skip` mintájával, indoklással.

## Érintett fájlok
- új: `crates/apv/tests/ffmpeg_encode_oracle.rs`
- ha kell: `crates/testkit` (egy `encoder_or_skip`-szerű segéd, ha a meglévő `encoders_or_skip` nem elég)
- ha a b) esetben lavapipe kell: a `ci-linux.yml` APV-orákulum lépése (`mesa-vulkan-drivers`)
- a terv F2b-sora: „kész” és a PR száma

Más szál fájljaihoz nem nyúl. A #1125 szintén a CI FFmpeg-telepítését módosítja, ezért ha a b) esetben a workflow-t érinteni kell, az a #1125 beolvasztása után jön.

## Elfogadás
- A teszt zöld a 9.1-gyel ott, ahol a kódoló elérhető. Ahol nem, ott indoklással kihagy.
- Nincs új termékfüggőség, és az R1 verzióellenőrzés zöld (a verzió a `packaging/ffmpeg-version.env`-ből jön).
- Ha a saját dekóder eltér, azt nem a teszt lazításával kezelem: a hibát külön jelentem, és javítási javaslatot írok.

## Jóváhagyásra
- **A)** Az F2b ebben a formában (csak teszt, a fenti lépésekkel).
- **B)** Ha csak `apv_vulkan` van: próbáljuk-e előbb a lavapipe-ot a CI-ben (javaslat: igen), vagy a teszt csak GPU-s gépen fusson.

## Eredmény a CI-ben (2026-11-28)
A kézi teljes validáció (workflow_dispatch, d73ffd6) az `apv_vulkan`-nal épített FFmpeg 9.1-gyel, lavapipe-on lefuttatta az új tesztet, `CFA4_REQUIRE_ORACLES=1` mellett, tehát kihagyás nélkül: **zöld**, 3,1 s alatt. A saját dekóder mind a kilenc esetben bitre egyezett az FFmpeg dekódolásával. Ugyanez a futás egy, a #1125-höz tartozó, később a `main`-re került tesztnél (`streams_oracle`, libx264) elbukott. Ezt a #1125-ben javítottam, és új futás indult.

**Frissítés (2026-11-28):** a #1125 javításai után az újabb teljes validáció (f994ce0) minden blokkoló jobban zöld. Csak a két nem blokkoló Qt GUI job piros. A terv F2b-sora „Kész” jelölést kapott. A #1914 Ready for review állapotban van, és a beolvasztási sorrend (#1125, utána #1914) a #1910 Gazda-issue-ban szerepel. **Az F2b lezárva.**
