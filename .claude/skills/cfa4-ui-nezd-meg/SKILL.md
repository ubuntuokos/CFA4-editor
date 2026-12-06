---
name: cfa4-ui-nezd-meg
description: CFA4 Qt6 felület megnézése képernyőképpel és összevetése az előírt nézettel. Csak kérésre.
disable-model-invocation: true
argument-hint: [projektfájl]
---

# A Qt6 felület megnézése

UI-munkánál **nézd meg az eredményt**, ne csak a tesztet futtasd (`CLAUDE.md`, `docs/qt-gui.md`).

1. Építsd az engine-t: `cargo build --release -p cfa4-cli`.
2. Képernyőkép: `.venv/bin/cfa4-qt --smoke --screenshot out.png` (opcionálisan `--demo` vagy a projektfájl). A `--smoke` elindítja, megvárja az engine-t, elmenti a képet és kilép. **Ellenőrizd a kilépési kódot:** ha az engine nem indul, 60 másodperc után is készül kép, de a kód 1; ilyenkor a képet ne fogadd el, és közöld a hibát. Indítási hibának számít a hiányzó kép is (az engine nem található: a parancs azonnal kilép kép nélkül), és a várakozó hibaablak is (`EngineError`: párbeszédablak nyílik a 60 másodperces határidő előtt); a határidőnél készült kép csak azt jelenti, hogy az engine elindult, de nem jelzett vissza.
3. Nézd meg a képet (Read), és vesd össze az előírással: `plan/premiere/screenshots/` (csak a karbantartó gépén van; ha nincs, a `docs/qt-gui.md` és `docs/qt-parity.md` leírása a mérvadó). Ne kérd el a tulajdonostól a gép adatait (`docs/development/reference-machine.md`).
4. **A `--smoke` kép csak az induló nézetet mutatja** (kb. 2,5 s az engine indulása után, majd kilép; menü vagy párbeszédablak nem nyílik). Ha a változás más állapotot érint, nyisd meg azt a `--control PORT` vezérlőcsatornán át (`docs/control-protocol.md`), és úgy készíts képet. Ha a csatorna nem éri el az állapotot, mondd ki, hogy a kép csak az induló nézetet igazolja.
5. Csatold a képernyőképet a válaszhoz, írd le, mit látsz, és mi tér el.
6. Ha a Qt nem indul (nincs kijelző), írd le, mit próbáltál, és ne állítsd, hogy működik. Az egyedi UI-hiba a `python/tests/test_qt_gui.py` szerint is ellenőrizendő.
