# cfa4-external

External video sources for CFA4 (CFA4-VIDEO-EXTERNAL-SOURCES-001, phase F1; layer L2). **No network and no
file system**: descriptors arrive as text, and the caller owns the reading.

- **`descriptor`:** the provider descriptor (plan §4.5, `data/external-providers/<id>.toml`) and
  `validate_descriptor`, which refuses a descriptor without its terms-of-service fields and legal gate,
  with `kinds` the terms do not permit, with `http://`, wildcards, IP addresses, user information or a
  port other than 443, with a URL host outside `allowed_hosts`, with secret or login fields, with a
  default-on field, or with a banned name. `ProviderDescriptor::tos_status` marks a terms check older
  than 365 days as due again.
- **`ban`:** the seven banned categories (plan §6, V-10) and third-party scraper platforms (V-2). There is
  no descriptor, command or code for them.

The v1.0 package ships **no** descriptor: one enters only with an F2 legal decision. The
`ExternalProvider` and `LocalImporter` traits and the fetch-plan types come in F3. The records that
say where imported data came from are in `cfa4-project` (`external.rs`, schema v18).
