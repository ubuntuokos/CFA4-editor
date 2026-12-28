# cfa4-alsa-announce

ALSA sequencer System Announce (hot-plug) for CFA4's device crates (layer L5; CFA4-CONTROL-SURFACE-001
F1b-A, plan [CFA4-CONTROL-SURFACE-F1B-F2-PLAN](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md) D-2).

- `subscribe(&seq, dest)`: subscribes a port of your client to the announce port (0:1).
- `from_event(&mut ev)` / `classify(kind, addr)`: `PortStart`, `PortExit`, `ClientStart`, `ClientExit`; any other event is `None`.
  `classify` takes no ALSA handle, so it is tested without a sequencer.
- `forget_client(&mut table, client)`: a `ClientExit` drops every port of that client, even when its `PortExit` was lost.

`cfa4-surface` (`midi_in.rs`) uses it. `cfa4-tcsync-io` has no hot-plug yet; moving it over is that project's
decision (coordination §2.8): `subscribe` once after creating its port, then handle `Announce` in its input loop
the way `cfa4-surface/src/midi_in.rs` does.

The `alsa` version is the one `cfa4-surface` and `cfa4-tcsync-io` already build on (`alsa-sys` has `links = "alsa"`).
