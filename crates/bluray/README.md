# cfa4-bluray

Authoring of a one-title Blu-ray Disc (BDMV) folder around a BDAV `.m2ts` clip: `index.bdmv`,
`MovieObject.bdmv`, `PLAYLIST/00000.mpls`, `CLIPINF/00000.clpi` (with the EP_map built by scanning the clip),
the `BACKUP` copies and `CERTIFICATE/id.bdmv`. The clip comes from `cfa4-mpegts` (`Muxer::new_bluray`).

Field layouts follow the BD-ROM Part 3 structures as parsed by libbluray, oxideav-bluray and lw/BluRay (read as
references, no code copied).

Audio is AC-3 or LPCM (stream type 0x80: 16 or 24 bits, 48 or 96 kHz, mono, stereo or 5.1; the muxer adds the 4-byte
BD LPCM header, and ffmpeg decodes the result as `pcm_bluray`). The PMT has the `HDMV` registration descriptor
(4-byte form, which demuxers use to recognise a Blu-ray stream).

Not verified on a player: `I_end_position_offset` is written as 0, the recording rate is the clip average, the
registration descriptor lacks the additional identification bytes of a commercial disc, and BDAV T-STD parameters
are not modelled (the LPCM stream is not buffer-modelled at all). The disc is unencrypted (no AACS) and has
no menus or graphics streams. Readback is tested with libbluray (`bd_list_titles`) and ffprobe when installed.
