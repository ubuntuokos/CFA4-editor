# cfa4-io

The supervisor of the `cfa4-io-host` process (layer L5, CFA4-DECKLINK-001 F1b.3, [ADR 0019](../../docs/adr/ADR-0019-decklink-io.md)).
It follows the live studio's supervisor (`cfa4-obs`): one monitor thread, a back-off of 100 ms doubling to 5 s, and give-up after `max_restarts` crashes within a minute.

| Call | What |
| --- | --- |
| `Supervisor::start(HostOptions)` | starts the host (`--provider decklink|mock`) and watches it |
| `status()` | state (`starting`, `running`, `restarting`, `failed`, `stopped`), pid, starts, crashes, last exit, provider, availability, protocol version, last error |
| `devices(timeout)` | the devices the running host lists |
| `take_events()` | `IoEvent`s: device events of the host, `HostCrashed`, `HostReady` |
| `stop()` | asks the host to quit, kills it after 2 s |

After a crash the devices the host had are reported `SignalLost`; when the restarted host is ready the supervisor lists the devices again and reports `SignalRestored` (still there), `Removed` (gone) or `Added` (new). A host of another protocol version is refused and not restarted.

Not here: the frame ring and the capture path (F1b.5). The tests drive the supervisor with shell scripts that speak the protocol; the real host is tested in `apps/cfa4-io-host/tests`.
