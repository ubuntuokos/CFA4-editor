# cfa4-plugin-host

Plays a score through a CLAP or LV2 instrument in a confined process, one process per render
(`CFA4-AUDIO-LAYER-MASTER-PLAN-001`, chapter 16, H1–H2). The client and the protocol are
`cfa4-plugin-host-client`; the engine uses it when `score.render` gets an `instrument` ending in
`.clap` (a file) or `.lv2` (a folder), and optionally `plugin`: the CLAP id or the LV2 URI. LV2 uses the
system `liblilv` through `livi`; plugin state and presets are not set yet.

The process has no network, starts no program, writes no file and reads only system folders and the
plugin's own folder. A plugin that needs to write a file while loading fails to load. No plugin
window, no real-time playback, and the panel does not list plugins yet (H3).

`cargo test -p cfa4-plugin-host` builds the test synth (`examples/cfa4_test_synth.rs`) and runs the
host against it. The LV2 test needs `mda-lv2` (skipped without it unless `CFA4_REQUIRE_ORACLES` is set).
Building the host needs `liblilv-dev`.
