# F3 hibainjektálás (CFA4-RENDER-INTEGRATION-PLAN-001, F3-5)

**Dátum:** 2026-12-28. **Mérőeszköz:** `crates/render/tests/f3_fault_injection.rs`. **Hatókör:** az F3-1…F3-3
modulok (`graph`, `scheduler`, `checkpoint`). A modulok még nincsenek bekötve a renderelőbe, ezért a bekötött
úton (export, `cfa4-tasks` sor) a hibainjektálást az F3 bekötő szelete ismétli meg.

| Hiba | Hogyan injektáltam | Elvárás | Eredmény |
|---|---|---|---|
| Kimerülő memória | véletlen submit/next/finish/cancel sorozat, 20 mag × 20 000 lépés; a költség akár a keret 1,5-szerese; RAM- és VRAM-keret | foglalt RAM/VRAM sosem haladja meg a keretet, a sor korlátos marad, a végén 0 foglalás (nincs szivárgás), pánik nincs | PASS |
| Sérült checkpoint | 20 000 véletlen sérülés (bájtfelülírás, csonkolás, beszúrás, törlés, két érvényes fájl összefűzése, zaj) | sérült fájl sosem fogadódik el másként, mint az eredeti vagy a másik érvényes fájl | PASS |
| SIGKILL mentés közben | az író gyerekfolyamat folyamatosan menti az újabb checkpointot, a szülő véletlen 20–100 ms után SIGKILL-lel kilövi, 30 kör | a fájl sosem sérült, sosem lép vissza, a gráf- és beállítás-hash és a számok összetartoznak | PASS (30 körből legalább 10-ben haladt az író) |
| Lassú I/O | nincs injektálva | a mentés nem akaszt meg más munkát | **nem mérhető felhőből**, fizikai teszt (lásd lent) |

## Érzékenység-ellenőrzés
A SIGKILL-teszt nem üres: a `save` átmeneti módosításával (temp fájl és átnevezés helyett közvetlen írás) a
teszt már a 0. körben elbukik (`a kill left a damaged checkpoint: checkpoint file is cut short`). A módosítást
visszavontam, a kódban nincs nyoma.

## Korlátok
- A sérülés-teszt és a SIGKILL-teszt a `checkpoint` modult méri; a részleges kimeneti fájl hosszát a hívó veti
  össze az `output_bytes`-szal, ez a bekötés szelete.
- A SIGKILL-teszt a felhős konténer fájlrendszerén fut. Áramkimaradás (a gép, nem a folyamat leáll) ezzel nem
  modellezhető: az `fsync` hatását valódi lemezen kell mérni.
- Az AC-08 (SIGKILL: 0 csonka végleges kimeneti fájl) mérése az exportra a C0 jelentésben van; ez ugyanazt az elvet
  a checkpointra is bizonyítja.

## Elhalasztott fizikai teszt (R1.15)
Lassú I/O (például lassú, hálózati vagy majdnem tele lemez) és áramkimaradás a referenciagépen: a `deferred-physical-tests.md`
új sora követi.

## Reprodukálás
`cargo test -p cfa4-render --release --test f3_fault_injection` (kb. 2 s).
