# CFA4-VIDEO-EXTERNAL-SOURCES-001 – F2 szolgáltatólista (jelöltek)

> **Kanonikus példány: [CFA4-Plans `CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-SZOLGALTATOLISTA-1.0.md`](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-VIDEO-EXTERNAL-SOURCES-001-F2-SZOLGALTATOLISTA-1.0.md); ez a másolat nem érvényes** (a CFA4-Plans a legfrissebben elfogadott; István, 2026-12-25, a Plans #406 átvitel után; CFA4-PLANS-DUPLIKACIO-001 10. fejezet). A szöveg alatta változatlan.

> **Állapot:** JÓVÁHAGYVA – végleges (F2-SZOLGALTATOLISTA-1.0). Horváth István 2026-12-07-én 05:47-kor (Europe/Budapest) jóváhagyta: „jóváhagyom véglegesítsd”. A 0.3 tartalma változatlan; csak ez az állapotsor, a 4. fejezet és a fájlnév változott.
> **A jóváhagyás hatálya:** a jelöltlistára és az előszűrésre (1.C), valamint arra, hogy az ÁSZF-ellenőrzés a „valódi jelöltmaggal” ABC-sorrendben haladjon. **Szolgáltatóleíró továbbra sem készülhet** a szolgáltatónkénti `legal_gate` bejegyzés előtt.
> **Mi ez:** az F2 jogi kapu (F2–F6 terv, 3. fejezet) jelöltlistája. **Nem engedély és nem leíró**: egy sor sem kerülhet szolgáltatóleíróba, amíg az ÁSZF-ellenőrzés (`tos_source`, `tos_date`, `tos_quote`, `tos_permits`) és István `legal_gate` bejegyzése nincs meg (fő terv 4.5, 11. fejezet V-9). A fő terv nem nevez meg szolgáltatót (csak a YouTube-ot zárja ki), ezért a lista **az én javaslatom**; az „oEmbed van?” oszlopok ellenőrizetlenek, ahol nem írtam mást.
> **Szűrőszabályok** (fő terv 1.3, 6., 4.5; FIOK-1.0, D-13, 2026-12-10): a host csak a tartalom saját platformja lehet (nem aggregátor, nem Apify-jellegű S2); felnőtt tartalmú platform nem jelölt; YouTube-letöltés nincs; letöltés csak ott, ahol az ÁSZF kifejezetten engedi; a leíró https, rögzített hostokkal, saját fizetős kulcs és süti nélkül. A fiók követelmény nem kizáró ok: a felhasználó a saját fiókjával léphet be. A belépés a Secret Broker elkészültéig blokkolt (FIOK C-2, D-5).
> **Kiegészítés (2026-12-10, István):** D-7 a Dailymotiont kizárja; D-8 a CollegeHumor, a SproutVideo és a Ustream http végpontját kizárja, amíg a https nincs igazolva. István 2026-12-10 22:13-kor ugyanígy kizárta a Coub http végpontját is. Az „összegzésből” sorok használat előtt ellenőrizendők. Részletek az 5. fejezetben. A döntéslista: [CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md](CFA4-VIDEO-EXTERNAL-SOURCES-001-DONTESEK-2026-12-10.md).

## 1. Jelöltek

**Forrás:** a nyilvános oEmbed-szolgáltatónyilvántartás (`https://oembed.com/providers.json`, 188 503 karakter, a lekérdezés napja 2026-12-07). A fájl középső része (kb. az Instagram–SlideShare közötti szakasz) és a vége **nem volt szó szerint beolvasható**, ezért a lista **hiányos lehet**; a „szó szerint” sorokat a fájlból vettem át, az „összegzésből” sorokat egy modellösszegzésből (ellenőrizendők). Egy szolgáltató szerepe a nyilvántartásban **nem jelent ÁSZF-engedélyt**; a nyilvántartás maga is jelzi, hogy egyes bejegyzések halottak (a végpont 200-as nyitóoldalt ad érvényes JSON helyett).

### 1.A Az oEmbed-nyilvántartás videós szolgáltatói (64 sor, ABC-sorrendben)
| # | Szolgáltató | Honlap | oEmbed-végpont | Forrás |
|---|---|---|---|---|
| 1 | 3Q | https://3q.video/ | https://playout.3qsdn.com/oembed | szó szerint |
| 2 | 3Speak | https://3speak.tv/ | https://3speak.tv/oembed | szó szerint |
| 3 | Adilo | https://adilo.bigcommand.com | https://adilo.bigcommand.com/web/oembed | szó szerint |
| 4 | afreecaTV | https://www.afreecatv.com | https://openapi.afreecatv.com/oembed/embedinfo | szó szerint |
| 5 | Bitchute | https://bitchute.com/ | https://api.bitchute.com/oembed/ | szó szerint |
| 6 | Bluesky Social | https://bsky.app | https://embed.bsky.app/oembed | szó szerint |
| 7 | Bornetube | https://www.bornetube.dk/ | https://www.bornetube.dk/media/lasync/oembed/ | szó szerint |
| 8 | Box Office Buz | https://boxofficebuz.com | https://api.boxofficebuz.com/v2/oembed | szó szerint |
| 9 | Brightcove | https://www.brightcove.com/ | https://oembed.brightcove.com/ | szó szerint |
| 10 | bunny.net | https://bunny.net/ | https://video.bunnycdn.com/OEmbed | szó szerint |
| 11 | Clipform | https://clipform.io/ | https://api.clipform.io/v1/oembed | szó szerint |
| 12 | Clipland | http://www.clipland.com/ | https://www.clipland.com/api/oembed | szó szerint |
| 13 | Clueso | https://clueso.io | https://clueso.site/api/oembed | szó szerint |
| 14 | CollegeHumor | http://www.collegehumor.com/ | http://www.collegehumor.com/oembed.{format} | szó szerint; http végpont, kizárva amíg a https nincs igazolva (D-8) |
| 15 | Coub | http://coub.com/ | http://coub.com/api/oembed.{format} | szó szerint; http végpont, kizárva amíg a https nincs igazolva (D-8) |
| 16 | Dailymotion | https://www.dailymotion.com | https://www.dailymotion.com/services/oembed | szó szerint |
| 17 | Digiteka | https://www.ultimedia.com/ | https://www.ultimedia.com/api/search/oembed | összegzésből, ellenőrizendő |
| 18 | DTube | https://d.tube/ | https://api.d.tube/oembed | összegzésből, ellenőrizendő |
| 19 | Facebook | https://www.facebook.com/ | https://graph.facebook.com/v16.0/oembed_post | összegzésből, ellenőrizendő |
| 20 | Firework | https://fireworktv.com/ | https://www.fireworktv.com/oembed | összegzésből, ellenőrizendő |
| 21 | FITE | https://www.fite.tv/ | https://www.fite.tv/oembed | összegzésből, ellenőrizendő |
| 22 | FrameBuzz | https://framebuzz.com/ | https://framebuzz.com/oembed/ | összegzésből, ellenőrizendő |
| 23 | GloriaTV | https://gloria.tv/ | https://gloria.tv/oembed/ | összegzésből, ellenőrizendő |
| 24 | Gumlet | https://www.gumlet.com/ | https://api.gumlet.com/v1/oembed | összegzésből, ellenőrizendő |
| 25 | HippoVideo | https://hippovideo.io | https://www.hippovideo.io/services/oembed | összegzésből, ellenőrizendő |
| 26 | Ignite | https://www.ignite.video/ | https://app.ignitevideo.cloud/api/oembed | összegzésből, ellenőrizendő |
| 27 | Instagram | https://instagram.com | (végpont nem ismert) | összegzésből, ellenőrizendő |
| 28 | SOOP | https://www.sooplive.com | https://openapi.sooplive.com/oembed/embedinfo | szó szerint |
| 29 | Spotlightr | https://spotlightr.com | https://api.spotlightr.com/getOEmbed | szó szerint |
| 30 | SproutVideo | https://sproutvideo.com | http://sproutvideo.com/oembed.{format} | szó szerint; http végpont, kizárva amíg a https nincs igazolva (D-8) |
| 31 | Spyke | https://spyke.social | https://api.spyke.social/embed/oembed | szó szerint |
| 32 | Streamable | https://streamable.com/ | https://api.streamable.com/oembed.json | szó szerint |
| 33 | Streamio | https://www.streamio.com | https://streamio.com/api/v1/oembed | szó szerint |
| 34 | Supercut | https://supercut.ai/ | https://supercut.ai/oembed | szó szerint |
| 35 | Synthesia | https://www.synthesia.io/ | (AWS API Gateway végpont) | szó szerint |
| 36 | TED | https://www.ted.com | https://www.ted.com/services/v1/oembed.{format} | szó szerint |
| 37 | Tella | https://www.tella.com/ | https://www.tella.tv/api/oembed | szó szerint |
| 38 | Threads | https://www.threads.com/ | https://graph.threads.com/v1.0/oembed | szó szerint |
| 39 | TikTok | http://www.tiktok.com/ | https://www.tiktok.com/oembed | szó szerint |
| 40 | Tumblr | https://www.tumblr.com | https://www.tumblr.com/oembed/1.0 | szó szerint |
| 41 | tvcf | http://tvcf.co.kr | https://play.tvcf.co.kr/rest/oembed | szó szerint |
| 42 | Twitter | http://www.twitter.com/ | https://publish.twitter.com/oembed | szó szerint |
| 43 | UAPod | https://uapod.univ-antilles.fr/ | https://uapod.univ-antilles.fr/oembed | szó szerint |
| 44 | UnivParis1.Pod | https://mediatheque.univ-paris1.fr/ | https://mediatheque.univ-paris1.fr/oembed | szó szerint |
| 45 | Upec.Pod | https://pod.u-pec.fr/ | https://pod.u-pec.fr/oembed | szó szerint |
| 46 | Ustream | http://www.ustream.tv | http://www.ustream.tv/oembed | szó szerint; http végpont, kizárva amíg a https nincs igazolva (D-8) |
| 47 | uStudio, Inc. | https://www.ustudio.com | https://app.ustudio.com/api/v2/oembed | szó szerint |
| 48 | VEVO | http://www.vevo.com/ | https://www.vevo.com/oembed | szó szerint |
| 49 | Videfit | https://videfit.com/ | https://videfit.com/oembed | szó szerint |
| 50 | Videobot | https://videobot.com/ | https://videobot.com/embed/oembed | szó szerint |
| 51 | VidLink | https://vidlink.it | https://www.vidlink.it/api/oembed | szó szerint |
| 52 | VidMount | https://vidmount.com/ | https://vidmount.com/oembed | szó szerint |
| 53 | Vidyard | https://vidyard.com | https://api.vidyard.com/dashboard/v1.1/oembed | szó szerint |
| 54 | Vimeo | https://vimeo.com/ | https://vimeo.com/api/oembed.{format} | szó szerint |
| 55 | Viostream | https://www.viostream.com | https://play.viostream.com/oembed | szó szerint |
| 56 | Viously | https://www.viously.com | https://www.viously.com/oembed | szó szerint |
| 57 | Vlipsy | https://vlipsy.com/ | https://vlipsy.com/oembed | szó szerint |
| 58 | VLIVE | https://www.vlive.tv | https://www.vlive.tv/oembed | szó szerint |
| 59 | Wave.video | https://wave.video | https://embed.wave.video/oembed | szó szerint |
| 60 | wecandeo | https://www.wecandeo.com/ | https://play.wecandeo.com/oembed/ | szó szerint |
| 61 | Wistia, Inc. | https://wistia.com/ | https://fast.wistia.com/oembed.{format} | összegzésből, ellenőrizendő |
| 62 | X | http://www.x.com/ | https://publish.x.com/oembed | összegzésből, ellenőrizendő |
| 63 | YouTube | https://www.youtube.com/ | https://www.youtube.com/oembed | összegzésből, ellenőrizendő |
| 64 | ZnipeTV | https://www.znipe.tv/ | https://api.znipe.tv/v3/oembed/ | összegzésből, ellenőrizendő |

### 1.B A nyilvántartáson kívüli jelöltek (általános tudás és keresés; ellenőrizetlen)
| Szolgáltató | Mire jelölt | Megjegyzés |
|---|---|---|
| Bilibili | M | Kínai platform; oEmbed léte ellenőrizetlen |
| Internet Archive | M, L | Közkincs és CC anyag nagy mennyiségben (kb. 4 millió videó); licenc tételenként |
| Kick | M | Élő közvetítés; ellenőrizetlen |
| Niconico | M | Japán platform; ellenőrizetlen |
| Odysee | M | Ellenőrizetlen |
| PeerTube (példányok) | M, L | Nincs egy ÁSZF, példányonként más; sok példány CC-tartalmú |
| Rumble | M | Ellenőrizetlen |
| Twitch | M, F | Ellenőrizetlen; letöltés valószínűleg tiltott |
| VK Video | M | Ellenőrizetlen; jogi kockázat is felmerülhet |
| Wikimedia Commons | M, L | Szabad licencű fájlok; attribúció és licenc fájlonként |
| Nyílt licencű videógyűjtemények | L | A Creative Commons wiki és a VideoLAN wiki ilyen oldalak listáit vezeti; forrásnak jó, külön vizsgálat kell |

### 1.C Előszűrés (javaslat, nem döntés)
- **Nem „saját platform” (vállalati videóhosting: az ügyfelek tartalma):** pl. Brightcove, bunny.net, Gumlet, Vidyard, Wistia, SproutVideo, Streamio, uStudio, Viostream, VidMount, Wave.video, Spotlightr, Synthesia, Tella, Clueso, Supercut, Clipform, Adilo, 3Q, Ignite, HippoVideo, Videobot, Videfit, wecandeo. A fő terv 6. fejezete szerint a host csak a tartalom saját platformja lehet; ezeknél az ügyfél, nem a szolgáltató dönt a licencről. Kihagyásra javasolt.
- **Közösségi/Meta-, X- és TikTok-jellegű (fiók, alkalmazás-token vagy szigorú automatizálási tilalom várható):** Facebook, Instagram, Threads, TikTok, Tumblr, Twitter/X, Bluesky: F és GDPR-kockázat; az F2-ben külön mérlegelendő.
- **Valódi jelöltmag (saját platform, nyilvános videó):** Bitchute, Streamable, TED, Vimeo, YouTube (csak metaadat), Internet Archive, Wikimedia Commons, PeerTube, Odysee, Rumble, Bilibili, Niconico, afreecaTV/SOOP, DTube, 3Speak, GloriaTV, FITE, VEVO, VLIVE (halott lehet). A Dailymotion, a CollegeHumor, a Coub és az Ustream kikerült (D-7, D-8).
- **Kizárt:** felnőtt platformok (6. fejezet); Apify és scraperek (S2, V-2); süti vagy saját fizetős kulcs (V-3, V-10). A fiók követelmény nem kizáró ok (FIOK-1.0, D-13). A Dailymotion kizárt (D-7): csak írásos engedély vagy jogi tisztázás után vehető elő. A CollegeHumor, a Coub, a SproutVideo és a Ustream http végpontja kizárt, amíg a https nincs igazolva (D-8; a Coub: István, 2026-12-10 22:13).

## 2. Dailymotion – ellenőrzés eredménye (2026-12-07)
Forrás: `https://legal.dailymotion.com/en/terms-of-use/` („Last update: June 30, 2026”, hatályba lép 2026. július 7-én) és `https://developers.dailymotion.com/docs/embed-with-oembed` („updatedAt: 2026-09-28”). A szakaszok **közepe (6.7–8.5) nem volt szó szerint beolvasható**, ezeket nem idézem.
- ÁSZF 4.3: „Dailymotion Material may not be downloaded, copied, reproduced, distributed, transmitted, broadcast, displayed” … „without the prior written consent of Dailymotion or Dailymotion’s licensors.”
- ÁSZF 2.6: „Access by means of automated processes is expressly prohibited without a prior written approval of Dailymotion.”
- ÁSZF 6.1(ix): tiltja a tartalom „scraping, collecting, searching, extracting, downloading, copying or otherwise accessing” útját automatizált módon, „unless you have obtained express prior written authorization from Dailymotion and/or the applicable content uploader”.
- ÁSZF 3.2: a feltöltő licencet ad a felhasználóknak a tartalom elérésére, módosítására „for entertainment purposes” (a felhasználási cél kérdéses, ezt nem értelmezem).
- oEmbed végpont: `https://www.dailymotion.com/services/oembed?url=VIDEO_URL&player=PLAYER_ID`; a `player` kötelező, „Requests that omit Player are invalid and will not return a usable embed.” Válaszmezők a példában: type, version, provider_name, provider_url, title, description, author_name, author_url, width, height, html, thumbnail_url, thumbnail_width, thumbnail_height. Rate limit és attribúciós követelmény az oldalon nincs.
- **Következmény a tervre (nem jogi állásfoglalás):** a letöltési leíró az idézett szövegek alapján nem teljesíti a 4.5 szabályt. Az oEmbed-leíró Dailymotion-fiókot és lejátszó-azonosítót igényelne.
- **Döntés (D-7, István, 2026-12-10):** a Dailymotion most nem kerül leíróba. Az ÁSZF 4.3, 2.6 és 6.1(ix) miatt kizárt; csak írásos engedély vagy jogi tisztázás után vehető elő.

## 3. Javasolt folytatás
Az F2 többi sorát ugyanígy, szolgáltatónként egy ellenőrzéssel haladok (ÁSZF-szöveg szó szerinti idézettel, forrás, dátum; a végpont és a mezők), a végén szolgáltatónként egy döntési tábla István `legal_gate` bejegyzéséhez. Nulla leíró továbbra is érvényes kimenet.

## 4. Döntések (István, 2026-12-07)
1. A jelöltlista és az előszűrés (1.C) jóváhagyva.
2. Az ÁSZF-ellenőrzés a jelöltmaggal ABC-sorrendben halad; a Dailymotion kész (2. fejezet), következik a Bitchute.
3. A Dailymotion-oEmbed fiókkövetelményéről ez a 2026-12-07-i pont még nem döntött. A 2026-12-10-i D-7 lezárta: a Dailymotion kizárt (5. fejezet).

## 5. Döntések (István, 2026-12-10)

1. **D-7.** A Dailymotion kizárt. Az ÁSZF 4.3, 2.6 és 6.1(ix) miatt most nem kerül leíróba; csak írásos engedély vagy jogi tisztázás után vehető elő.
2. **D-8.** A CollegeHumor, a SproutVideo és a Ustream http végpontja kizárt, amíg a https nincs igazolva. István 2026-12-10 22:13-kor a Coub http végpontját ugyanígy kizárta, és a Coub kikerült a jelöltmagból. Az „összegzésből” sorok használat előtt ellenőrizendők.
3. **D-13.** A FIOK-1.0 felülírja az 1.C „bejelentkezés kizár” előszűrését. A fiók követelmény nem kizáró ok. A süti és a saját fizetős kulcs továbbra is kizár (V-3, V-10). A belépés a Secret Broker elkészültéig blokkolt (FIOK C-2, D-5).

## 6. ÁSZF-ellenőrzés és döntések (István, 2026-12-22)

1. **Bitchute – kizárva (M és L).** Forrás: `https://support.bitchute.com/policy/terms/` (`2024-08-28`). „Crawling or scraping the Service in any form, for any purpose without our prior written consent is expressly prohibited.” A használat csak személyes, nem kereskedelmi; nem kerül leíróba.
2. **Wikimedia Commons – elfogadva, első F2-szolgáltató (M és L).** Forrás: `https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use` (`2023-06-07`), 7. fejezet 7. pont: „Reuse of content that we host is welcome, though exceptions exist for content contributed under "fair use" or similar exemptions under applicable copyright law. Any reuse must comply with the underlying license(s).” Hostok: `commons.wikimedia.org`, `upload.wikimedia.org`. Leíró: `data/external-providers/download-wikimedia-commons.toml`, `id = "download:wikimedia-commons"`, `kinds = ["download"]`, `legal_gate = "F2-wikimedia-commons-2026-12-22"`. A feltételeket az F5 kódban kényszeríti ki (F2–F6 terv, 6. fejezet).
3. **Internet Archive – parkoltatva.** Forrás: `https://archive.org/about/terms` (`2014-12-31`): „granted for scholarship and research purposes only”, és a változó `*.us.archive.org` hostok ütköznek a pontos hostlistával (V-3/V-10 ütközés). Most nem kerül leíróba.
