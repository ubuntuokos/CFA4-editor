# CFA4-VIDEO-EXTERNAL-SOURCES-001 – döntések, 2026-12-10 21:31 (Budapest)

Állapot: JÓVÁHAGYVA – végleges (FINAL-1.0), István, 2026-12-10 21:36 (Budapest): „Jóváhagyom és véglegesítsd”. Nem megvalósítási engedély; a tervmódosítás és a docs-PR külön kérésre indul.

Alap: /workspace/cfa4-editor-ext-sources-audit-2026-12-10.md (ubuntuokos/CFA4-editor, main a2385623).
István: „az összes javaslatod elfogadom, jegyezd fel eldöntöttnek”. Ez nem megvalósítási engedély; a végrehajtáshoz külön kérés kell.

- D-1 Azonosító: a jóváhagyott eredeti b48d7eb2… marad; a tárolóbeli 53ea7cc7… neve „FINAL-1.0 + 2026-12-06 pontosítás + 2026-12-07 5.1 módosítás”; 789d621c… csak átcímkézés.
- D-2 5.1: marad az új szabály (CFA4_FETCH, ha nem üres; különben a futó program melletti cfa4-fetch). A fejlécbe kerül egy sor István 2026-12-10-i megerősítéséről.
- D-3 v17 → v18: külön tervmódosítás írja át a törzs 11 „v17” helyét (AC-10, V-6 is) és az elavult „a main-re nem került fel” mondatot.
- D-4 FIOK-1.0 átvezetése: ugyanebben a tervmódosításban a 4.5, az 5.6 és a 6. fejezet tiltólista 3. sora a FIOK-1.0 szerint frissül.
- D-5 Titokhely: a Secret Broker (FIOK C-1, a későbbi döntés). A Broker elkészültéig a belépés blokkolt (C-2); az 5.6 ennek megfelelően frissül.
- D-6 K-1 nem zárult le: a szolgáltatólista csak jelöltmag. Leíró csak soronkénti ellenőrzés és legal_gate után készülhet.
- D-7 Dailymotion: most nem kerül leíróba (ÁSZF 4.3, 2.6, 6.1(ix)); csak írásos engedély vagy jogi tisztázás után vehető elő.
- D-8 Lista: a http:// végpontok (CollegeHumor, SproutVideo, Ustream) kizárva, amíg https nincs igazolva; az „összegzésből” jelölt sorokat használat előtt ellenőrizni kell.
- D-9 F0 (#37): csak olvasásos összevetés a terv 8. fejezetével; ha egyezik, elfogadott, eltérés esetén külön döntés.
- D-10 F3: az 5. fejezet eltérési táblázata külön md-fájlban, külön jóváhagyással készül, mielőtt az F3 a 3.2 után folytatódik; az F3.1–F3.2 marad.
- D-11 F6: a PG-4 kapuig blokkolt marad.
- D-12 Elavult hivatkozások (#2088, #2089, #2143, #1387, VISION/SECURITY sorszámok): egy javító docs-PR-ben, a D-3/D-4 tervmódosítással együtt, előzményjegyzettel.
- D-13 Sorrend: a FIOK-1.0 felülírja a SZOLGALTATOLISTA 1.C „bejelentkezés kizár” előszűrését; a lista ennek megfelelően frissül.
