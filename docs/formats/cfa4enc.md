# CFA4ENC1: password-protected files

Specified by CFA4-NYILT-TITKOSITAS-001 (E1); implemented by the `cfa4-crypt` crate. Anyone may write a reader or writer from this page. The format uses AES-256-GCM and Argon2id from public standards (NIST SP 800-38D, RFC 9106) and is free of patents and licences.

A forgotten password cannot be recovered. The format hides the content, not its length (to within one chunk) or the fact that the file is encrypted.

## Layout

A 48-byte header, then the sealed chunks up to the end of the file.

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | magic `CFA4ENC1` |
| 8 | 1 | version, 1 |
| 9 | 1 | key derivation, 1 = Argon2id version 0x13 |
| 10 | 1 | chunk size as a power of two, 16 (64 KiB) |
| 11 | 1 | reserved, 0 |
| 12 | 4 | Argon2id memory in KiB, little-endian |
| 16 | 4 | Argon2id passes, little-endian |
| 20 | 4 | Argon2id lanes, little-endian |
| 24 | 16 | Argon2id salt (random) |
| 40 | 7 | nonce prefix (random) |
| 47 | 1 | reserved, 0 |

A reader refuses a header it does not know (another version, key derivation or chunk size, non-zero reserved bytes) and one that asks for more than 1 GiB (1 048 576 KiB), 16 passes or 16 lanes, or less than 8 KiB per lane. The writer's default is 64 MiB, 3 passes, 1 lane.

## Key

`key = Argon2id(password, salt, m, t, p, output length 32 bytes)`. The password is the UTF-8 bytes the user typed; an empty password is refused.

## Chunks

The plaintext is cut into chunks of 65 536 bytes; the last one holds 1 to 65 536 bytes (an empty file has one empty chunk). Chunk `i` (counting from 0) is sealed with AES-256-GCM, a 16-byte tag, as:

- nonce (12 bytes) = nonce prefix (7) ‖ `i` as 4 bytes big-endian ‖ 1 byte, 1 for the last chunk and 0 for the others;
- associated data = the whole 48-byte header;
- the sealed chunk is the ciphertext followed by the tag: up to 65 552 bytes.

A reader takes the final chunk to be the one that runs to the end of the file (1 to 65 552 bytes, at least the 16-byte tag). A file cut at a chunk boundary, one with chunks removed, swapped or added, one with a changed header and one opened with the wrong password all fail the tag check. A reader releases the plaintext of a chunk only after its tag has been checked.

## Test vector (the chunk layer)

Key 32 × `09`, header with 8 KiB / 1 pass / 1 lane, salt 16 × `07`, nonce prefix `01 02 03 04 05 06 07`; the one chunk `CFA4 test vector` (the last, number 0) seals to `c62a5d424c2a57e30180b8f4264fc20f970ff0116607b4d0b67e154455179e3e` (computed with an independent AES-GCM, Python `cryptography`). The header is `43464134454e43310101100000080000000100000001000000070707070707070707070707070707070102030405060700` in hex.

## Reading and decrypting on the command line

- `cfa4-cli decrypt <in.cfa4enc> --password-file <file> [--out <file>] [--force]` writes the plain file (private staged file, then rename; nothing is left behind on failure; an existing output needs `--force`).
- `cfa4-cli encrypt <in> --password-file <file> [--out <file.cfa4enc>] [--force]` protects a file; the input is kept.
- `cfa4-cli probe <file.cfa4enc> --password-file <file>` and `cfa4_media::encrypted::open_path` read the media straight from the decrypted stream in memory; no unencrypted copy is written to disk.
- The password is the first line of the password file; it is never a command-line argument, and is not kept in a project, a log or an error message.
