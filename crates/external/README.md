# cfa4-external

External video sources for CFA4 (CFA4-VIDEO-EXTERNAL-SOURCES-001; layer L2). **No network, no file
system and no L3/engine dependencies**: descriptors arrive as text, and the caller owns the reading.

- **`descriptor`:** the provider descriptor (plan §4.5, `data/external-providers/<id>.toml`) and
  `validate_descriptor`, which refuses a descriptor without its terms-of-service fields and legal gate,
  with `kinds` the terms do not permit, with `http://`, wildcards, IP addresses, user information or a
  port other than 443, with a URL host outside `allowed_hosts`, with secret or login fields, with a
  default-on field, or with a banned name. `ProviderDescriptor::tos_status` marks a terms check older
  than 365 days as due again.
- **`ban`:** the seven banned categories (plan §6, V-10) and third-party scraper platforms (V-2). There is
  no descriptor, command or code for them.
- **`plan`:** the pure L2 `FetchPlan`, `FetchKind`, `PlanTarget`, `PlannedFile`, `PlanRequest` types,
  the `ExternalProvider` trait, and the default `DescriptorProvider` implementation (plan DP-4). Every
  plan is validated for a valid provider id, non-empty exact `allowed_hosts`, plain `https://` URLs on
  allowed non-banned hosts, valid targets/files, and bounded sizes and plain text fields for the
  approval window (§5.3). The engine (L4) maps a validated `FetchPlan` to `cfa4-fetch-client::Request`
  and `ApprovalInfo`.

The v1.0 package ships **no** descriptor: one enters only with an F2 legal decision. The records that
say where imported data came from are in `cfa4-project` (`external.rs`, schema v18).
