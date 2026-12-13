---
name: kwwiki-queries
description: Query the MediaWiki Action API and the Wiki Replica for competition participants, revisions, metadata, and article refs with correct windows, politeness limits, and storage semantics. Use when changing ingestion, SQL, or probe output.
---

# kwwiki data queries

`docs/queries.md` is the canonical contract; `src/refresh.rs` implements it.
The Action API client is `src/arwiki/`: `mod.rs` (`ArwikiClient`, `ApiResult`),
`http.rs` (request/JSON plumbing), `participants.rs` (participants, `list=users`)
and `articles.rs` (`siteinfo`, article refs). Series bucketing is
`src/series/aggregate.rs`, re-exported as `series::compute`.

## Politeness (Action API)

- `format=json&formatversion=2`; `maxlag=5` on every request.
- User-Agent is `kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)`
  (`USER_AGENT` in `src/arwiki/mod.rs`; `scripts/probe.sh` sends the same).
- The client (`src/arwiki/http.rs`) makes up to 3 attempts for HTTP 429/503 and
  `maxlag`/`ratelimited` errors. `Retry-After` ≤5 s is honoured; otherwise it
  backs off 500 ms then 1000 ms, logging each retry at `warn`. Other 4xx
  statuses and decode errors are not retried; the final error reaches the
  caller (abort the run or keep cached values).
- A fixed 150 ms sleep follows each batch request; batch titles/users 50 per
  call.
- No request follows `continue` — every query is a single page, so a page is
  capped at the API limit (500 for `uclimit`/`rclimit`). Following `continue`
  is planned, not implemented.

## Window and sources

```text
START = 2026-12-10T00:00:00Z
END   = 2027-01-30T23:59:59Z
```

- **Replica** (`arwiki_p`): authoritative revision rows; actor-filtered;
  `rev_parent_id=0` = creation; `delta = rev_len - prev.rev_len`. The stored
  window is inclusive, so `refresh` passes the replica an exclusive `end + 1 s`
  (`20270131000000` at the competition end) to include a 23:59:59 revision.
- **Action API**: participant wikitext, `list=users`, and `<ref` counts for
  creations (`rvprop=content|timestamp`).
- **SQLite**: `revisions` (upsert by `rev_id`), `article_refs` (6 h cache),
  one `snapshot`, `refresh_runs`.

## Recipes

| Need | Source |
|---|---|
| Participant rows | `action=parse&prop=wikitext` on the participants page |
| Account metadata | `list=users&usprop=editcount\|registration\|groups` |
| Reference count | `prop=revisions&rvprop=content\|timestamp&rvslots=main`, count `<ref` |
| Revision rows | replica query in `docs/queries.md` §6 |
| Candles/series | `/api/series` from stored `revisions` |

## Verify

```bash
bash scripts/probe.sh 'Mr. Ibrahem'
cargo run -- refresh
python3 - <<'PY'
import sqlite3, json
c = sqlite3.connect("data/kwwiki.db")
print(c.execute("select count(*) from revisions").fetchone())
print(json.loads(c.execute("select payload from snapshot").fetchone()[0])["generated_at"])
PY
```

The job must leave the old snapshot in place on failure. Never write to the
replica; web handlers read SQLite only (the sole wiki call is the optional
`ARWIKI_PROBE=1` startup `siteinfo` probe).
