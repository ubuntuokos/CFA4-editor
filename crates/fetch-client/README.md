# cfa4-fetch-client

The engine's side of downloads ([CFA4-SECURITY-001](https://github.com/ubuntuokos/CFA4-Plans/blob/main/CFA4-editor/docs/plans/CFA4-SECURITY-001.md),
decision D5). The engine opens no connection to the internet: a download the user asked for (a
speech model, the natural voices) runs in the `cfa4-fetch` program (`apps/cfa4-fetch`), which
confines itself with the `fetch` profile of `cfa4-sandbox` before it touches the network.

- `Request` / `FileSpec`: the target directory and the files, each pinned to an `https://` address,
  its size and SHA-256; `Request::validate` is the check both sides make (absolute directory, plain
  file names, HTTPS only).
- `Event`: the JSON lines `cfa4-fetch` writes (`progress`, `done`, `error`).
- `locate()` finds the program (`CFA4_FETCH`, else next to the running program); `run()` starts it,
  sends the request, reports progress and stops it when the caller cancels (removing only the partial files of that download, named by a tag unique to it).

- `policy`: the host allow-list of external-source requests (plan §5.2, F3.1): `HostPolicy` (https only, port 443, no user information, a plain domain name that is exactly in the list, at most 3 redirects, every target checked) and `address_allowed` (no loopback, private, link-local, CGNAT, multicast or reserved address). `Request::allowed_hosts` turns it on; without it only the `https://` rule applies (the model downloads). Through a proxy the proxy resolves the host, so the address check is not possible there.

No network code here; the downloading (ureq + rustls) is only in `cfa4-fetch`.
- `Request::kind` (F3.2): `download` (default), `oEmbed` (`GET url`, answer `Event::OEmbed`) or `probe` (`HEAD url`, no body, `Content-Length` required, answer `Event::Probe`). Both need `url` and `allowed_hosts`, and no files. `query()` runs one and returns a `Reply`; it stops the process after 60 s. The `User-Agent` is fixed (`USER_AGENT`, `CFA4/<version>`); no cookie, `Authorization`, `Referer` or other header is sent. An oEmbed answer must be `application/json`, at most 1 MiB, and is normalised in `cfa4-fetch` (`oembed::normalize`): only the allowed fields, as text, never `html`; the engine checks it again.
