# cfa4-pack

Safe unpacking of a content-pack archive (a zip of recipes, styles or sound-effect files); layer L2, no UI.
Decision 2026-12-19 (István): archive import is built, with protected extraction, a licence and hash check,
and nothing executed during extraction.

`extract(bytes, target, expect_sha256, limits)` plans every entry first and writes only if all pass:

| Refused | Code |
|---|---|
| absolute path, `..`, `.`, empty part, backslash, drive letter, NUL, control character, too deep | `PACK_PATH` |
| symbolic link or any non-regular entry | `PACK_LINK` |
| the same name twice (letter case ignored), a name that is a file and a folder | `PACK_DUPLICATE` |
| too many entries, file or total size over the limit (counted on the bytes written, not the sizes claimed) | `PACK_SIZE` |
| encrypted entry, not a zip | `PACK_FORMAT` |
| the archive's SHA-256 differs from the expected one | `PACK_HASH` |
| the target folder exists | `PACK_TARGET` |

Defaults (`Limits`): archive 64 MiB, 2 000 entries, 32 MiB a file, 256 MiB in all, depth 8. Files are created
with `create_new` and the default permissions (no executable or set-id bit from the archive); any error removes
the half-written target. The zip library's own `extract()` is never called (it has advisories on set-id and
symlinks; `deny.toml`).

The licence and content-hash check of the files themselves is the job of the ordinary loaders: unpack, then
`recipe.loadDir` / `style.loadDir` / `sfx.loadDir` (a file without a licence record is rejected there).
Engine command: `pack.extract {archive, dest, sha256?}` (`docs/control-protocol.md`).

## Open

- Done: the Recipes panel has "Import pack…" (unpacks into a new subfolder of the open recipe folder, then reloads). The SFX panel has the same button (unpacks into a subfolder of the open sound folder, or of a folder the person picks first). Open: the same in a Styles browser (the styles live in a row of the Recipes panel; a pack of styles unpacks through the Recipes button today).
