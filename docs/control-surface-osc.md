# OSC control (CFA4-CONTROL-SURFACE-001 F-OSC)

Control apps (TouchOSC, Open Stage Control, scripts) can drive CFA4 over OSC 1.0 on UDP. It is **off by default**:
nothing listens until Settings ▸ Control Surfaces ▸ OSC (or `controlSurfaces.osc` in the preferences) switches it on.
The socket binds `127.0.0.1` only, so only programs on this machine can send. Plan: `CFA4-CONTROL-SURFACE-F1B-F2-PLAN.md`, F-OSC, D-5.

| Preference | Default | Meaning |
|---|---|---|
| `controlSurfaces.osc` | `false` | Start the OSC source (needs `controlSurfaces.enabled`). |
| `controlSurfaces.oscPort` | `9000` | The UDP port. A port in use is reported (`surfaceError`, code `osc_start`) and tried again every 5 s. |

## Address space

CFA4 has no fixed list of addresses: **the address of a message is the control**, like a MIDI CC number. Assign a command to it
under Assignments (Learn works: send the message while Learn waits) or in a profile (`{"osc": {"path": "/cfa4/transport/play"}}`).
The sender's IP address is the device (`net:osc:127.0.0.1`), so assignments survive the app's changing source port.
Addresses are plain printable ASCII, at most 256 bytes.

| First argument | Meaning | Use for |
|---|---|---|
| none | a click: press, then release | transport buttons |
| `T` / `F` / `i` | a button; pressed for `T` or a non-zero integer | toggles, held buttons |
| `f` | an absolute value, `0.0`–`1.0`, as 14 bits (clamped) | faders, knobs |

Strings, blobs, nil and a NaN are ignored (counted). Bundles are read message by message; the time tag is not used (a control acts
when it arrives). Limits: packet 8192 bytes, 64 arguments, 64 bundle elements, 4 levels of bundles.

## State and errors

`surface.state` has an `osc` object while the source runs: `port`, `address`, `running`, and the counters `packets`, `messages`,
`rejected` (a sender that is not allowed; always zero on localhost), `malformed` and `ignored`. A bad packet never stops the source.
Replies to a client (feedback) and the LAN mode with its allowed-sender list come with F-OSC-4 and are not part of this step.

## Network (F-OSC-4b)

By default the socket listens on `127.0.0.1` only. When a person has opened the network (the `human_only`
command `surface.osc.lan.set`, stored in `<data dir>/Control Surfaces/osc-lan.json`) and listed at least one
sender, `serve` binds every interface and accepts packets only from the listed addresses; everything else is
dropped before it is parsed and counted as `rejected`. A change of the permission takes effect within a second
(the file is read at most once a second) by rebinding the socket; withdrawing it returns to `127.0.0.1`.
`surface.state` `osc.lan` shows which mode is running.
