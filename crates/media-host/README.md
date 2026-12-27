# cfa4-media-host-client

Engine-side client of `cfa4-media-host` (CFA4-SECURITY-001 B4).

- Versioned JSON lines, protocol v1 (`hello`, `open`, `frame`, `audio`, `ping`, `close`).
- Pictures travel in the existing `cfa4-io-core` frame ring (shared memory).
- `Host::crash` / a dead host become `HostError::Crashed`; the engine keeps running.

The host binary is `apps/cfa4-media-host`. `locate()` looks at `CFA4_MEDIA_HOST`, then next to the running program.
