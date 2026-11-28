# cfa4-bluray

Authoring of a one-title Blu-ray Disc (BDMV) folder around a BDAV `.m2ts` clip: `index.bdmv`,
`MovieObject.bdmv`, `PLAYLIST/00000.mpls`, `CLIPINF/00000.clpi` (with the EP_map built by scanning the clip),
the `BACKUP` copies and `CERTIFICATE/id.bdmv`. The clip comes from `cfa4-mpegts` (`Muxer::new_bluray`).

Field layouts follow the BD-ROM Part 3 structures as parsed by libbluray, oxideav-bluray and lw/BluRay (read as
references, no code copied).

Not verified on a player: `I_end_position_offset` is written as 0, the recording rate is the clip average, the PMT has
no HDMV registration descriptor, and BDAV T-STD parameters are not modelled. The disc is unencrypted (no AACS) and has
no menus or graphics streams. Readback is tested with libbluray (`bd_list_titles`) and ffprobe when installed.
