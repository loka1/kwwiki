# Data queries

Two sources are canonical: the MediaWiki Action API at
`https://ar.wikipedia.org/w/api.php`, and the Wiki Replica SQL service
(`arwiki_p`). The refresh job in `src/refresh.rs` implements this contract.
Web handlers read SQLite only; the only wiki call the web process can make is
one optional `siteinfo` request at startup when `ARWIKI_PROBE=1` is set.

## Common rules

- Always send `format=json` and `formatversion=2`.
- Send a descriptive `User-Agent`: both the server client
  (`USER_AGENT` in `src/arwiki/mod.rs`) and `scripts/probe.sh` send
  `kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)`.
- Send `maxlag=5`. The client (`src/arwiki/http.rs`) makes up to three
  attempts: it retries HTTP 429/503 and MediaWiki `maxlag`/`ratelimited` error
  codes, honouring `Retry-After` seconds when at most 5 s, otherwise backing off
  500 ms then 1000 ms (each retry logged at `warn`). Other 4xx statuses and
  malformed bodies are not retried; after the final attempt the error reaches
  the caller as before.
- Pace batches with a fixed 150 ms sleep after each request (`users_info` and
  `article_metadata` in `src/arwiki/`); a single ingest run is sequential.
- No query follows `continue`: every request is one page. `uclimit`/`rclimit`
  cap that page at 500. A user with more than 500 revisions in the window, or a
  list-module count beyond the API list limit, is therefore not fully fetched;
  following `continue` is planned, not implemented.
- For `prop` list modules (`langlinks`, `images`, `categories`) the refresh
  client sends `lllimit/imlimit/cllimit=max` and stores the returned arrays, so
  counts are capped at the API list limit.
- Treat `"error"` responses as failures; do not silently drop a participant.
- Batch `titles`/`ususers` up to 50 per request.

## Web UI query parameters

- `lang=ar|en|fr|de` selects the UI locale (default `ar`). Precedence: valid `?lang=` > `lang` cookie > default. Invalid values fall back to `ar` (never guess). No path prefixes.
- Page-specific params (`range`, `q`, `status`, `sort`, `dir`, `page`, `per_page`, `creator`, `min_bytes`, `min_refs`, `min_images`, `min_categories`, `has_langlinks`, `has_infobox`, `has_refs`, `a`, `b`, `i`, `m`, `mode`) keep their existing meaning; `lang` composes with them.
- JSON API params remain unchanged; `/api/*` error keys remain stable (`not_found`, `internal`, etc.).

Competition window constants:

```text
START = 2026-12-10T00:00:00Z
END   = 2027-01-30T23:59:59Z
```

## 1. Participants

```text
action=parse
page=ويكيبيديا:مسابقة ويكيبيديا العربية الكبرى/المشاركون
prop=wikitext
```

Returned wikitext contains rows of the form:

```text
{{وب:مسابقة ويكيبيديا العربية الكبرى/مشارك|المستخدم=<name>|الحالة=مقبول}}
```

Parse `المستخدم` and `الحالة`. Skip the two documentation rows (`اسم المستخدم`, `مثال`). Statuses seen: `مقبول` (accepted) and `جديد` (new). Normalize names by trimming whitespace and bidi control characters (`\u200e`, `\u200f`), then deduplicate.

## 2. User metadata (batch up to 50)

```text
action=query
list=users
ususers=<name1>|<name2>|...
usprop=editcount|registration|groups
```

Useful fields: `userid`, `name`, `editcount`, `registration`, `groups` (detect `bot`), `missing` for accounts without a local record.

## 3. Contributions (window)

```text
action=query
list=usercontribs
ucuser=<name>
ucnamespace=0
ucprop=ids|title|timestamp|comment|size|sizediff|tags|flags
ucdir=newer
ucstart=2026-12-10T00:00:00Z
ucend=2027-01-30T23:59:59Z
uclimit=500
```

Verified semantics:

- With `ucdir=newer`, `ucstart` is the **older** bound and `ucend` the newer one; results come back in ascending timestamp order.
- `sizediff` is signed (negative for removals); `size` is the page size after the edit.
- `tags` is an array (e.g. `wikieditor`, `visualeditor`, `mw-reverted`); `flags` may contain `minor`/`bot`.
- Page creations appear as edits whose comment starts with `أنشأ الصفحة ب'`. Prefer recipe 4 for a definitive creation list.

Observed example (2026-12-10, user `Mr. Ibrahem`, ascending): five creations between `02:53:35Z` and `19:32:24Z`, `sizediff` values up to `92508`, tags `wikieditor` or `visualeditor`.

## 4. Creations in the window

```text
action=query
list=recentchanges
rcuser=<name>
rctype=new
rcnamespace=0
rcprop=ids|title|timestamp|sizes|tags|comment
rcdir=newer
rcstart=2026-12-10T00:00:00Z
rcend=2027-01-30T23:59:59Z
rclimit=500
```

Verified semantics:

- Same bound rule as `usercontribs`: with `rcdir=newer`, `rcstart` is older, `rcend` is newer; output is ascending.
- `rctype=new` restricts to page creations; `rcprop=sizes` returns `oldlen` and `newlen` (creations have `oldlen=0`).
- `revid`, `pageid`, and `rcid` are stable identifiers for de-duplication.

## 5. Article metadata (batch up to 50 titles)

One request per batch returns the wikitext plus the three list modules:

```text
action=query
prop=info|revisions|langlinks|images|categories
rvprop=content|timestamp
rvslots=main
lllimit=max
imlimit=max
cllimit=max
titles=<title1>|<title2>|...
formatversion=2
maxlag=5
```

Read `query.pages[]`. Per page:

- `langlinks`, `images`, `categories` arrays → their lengths become the cached
  counts (an empty array is `0`, not missing).
- `revisions[0].slots.main.content` → count `<ref` occurrences and detect an
  infobox by the markers `{{معلومات`, `{{Infobox`, or `{{infobox`.
- A page without a revision (deleted, missing, redirect in another namespace)
  reports `pageid <= 0` and is skipped; when content is absent the ref count and
  infobox stay `NULL` while the list counts remain available.

No `continue` is followed for the list modules, so each count is capped at the
`max` limit (typically 500). This is the refresh job's metadata
source (`src/arwiki/articles.rs`, `ArwikiClient::article_metadata`), not a
per-article wikitext scan.

## 5b. Current page status (batch up to 50 titles)

Every refresh classifies the competition's created pages with one lightweight
`info` query per batch:

```text
action=query
prop=info
titles=<title1>|<title2>|...
formatversion=2
maxlag=5
```

Read `query.pages[]` and match by normalized title (`_` folded to space), not
by returned `pageid`: a moved page leaves a redirect at the original title with
a different page id.

- `missing: true` (and usually `pageid: null`) → `deleted`
- `redirect: true` → `redirected`
- otherwise → `live`

Unmatched titles keep their previous status. The pass runs before the metadata
cache decision so deleted/restored/redirected pages reach `article_refs` even
when metadata is still fresh. A status-query failure logs a warning and keeps
the cached statuses; it does not fail the refresh.

## Failure handling

- The API client retries up to three attempts on 429/503/`maxlag`/`ratelimited`
  (see «Common rules»); when the attempts are exhausted the error returns to its
  caller unchanged. Other statuses and decode errors fail immediately.
- A failed participant-list fetch or replica query aborts the run:
  `refresh` records `error` in `refresh_runs` and the previous snapshot stays
  in place.
- A failed `list=users` request logs a warning and the run continues without
  group/registration data.
- A failed article-metadata batch logs a warning, keeps the cached values, and
  the run continues; the next cycle retries the still-needed rows.
- The snapshot is saved only after the replica fetch succeeds, so a partially
  fetched window is never published.


## 6. Replica SQL (refresh job)

Database: `arwiki_p` on `arwiki.analytics.db.svc.wikimedia.cloud:3306`
(override with `REPLICA_HOST` / `REPLICA_DB` / `REPLICA_PORT`). Credentials come
from `TOOL_REPLICA_USER`/`TOOL_REPLICA_PASSWORD` (build-service containers) or
`~/replica.my.cnf` (bastion).

Window: `rev_timestamp >= '20261210000000'` and `rev_timestamp < end + 1 s`,
namespace 0. The stored window is inclusive at both ends, so the SQL uses a
half-open upper bound one second past `end`: at the competition end that is
`20270131000000`, which includes a revision at exactly 23:59:59. `end` is
`min(now, 2027-01-30T23:59:59Z)`. Only revisions whose `actor_name` is in the
participant list are returned.

```sql
SELECT r.rev_id, a.actor_name, r.rev_timestamp, r.rev_page, r.rev_parent_id,
       r.rev_len, COALESCE(prev.rev_len, 0), p.page_title, r.rev_minor_edit
FROM revision r
JOIN actor a ON a.actor_id = r.rev_actor
JOIN page p ON p.page_id = r.rev_page
LEFT JOIN revision prev ON prev.rev_id = r.rev_parent_id
WHERE a.actor_name IN (<participants>)
  AND r.rev_timestamp >= ? AND r.rev_timestamp < ?
  AND p.page_namespace = 0
ORDER BY r.rev_timestamp, r.rev_id;
```

Semantics used by the model:

- `rev_parent_id = 0` marks a page creation.
- `delta = rev_len - COALESCE(prev.rev_len, 0)`; positive deltas feed «حجم
  الإضافات», signed deltas feed «صافي البايتات».
- `rev_timestamp` is `YYYYMMDDHHMMSS` in UTC (varbinary); decode names and titles
  as UTF-8 and replace `_` with spaces in titles for display.
- Pass `end + 1 s` as the exclusive SQL bound; passing `end` itself drops a
  revision written in the final second of the window.
- `SET max_statement_time = 120` runs first. The replica is read-only; the job
  never writes there.

Storage contract: revisions are upserted into SQLite by `rev_id`; the snapshot
records per-user windows (1 h, 6 h, 24 h, 7 d, since start), today/yesterday,
gaps, moving average, daily edits/articles/editors/bytes, raw `wiki_groups` per
user, wiki-group aggregates and creations with their metadata counts and
previous-creation gap.
`/api/series` buckets the stored revisions into at most 96 OHLC points per
request; intervals are 1m/5m/10m/15m/1h/2h/1d/1w/1M, with 1d/1w buckets aligned
to fixed 86,400 s / 604,800 s boundaries and 2h buckets 7,200 s apart.

`/api/home` also returns `hours`, computed directly from `revisions` rather than
the snapshot. The window is the trailing 48 UTC hours: `start = floor(now /
3600) * 3600 - 47 * 3600`, rows are selected with `ts >= start AND ts <= now`
(the `revisions_ts` index serves the range), and each bucket is
`ts - ts % 3600`. Per bucket, `edits` is `COUNT(*)` (creations included),
`articles` is `SUM(CASE WHEN creation = 1 THEN 1 ELSE 0 END)`, and `editors` is
`COUNT(DISTINCT user)`. The query returns only hours that have rows, so the
server zero-fills the 48-bucket grid in memory and returns it ascending by `t`;
the last bucket is the current partial hour. The window is clamped to 168 hours
(one week) regardless of the requested length.

## 7. Article metadata cache

Only creations with a missing `article_refs` row, incomplete metadata or a row
older than six hours (`REFS_MAX_AGE_S`) are re-fetched with recipe 5 in batches
of ≤50 titles. Store per page: the `<ref` count, `langlinks`, `images`,
`categories` and the infobox flag — all nullable — keyed by `pageid`; a page
with content unavailable stores `NULL` refs/infobox while the list counts are
kept. Pages the API returns with `pageid: null` get a `missing_at` tombstone
(cached values cleared) and are skipped by `metadata_needed` for seven days
(`MISSING_RETRY_S`), then retried once; success clears the tombstone, while a
still-missing page is restamped. The metadata columns arrived in schema
version 3; version 4 adds `missing_at` and version 5 adds `redirected` (both
via nullable `ALTER TABLE` migrations). Recipe 5b runs every refresh and stores
the current page state (`live` / `redirected` / `deleted`) without resetting
metadata freshness; the snapshot exposes it as `articles[].status` and the
filters use it. A failed status or metadata batch keeps the previous cache and
does not fail the whole refresh.
