# cfa4-plugin-host

Plays a score through a CLAP instrument in a confined process, one process per render
(`CFA4-AUDIO-LAYER-MASTER-PLAN-001`, chapter 16, H1). The client and the protocol are
`cfa4-plugin-host-client`; the engine uses it when `score.render` gets an `instrument` ending in
`.clap` (and optionally `plugin`, the id inside the file).

The process has no network, starts no program, writes no file and reads only system folders and the
plugin's own folder. A plugin that needs to write a file while loading fails to load. No plugin
window, no real-time playback, no LV2 yet (H2), and the panel does not list plugins yet (H3).

`cargo test -p cfa4-plugin-host` builds the test synth (`examples/cfa4_test_synth.rs`) and runs the
host against it.
