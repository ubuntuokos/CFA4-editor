# cfa4-account-client

The engine's side of the account sign-in ([CFA4-ACCOUNT-001](../../docs/plans/CFA4-ACCOUNT-001-1.0.md),
phase A2.1). The user signs in to their own provider account by the official way (OAuth 2.0
authorization code with PKCE, or the device code flow) in the `cfa4-account` program, which keeps
the token in the secret store; this crate holds what the engine and that program share. It has no
network code and handles no secret.

- `Request`: `op` (`login`, `refresh`, `revoke`), the provider id, `method`, the `endpoints`, the
  descriptor's `allowed_hosts`, the user's own `client_id` and the `SecretRef` names of the token and
  of an optional client secret. Unknown fields are refused, so a token, password or cookie cannot be
  sent. `Request::validate` is the check both sides make: every endpoint passes
  `cfa4_fetch_client::policy::HostPolicy` (https, port 443, no user information, a host exactly in
  the list), scopes and names are bounded, and each operation needs exactly its own endpoints.
- `Event`: the JSON lines the program writes (`open_url`, `device_code`, `waiting`, `progress`,
  `done`, `error` with a closed list of `ErrorCode`s). No token, code, verifier, `state` or response
  body is ever in an event.
- `exit`: the exit codes of the program.

The `account` process kind of `cfa4-sandbox` (HTTPS out, write only the secret store's socket, no
program start) is the profile the program confines itself with. Locating and starting the program
come with the program itself (A2.5).

## Device-code state machine (`device`, A2.3)

`device` holds the logic of `device_code` (RFC 8628) without network or clock: the device authorization response is validated (64 KiB, `https` verification address, lifetime up to one day), the polling interval is kept (5 s by default, `slow_down` adds 5 s, at most 300 s), and the flow ends at `access_denied` (`denied`), `expired_token` or the earlier of the code's lifetime and `timeout_s` (`timeout`), any other error is `provider_error`. The caller passes the time in seconds. `device_code` prints as `<secret>`.
