# AJAZZ AKP153E – measurement record (CFA4-HW-CONTROL-SURFACES-001)

**Status:** empty. Nothing in this table was measured; a blank cell is not a pass. Fill it on the
reference machine (`docs/development/reference-machine.md`) with the device plugged in. The model
stays `confirmed = false` in `crates/surface-adapters/profiles/mirabox.toml` until this is done.

| Item | Command / action | Expected | Measured |
|---|---|---|---|
| Binding | `lsusb`, `ls -l /dev/hidraw*` | the catalogue's vid/pid | |
| Permission | `cfa4-cli surfaces --adapter mirabox-family --probe` without and with the udev `uaccess` rule | `permission_denied` without, device found with | |
| Firmware / serial | `--probe` | firmware string; `serialUnique` true or false | |
| Keys | press each of the 15 keys | `press` and `release` with the right index | |
| Key image | `setImage` on every key | image shown; no tearing | |
| Brightness / sleep | `setBrightness`, `sleep` | device reacts | |
| Hot-plug | unplug and plug back | `disconnected`, then `connected`; no key stays down | |
| AC-05 | button → command p95 (≤ 30 ms), key image update (≤ 100 ms) | within the limits | |

## Preparation (before the first run)

1. Install the udev rule: `sudo install -m 0644 packaging/linux/70-cfa4-surfaces.rules /etc/udev/rules.d/` and
   `sudo udevadm control --reload && sudo udevadm trigger`; plug the device in again. Without the rule the probe must
   answer `permission_denied` (that is the first measured row).
2. `cargo build --release -p cfa4-cli`, then `target/release/cfa4-cli surfaces --adapter mirabox-family --probe`
   and paste the unfiltered output under "Firmware / serial".
3. Switch the adapter on: set `controlSurfaces.adapters` to `true` in the preferences (it is off by default, the model is
   UNTESTED) and start `cfa4-cli serve`. `surface.adapters` then reports the family, `surface.devices` the deck.
4. Keys: press each key and watch `surfaceMonitor` / the bound command; the binding names are `key1`…`key18` in the
   device's display order (`display_to_device` in `crates/surface-adapters/profiles/mirabox.toml`).
5. Brightness and sleep: `surface.feedback` with `{"device": <id>, "target": {"type": "brightness"}, "value": {"type": "percent", "value": 40}}`.
   Key images need the shared image ring (annex E4) and are refused with `image_ring_missing` until it exists.
6. Latency (AC-05): not measurable yet. The adapter's `input` line carries no timestamp, so a harness for the
   button-to-command p95 (≤ 30 ms) needs a small protocol addition first; it is listed as open, not guessed.
