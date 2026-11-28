# cfa4-ctx

Output budget core (layer L2): pure logic, no I/O, no database. Plan: `CFA4-APP-CONTEXT-MODE-001` C1
([`docs/plans/CFA4-APP-CONTEXT-MODE-001-1.0.md`](../../docs/plans/CFA4-APP-CONTEXT-MODE-001-1.0.md)),
decision: [ADR 0017](../../docs/adr/ADR-0017-context-budget.md). The donor project (`mksglu/context-mode`,
ELv2) is not a dependency and its code is not used; only the principle is.

- `digest`: a typed digest of a JSON value (keys, counts, types, short samples), cut down in steps to a byte budget.
- `store`: `HandleStore`, compact JSON texts by id with total, per-entry and entry-count limits (least recently
  used goes first), and `page_text`, byte paging that always ends on a UTF-8 character boundary.
- `budgeter`: `Budgeter::shape` passes a result within the budget (`Shaped::Whole`) or stores it and returns the
  `{ctx, digest}` envelope; `Budgeter::get` reads back a page or a JSON Pointer selection. A value that cannot be
  stored is passed on whole (fail-open). Every number and reference from a client is hostile input: errors, never panics.

`cfa4-automation` applies it to MCP tool results (`cfa4-cli mcp --budget BYTES`); see `docs/agents.md` §1.
