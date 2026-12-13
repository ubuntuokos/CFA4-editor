# cfa4-crypt

Password-protected files, format `CFA4ENC1` (CFA4-NYILT-TITKOSITAS-001, E1): streaming AES-256-GCM in 64 KiB chunks, the key from Argon2id. Format: [`docs/formats/cfa4enc.md`](../../docs/formats/cfa4enc.md).

## Sources

| What | Source | Licence |
|---|---|---|
| AES-256-GCM, Argon2id | RustCrypto crates `aes-gcm`, `argon2`, `zeroize`, `getrandom` (dependencies, no code copied) | MIT OR Apache-2.0 |
| The `CFA4ENC1` layout | our own, built on NIST SP 800-38D and RFC 9106 | GPL-3.0-or-later |

Tests: a round trip around every chunk size, a wrong password, every kind of change (a byte, a cut, an extension, swapped chunks, a hostile header) and one chunk checked against an independent AES-GCM (Python `cryptography`).
