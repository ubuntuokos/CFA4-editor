# AVS / DRA audio: állapot és folytatás (2026-12-06)

## Mi hiányzik pontosan
1. Szabványszöveg: GB/T 33475.3-2018 (AVS2 audio, = IEEE 1857.2 veszteségmentes eszköz), GB/T 22726-2008 (DRA), GB/T 20090.10-2013 (AVS1 mobil hang/audio). AVS3-P3 szabvány: kiadás után.
2. Mintafájlok minden formátumhoz (kódolt fájl + a referencia dekóder WAV kimenete).
3. Opcionális: AVS2 audio referenciaszoftver (standard.avs.org.cn/avs2_download, regisztráció), csak orákulumnak; az IPR Policy Art. 30 szerint nem terjeszthető, nem portolható a repóba.

## Nem használható (licenc)
- AVS3-P3 UWA referenciakód (UWA Code Sharing Policy; MOLAN-AV3A tükör), nilaoda/av3a_decoder (licenc nélkül, bináris .so).
- tianyigeng/DRA-Audio-System: GPL-2.0, csak MDCT/Huffman/bitfolyam.
- adriaromero (MATLAB, 1857.2 lossless) és omarbr6: licenc nélkül; legfeljebb a szerkezet megértéséhez.

## E-mail sablon az AVS munkacsoportnak (angolul; István küldje el)
Kapcsolat: https://www.avs.org.cn (Contact / catid=13)

Subject: Request for AVS2 Audio (GB/T 33475.3-2018) reference software download access

Dear AVS Workgroup,

I am a developer of an open-source video editor (GPL-3.0-or-later) and I am writing a decoder for AVS2 Audio (GB/T 33475.3-2018 / IEEE 1857.2) from the published standard text. The registration for the reference software at standard.avs.org.cn/avs2_download does not complete for me. Could you (1) enable access to the reference software and conformance/test bitstreams, or send them, for use as a verification oracle only (we will not redistribute them), and (2) tell me whether implementing a decoder from the standard text is permitted under your licensing terms? Please also tell me how to obtain the standard texts GB/T 33475.3-2018 and GB/T 20090.10-2013 and any public test streams.

Thank you, <név>

## Folytatás egy lépésben
Ha a szöveg + minták a /mnt/project-files/uploads/ alatt vannak: új crate (cfa4-avs-audio), clean-room dekóder a szövegből, a minták a bitazonos teszthez, a PR „Ready for review”, a Gazda-issue (#97) frissítése.
