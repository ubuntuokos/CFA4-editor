# CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001 v2.0 – rekonstrukció

> **Állapot:** JÓVÁHAGYVA (István, 2026-12-06), **rekonstrukció, nem az eredeti v2.0**.
> **Mi ez:** az eredeti v2.0 és teljes elemzése (2026-11-15) elveszett, nincs a repóban, és ennek a munkamenetnek sincs meg. Ez **nem az eredeti szöveg**: azt rögzíti, amit a jóváhagyott `CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` a v2.0-ról és a donorról igazolhatóan leír. Amit nem tudok igazolni, azt nem pótoltam ki; a 5. fejezet felsorolja.
> **Forrás:** kizárólag a `docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-1.0.md` (`main`, cfa4-editor), a sorszámok erre vonatkoznak.

## 1. Mi volt a v2.0 (amit a terv rögzít)
- Neve: CFA4-VIDEO-SCRAPING-APIS-ADOPTION-001 v2.0. A tulajdonos elemzésre adta át, a teljes elemzés 2026-11-15-én készült (terv, 7. sor).
- Tárgya: harmadik féltől származó scraper/API-szolgáltatások (Apify és társai) átvétele külső videóforrások eléréséhez. A donor egy Apify-szereplő-katalógus (terv, 6. fejezet, 433–451. sor).
- Sorsa: az EXTERNAL-SOURCES-001 v1.0 a v2.0 **helyébe lép** (terv, 7. sor); a v2.0 kérdéseit a V-1–V-14 döntések zárták le (11. fejezet).

## 2. Mit rögzít a terv a donorról (@`25f6cb31`)
- A VIDEOS szakasz teljes gépi bejárása: `settings/APIFY_ACTORS.md:29076–30361`, 979 tétel. A többi kategóriát nem nézték át.
- Nincs LICENSE, ezért „all rights reserved” (licensing.md:12–13, 102).
- Minden linken affiliate-paraméter van (`fetch_apify_actors.js:11`).
- Maga a donor figyelmeztet a platform-ÁSZF-re és a GDPR-ra (`README.md:167`, `170`).
- A „production-ready” állítás (`README.md:92`, vö. 160) nem ellenőrizhető; a terv nem használja.
- A hét tiltott kategória jelzőszámai (a donor tételei közül): vízjel-eltávolítás 36, nézettség-generálás 2, cookie-alapú hozzáférés 12, residential proxy 61 („proxy”), email- és telefonszám-gyűjtés 37, felnőtt tartalom 12, kommentgyűjtés 166 („comment”).

## 3. Mit döntöttek a v2.0 kérdéseiben (István, 2026-11-15)
| V | Döntés |
|---|---|
| V-1 | A donort nem vesszük át, csak piaci jelzésként használjuk. |
| V-2 | Harmadik féltől származó scraperek (S2) teljesen kizárva. |
| V-3 | Saját fizetős kulcs most nem. |
| V-4 | Hivatalos kulcsos API-k elhalasztva, csak külön ADR-rel. |
| V-10 | A hét tiltott kategória bekerül a tervbe, kód nélkül. |

A v2.0 többi tartalma (a lehetőségek, az értékelésük, az ajánlás) a terv szövegéből nem állítható vissza.

## 4. Hatás a jelenlegi tervekre
Nincs. Az EXTERNAL-SOURCES-001 minden döntése a saját 11. fejezetében van, és nem függ a v2.0 szövegétől. Az F1 terv és az F0 sem hivatkozik a v2.0 tartalmára.

## 5. Ami nem állítható vissza
- A v2.0 eredeti szövege, szerkezete, verziótörténete (v1.x → v2.0).
- Az elemzés teljes szövege és a v2.0 saját ajánlása.
- A donor tartalma a hivatkozott sorokon túl; a donor tára nem ennek a projektnek a tárolója, ebből a munkamenetből nem érem el.

## 6. Jóváhagyás
István 2026-12-06-án jóváhagyta, hogy a rekonstrukció változatlanul a `docs/plans/` alá kerüljön. Az eredeti v2.0 csak akkor írható újra, ha a donor- és az AI_modules-tár elérhető; kitalált tartalom nem kerül bele.
