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
