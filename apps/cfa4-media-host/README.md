# cfa4-media-host

Confined FFmpeg/GStreamer process (CFA4-SECURITY-001 B4). Started by `cfa4-cli` when the binary sits next to it.

1. Handshake on stdin/stdout (protocol v1).
2. Open the frame ring the engine created (descriptor kept).
3. `cfa4_sandbox::apply` the `mediaHost` profile for the one opened file.
4. Decode; write pictures into the ring.

`--unprotected` is the user's opt-in when the kernel lacks Landlock/seccomp. `--allow-crash` is for the isolation test.
