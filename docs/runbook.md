# Runbook

## Run the web app

```bash
cargo run
# http://127.0.0.1:8000
```

```bash
BIND=0.0.0.0:8080 cargo run   # PORT is ignored when BIND is set
PORT=8080 cargo run
```

The web process opens SQLite and its handlers read SQLite only. The one wiki
call it can make is a single optional `siteinfo` request at startup when
`ARWIKI_PROBE=1` is set (a connectivity check; a failure only logs a warning).
With no snapshot row it renders placeholder values («—») and empty states;
nothing is invented. The data sections report that no data is available yet.

## Header status and `/api/meta`

Every page server-renders the countdown and footer line from the snapshot; the
shell then keeps them current. `/api/meta` returns `generated_at` (the refresh
run's start, so it keeps advancing after the competition window closes),
`source`, `participants_total`, `articles_total` and `stale`. The script ticks the
countdown every second (anchor `generated_at + 300 s`), polls `/api/meta` every
60 s, and retries after 10 s while a snapshot exists. A snapshot absent or older
than 15 minutes (three missed refreshes) is `stale` and the footer shows the
«بيانات قديمة» chip; the footer also prints an Arabic source label
(`replica+api` → «قاعدة بيانات المسابقة وواجهة ويكيبيديا», `demo` →
«بيانات تجريبية», other keys verbatim). The header shows «جارٍ التحديث…» once
the countdown expires and «بانتظار أول تحديث» before the first snapshot.

```bash
curl -sS https://quarry-documentation.toolforge.org/api/meta
# {"generated_at":…,"source":"replica+api","participants_total":…,
#  "articles_total":…,"stale":false}
```

## Status page and `/api/status`

`/status` (footer link «حالة النظام», not a nav tab) is the read-only operator
view: eight cards in two titled groups — «اللقطة الحالية» (snapshot age + ISO
time, participants, article creations, schema version) and «التحديث والفحص»
(last refresh run with status/finish time/duration, newest ingested revision
with the replica lag, data source, `/healthz` link) — plus a local-time «آخر
فحص للصفحة» stamp. The page script re-fetches
`/api/status` every 60 s and re-renders the cards in place with a 1-second
countdown; a failed poll shows «تعذّر تحديث الحالة، وستُعاد المحاولة تلقائيًا.»
and keeps the last values.

`/api/status` is the same data as JSON:

```bash
curl -sS https://quarry-documentation.toolforge.org/api/status | jq
# {"now":…,"generated_at":…,"age_s":…,"stale":false,
#  "latest_revision_at":…,"replica_lag_s":…,
#  "articles_total":…,"participants_total":…,"schema_version":"4",
#  "refresh":{"finished_at":…,"status":"ok","duration_s":…}}
```

| Field | Meaning |
|---|---|
| `now` | server time (Unix seconds) used for `age_s` |
| `generated_at` / `age_s` | snapshot `generated_at` (the refresh run's start) and `now - generated_at`; both `null` without a snapshot |
| `stale` | `true` when there is no snapshot **or** `age_s >= 300` |
| `latest_revision_at` / `replica_lag_s` | `MAX(ts)` from `revisions` (null only when no revision row exists) and `max(0, generated_at - latest_revision_at)` (null when either the snapshot or the revision frontier is missing, so revisions without a snapshot still expose `latest_revision_at`) |
| `articles_total` / `participants_total` | counts from the loaded snapshot (`0` without one) |
| `schema_version` | SQLite `meta.schema_version` (currently `4`) |
| `refresh` | last `refresh_runs` row: `finished_at` (write time of the row), raw `status` (`ok`/`error`) and `duration_s = finished_at - started_at` (`null` if `finished_at < started_at`); `detail` is never exposed; `null` before the first run |

The newest ingested revision is the ingestion frontier, not a second measure of
snapshot age: `generated_at` says when the refresh run started (and is reused
as the header countdown anchor), while `replica_lag_s` says how far behind that
start the replica rows reach. A five-minute-old snapshot can be fully caught up
(`replica_lag_s` near zero) and a just-started run can carry a replica that is
minutes behind. The page renders «أحدث تعديل مستورد» as a UTC ISO timestamp and
«تأخر النسخة» as «متزامن» when the lag is two minutes or less (commit/clock
skew), «متأخر N دقيقة» under an hour, «متأخر N ساعة وM دقيقة» under a day
(zero minutes omitted), and «متأخر N يوم وM ساعة» from a day up (zero hours
omitted), with `—` for both fields when there is no snapshot or no stored
revision — it never invents a lag it cannot measure. The page script re-renders
the same labels from `/api/status` on every poll.

The status surface deliberately uses a **5-minute** freshness window, shorter
than the shell's 15-minute footer chip, so an operator sees a missed run
sooner; the page chip and the JSON `stale` field share `STATUS_STALE_AFTER_S`.
Without a snapshot the page shows «بانتظار أول تحديث», `—` counts/ages and the
recorded run if any. `/status` and `/api/status` are HEAD-safe (200, empty
body). Test:

```bash
curl -sS -o /dev/null -w '%{http_code}\n' https://quarry-documentation.toolforge.org/status
curl -sS -I https://quarry-documentation.toolforge.org/status   # 200, no body
curl -sS https://quarry-documentation.toolforge.org/api/status | jq '{stale, age_s, replica_lag_s, schema_version}'
```

## Compression and caching

The app wraps the router with `CompressionLayer` (gzip + brotli) and a
`Cache-Control: no-cache` middleware (`src/main.rs`). Bodies under 512 bytes,
images, event streams, non-2xx responses and `/healthz` are never encoded;
every response except `/healthz` is marked `no-cache` so browsers revalidate
snapshot pages and `/api/*`. Snapshot pages also carry an `ETag`; a repeat
request with `If-None-Match` gets `304` and no body, while `/status` and
`/api/*` have no validator. HTML/JSON typically shrink ~80% on the wire.
Verify:

```bash
curl -sS -D- -o /dev/null -H 'Accept-Encoding: br, gzip' \
  https://quarry-documentation.toolforge.org/ | grep -i 'content-encoding\|cache-control'
curl -sS -D- -o /dev/null https://quarry-documentation.toolforge.org/healthz | grep -i 'cache-control'
# expect content-encoding on / and none on /healthz
etag=$(curl -sI https://quarry-documentation.toolforge.org/overview | awk 'tolower($1)=="etag:"{print $2}' | tr -d '\r')
curl -s -o /dev/null -w '%{http_code}\n' -H "If-None-Match: $etag" \
  https://quarry-documentation.toolforge.org/overview
# expect 304
```

## Security headers

`security_headers` (`src/web/mod.rs`) adds five headers to every router
response and leaves an existing handler value alone. Verify the four that reach
clients through the Toolforge edge:

```bash
curl -sS -D- -o /dev/null https://quarry-documentation.toolforge.org/ \
  | grep -iE '^(x-content-type-options|referrer-policy|x-frame-options|cross-origin-opener-policy):'
# x-content-type-options: nosniff
# referrer-policy: strict-origin-when-cross-origin
# x-frame-options: SAMEORIGIN
# cross-origin-opener-policy: same-origin
```

The app also sends `Permissions-Policy: camera=(), microphone=(),
geolocation=()`, but the Toolforge edge replaces it with
`browsing-topics=()` before the response leaves, so the camera/microphone/
geolocation policy never reaches clients (a local `curl` against the process
still shows it). The app deliberately sets no CSP (inline CSS/script plus the
pinned jsDelivr charts) and no HSTS (Toolforge terminates TLS); the edge adds HSTS and
a report-only CSP of its own, so those two on the wire are not the app's.

## Fallbacks and 404

The router ends with `.fallback(not_found)` and
`.method_not_allowed_fallback(not_found)` (`src/web/meta.rs`):

| Request | Response |
|---|---|
| `GET /does-not-exist` | `404` + `templates/404.html` in the site shell, title «الصفحة غير موجودة», escaped attempted path, links back to the root and the site sections |
| `GET /api/nope` | `404`, `Content-Type: application/json`, body `{"error":"not_found"}` |
| `GET /api/user?u=<unknown>` | `404` JSON `{"error":"not_found"}` |
| `/api/series` query or task failure | `500` JSON `{"error":"internal"}`; the detail stays in the log |
| `HEAD /does-not-exist` and `HEAD /api/nope` | `404` with an empty body |
| `POST /` (unmatched non-API method) | `404` + the same HTML page |

Under `/api/*` every method falls into the JSON branch: for example
`POST /api/home` returns the JSON 404 as well.

The path is percent-decoded before display (malformed escapes stay literal) and
HTML-escaped by the template, so `/x%3Cscript%3E%22` renders as text rather than
markup. 404 bodies are not compressed (the predicate skips non-2xx) but still
carry `Cache-Control: no-cache`. Every page carries an inline SVG favicon data
URI, so browsers do not request `/favicon.ico`; a direct request falls into the
HTML 404.

Verify:

```bash
base=https://quarry-documentation.toolforge.org
curl -sS -o /dev/null -w '%{http_code} %{content_type}\n' "$base/does-not-exist"
curl -sS "$base/api/does-not-exist"      # {"error":"not_found"}
curl -sS -I "$base/does-not-exist" | head -1
curl -sS -o /dev/null -w '%{http_code}\n' -X POST "$base/"
```

## Crawl surface (`/robots.txt`, `/sitemap.xml`)

Both routes are served by `src/web/meta.rs`; neither renders the HTML shell. Robots
is a constant string, and the sitemap only reads the snapshot cache (the same
at-most-once-per-second version check as every page) to stamp `lastmod`.

- `/robots.txt` — `text/plain; charset=utf-8`, about 150 bytes:
  `User-agent: *`, `Allow: /`, then `Disallow: /api/`, `Disallow:
  /articles.csv` and `Disallow: /healthz`, a blank line, then
  `Sitemap: https://quarry-documentation.toolforge.org/sitemap.xml`. `Allow: /`
  keeps the eight pages crawlable; the three `Disallow:` lines keep crawlers off
  the JSON endpoints, the CSV export and the health probe, which have no search
  value and would only expose stale machine snapshots.
- `/sitemap.xml` — `application/xml; charset=utf-8`, sitemap.org 0.9 `urlset`
  with exactly eight `<url>` entries in sitemap order: `/`, `/overview`,
  `/monitor`, `/articles`, `/users`, `/indices`, `/compare`, `/status`. Each `<loc>` is
  `SITE_ORIGIN` plus the path; `<lastmod>` repeats the live snapshot's
  `generated_at` (`2026-12-12T03:25:11Z` shape) on every URL, and is omitted
  entirely when the snapshot is not live (`source` empty or `demo`), so a fresh
  deployment still serves a valid sitemap.
- Excluded by design: `/api/*`, `/articles.csv`, `/healthz`, `/robots.txt`, the
  404 fallback and `/sitemap.xml` itself. `/status` is included even though it
  is footer-only, because it is a public document.
- Both answer `HEAD` with `200` and an empty body, carry
  `Cache-Control: no-cache` like the rest of the site, and are emitted outside
  the Askama shell and the `/api/*` JSON branch.

The Toolforge platform answers `/robots.txt` with its own default until a build
containing this route is live, so a pre-rollout pod can still serve that
default. The app's file takes over once the new pod answers; re-check after a
rollout. The sitemap is small (~0.9 KB) and is gzipped when the client accepts
it.

```bash
base=https://quarry-documentation.toolforge.org

curl -sS "$base/robots.txt"
# User-agent: *
# Allow: /
# Disallow: /api/
# Disallow: /articles.csv
# Disallow: /healthz
#
# Sitemap: https://quarry-documentation.toolforge.org/sitemap.xml

curl -sS -D- -o /dev/null "$base/robots.txt" | grep -i 'content-type'
# content-type: text/plain; charset=utf-8

curl -sS "$base/sitemap.xml" | head -3
# <?xml version="1.0" encoding="UTF-8"?>
# <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
# <url><loc>https://quarry-documentation.toolforge.org/</loc><lastmod>…</lastmod></url>

curl -sS "$base/sitemap.xml" | grep -c '<url>'        # 8
curl -sS "$base/sitemap.xml" | grep -c '<lastmod>'    # 8 with a snapshot, 0 without
curl -sS "$base/sitemap.xml" | grep -o '<loc>[^<]*' | sed 's/<loc>//'
# the eight URLs, in sitemap order
curl -sS "$base/sitemap.xml" \
  | grep -E '/api/|/articles\.csv|/healthz|/robots\.txt|sitemap\.xml' \
  || echo 'excluded routes absent'

for path in /robots.txt /sitemap.xml; do
  curl -sS -I "$base$path" | head -1                  # HTTP/2 200, no body
done
```

If `xmllint` is installed, `curl -sS "$base/sitemap.xml" | xmllint --noout -`
checks well-formedness without fetching twice.

## Hardening checks (cache, JSON errors, final second)

Run these against a throwaway copy so a deliberately broken row or table never
touches the live DB (copy one from Toolforge as shown under “Refresh the data”,
or use a local refresh); without a snapshot the cache checks have nothing to
corrupt:

```bash
cp data/kwwiki.db /tmp/kw-cache.db
DB_PATH=/tmp/kw-cache.db BIND=127.0.0.1:8099 cargo run
base=http://127.0.0.1:8099
```

### One-second version revalidation

Pages and `/api/meta` share `SnapshotCache`'s one-second window: a snapshot read
inside it is served from memory without touching SQLite, and the first request
after it reads `snapshot.version` once and reloads a changed snapshot in that
same request. So `/api/meta.generated_at` may trail a real refresh by up to one
second and then updates on its own; rapid requests do not each run the version
query. The check bumps the stored version with a distinguishable timestamp and
proves both halves against the throwaway DB:

```bash
# Warm the window and remember the served timestamp.
old=$(curl -sS "$base/api/meta" | jq -r .generated_at)
echo "old=$old"
python3 - <<'PY'
import json, sqlite3
c = sqlite3.connect('/tmp/kw-cache.db')
version, payload = c.execute('select version, payload from snapshot where id=1').fetchone()
data = json.loads(payload)
data['generated_at'] = 1893456000  # 2030-01-01T00:00:00Z, distinct from the old value
data['source'] = 'runbook-window'
c.execute('update snapshot set version=?, generated_at=?, payload=? where id=1',
          (version + 1, 1893456000, json.dumps(data)))
c.commit()
PY
# Inside the window: memory only, so the old timestamp is still served.
for _ in 1 2 3 4 5; do curl -sS "$base/api/meta" | jq -r .generated_at; done
# all five lines equal $old (if one differs, the window had already expired)
sleep 1.2   # first request after the window checks the version and reloads
curl -sS "$base/api/meta" | jq '{generated_at, source}'
# 1893456000, "runbook-window"
```

### Last-good snapshot after a corrupt payload

The cache trusts a version check for one second: snapshot reads inside that
window are served from memory without touching SQLite, and the first request
after the window reads `snapshot.version` once, deserializing the JSON only
when the version changed.
The attempt is stamped before the query, so a failed read is retried once per
window, not on every request. `Db::try_snapshot_version` separates “no row”
(`Ok(None)`) from a read error, and a failed reload keeps the previous snapshot
in memory. Startup is the one exception: if the payload is already corrupt when
the process starts, the cache starts empty and logs it; the last-good guarantee
covers reloads after a good load. Sleep past the one-second window after each
SQL change below, or the next request is answered from memory instead.

```bash
# note the loaded values
curl -sS "$base/api/meta" | jq '{participants_total, generated_at, source}'
python3 - <<'PY'
import sqlite3
c = sqlite3.connect('/tmp/kw-cache.db')
payload = c.execute('select payload from snapshot where id=1').fetchone()[0]
open('/tmp/kw-payload.json', 'w').write(payload)
c.execute("update snapshot set version=version+1, payload='not json' where id=1")
c.commit()
PY
sleep 1.2   # cross the revalidation window so the next request checks the version
curl -sS "$base/api/meta" | jq '{participants_total, generated_at, source}'
# same values as before; the log shows
# "snapshot reload failed; keeping last good snapshot"
python3 - <<'PY'
import sqlite3
c = sqlite3.connect('/tmp/kw-cache.db')
c.execute('update snapshot set version=version+1, payload=? where id=1',
          (open('/tmp/kw-payload.json').read(),))
c.commit()
PY
sleep 1.2
curl -sS "$base/api/meta" | jq .participants_total   # repaired payload is picked up
```

Only a deleted row swaps in the empty placeholder:

```bash
python3 - <<'PY'
import sqlite3
c = sqlite3.connect('/tmp/kw-cache.db')
c.execute('delete from snapshot')
c.commit()
PY
sleep 1.2
curl -sS "$base/api/meta" | jq '{participants_total, source, stale}'
# 0, "", true — and no "reload failed" warning: absence is not an error
```

### JSON 404 and 500 bodies

```bash
curl -sS -o /tmp/u.json -w '%{http_code} %{content_type}\n' "$base/api/user?u=__missing__"
cat /tmp/u.json    # {"error":"not_found"}

# Unknown user symbols answer 200 with empty candles and never scan revisions.
curl -sS "$base/api/series?mode=user&symbol=__missing__&interval=1h&metric=edits"
# {"candles":[],"volume":[],"meta":{...}}

# Force a 500 with a whole-site series after breaking the throwaway DB.
sqlite3 /tmp/kw-cache.db 'DROP TABLE revisions;'
curl -sS -o /tmp/s.json -w '%{http_code} %{content_type}\n' \
  "$base/api/series?mode=index&interval=1h&metric=edits"
cat /tmp/s.json    # {"error":"internal"}
```

The log carries the real SQLite/task error with the request's mode, symbol,
interval and metric; the body must never contain a path or SQL fragment.

### Final-second replica inclusion

The stored window is inclusive (`ts >= start AND ts <= end`) while the replica
query is half-open, so `refresh.rs::replica_window` passes `end + 1 s`
(`20270131000000` at the competition end). The unit test pins the contract:

```bash
cargo test replica_window_keeps_the_inclusive_end
```

On a completed window, check the newest stored revision; a row stamped
`2027-01-30T23:59:59Z` proves the final second was fetched, and no row may be
later than the competition end:

```bash
sqlite3 data/kwwiki.db \
  "select strftime('%Y-%m-%dT%H:%M:%SZ', max(ts), 'unixepoch') from revisions;"
```

While the window is still open `end` is `min(now, COMPETITION_END)`, so the
same `+1 s` rule applies to the request-time bound; the unit test remains the
authoritative check until the competition closes.

## Refresh the data

`refresh` is the heavy command that cron runs every five minutes:

```bash
# local SQLite path is data/kwwiki.db, but a local machine cannot reach the
# replica; run this on Toolforge (or the bastion with replica.my.cnf).
cargo run -- refresh
```

Source map: `src/refresh.rs` drives the pipeline, `src/replica.rs` queries
MySQL, `src/arwiki/` is the Action API client (`mod.rs` root/re-exports,
`http.rs` request plumbing, `participants.rs` participants/accounts,
`articles.rs` `siteinfo` and article metadata), and `src/series/` computes
lazy chart candles (`mod.rs` types, `aggregate.rs` bucketing, `tests.rs`).
`refresh.rs` and `replica.rs` stay single files by design (their size does not
justify a split).

Environment for the replica:

| Variable | Default | Meaning |
|---|---|---|
| `TOOL_REPLICA_USER` / `TOOL_REPLICA_PASSWORD` | from `~/replica.my.cnf` | replica credentials |
| `REPLICA_HOST` | `arwiki.analytics.db.svc.wikimedia.cloud` | replica host |
| `REPLICA_DB` | `arwiki_p` | database |
| `REPLICA_PORT` | `3306` | port |
| `DB_PATH` | `data/kwwiki.db`; Toolforge `$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3` | SQLite file |

The job prints one line like:

```text
refresh finished participants=131 events=1589 articles=317 refs=317 source=replica+api
```

Inspect the snapshot without the web UI:

```bash
python3 - <<'PY'
import sqlite3, json
c = sqlite3.connect("data/kwwiki.db")
print(c.execute("select count(*) from revisions").fetchone())
print(json.loads(c.execute("select payload from snapshot").fetchone()[0])["generated_at"])
PY
```

A failed refresh exits non-zero, records `refresh_runs.status='error'`, and
leaves the previous snapshot untouched. Check the latest run:

```bash
sqlite3 data/kwwiki.db 'select started_at,status,detail from refresh_runs order by id desc limit 3;'
```

### Freshness vs. the competition window (`generated_at`)

`refresh` computes `started = time::now()` and `end = started.min(COMPETITION_END)`
(`src/refresh.rs`), then calls `build_snapshot(end, …)`. Every window that
`build_snapshot` derives from that argument is therefore computed **as of
`end`** (`src/model/build.rs`): `today`/`yesterday`, the rolling
1h/6h/24h/72h/7d/30d counters, the seven-day `daily_top` span, the last `daily`
row, and `window_end` (`1801353599` = `2027-01-30T23:59:59Z` after the
deadline). Only afterwards does `refresh` overwrite `snapshot.generated_at`
with `started`, the real run start.

Freshness and data windows are deliberately decoupled:

- staleness (`snapshot_stale`, 900 s), `/api/meta.generated_at`, the
  `/api/status` age (300 s) and the header countdown anchor
  (`generated_at + 300 s`) all read `generated_at`;
- the snapshot-derived dashboard data stays clamped to the competition end, so
  the final day (`2027-01-30`) keeps rendering as "today" and `daily_top` keeps
  the last seven competition days.

Request-time windows are not snapshot fields: `/api/home.hours` (trailing 48 h)
and `?range=` read stored `revisions` at request time and simply return an
empty tail once the deadline passes.

After the deadline, a run every five minutes keeps `generated_at` current, so
the shell stays fresh; it only turns «بيانات قديمة» when the job stops long
enough for `generated_at` to age past the normal 15-minute threshold
(`/api/status`, stricter, flips at 300 s). The data never starts advancing
past `COMPETITION_END` again.

Check it where a refresh can run (Toolforge, or the bastion with replica
credentials), with the deadline already in the past:

```bash
show() {
  python3 - <<'PY'
import json, sqlite3
c = sqlite3.connect("data/kwwiki.db")
snap = json.loads(c.execute("select payload from snapshot where id=1").fetchone()[0])
print(snap["generated_at"], snap["window_end"])
PY
}
echo "before: $(show)"
cargo run -- refresh
echo "after:  $(show)"
# generated_at advanced to the new run start; window_end is still 1801353599
```

The served values tell the same story:

```bash
curl -sS "$base/api/meta" | jq '{generated_at, stale}'
# stale:false while the cron runs; after it stops, true once age exceeds 900 s
curl -sS "$base/api/home" | jq '{generated_at, window_end}'
# generated_at recent, window_end 1801353599
```

### Article metadata and the schema

Every refresh first classifies each created page with `prop=info`
(recipe 5b, ≤50 titles per batch): `missing` becomes deleted, `redirect` becomes
redirected, otherwise live. Statuses are stored in `article_refs.redirected`
and `missing_at` without resetting metadata freshness; `GET /api/status` and
the snapshot filters expose the result. A failed status batch logs a warning
and keeps cached statuses.

The same refresh step fills `article_refs` for creations whose row is missing,
incomplete or older than six hours (`REFS_MAX_AGE_S`). Each ≤50-title batch asks
`prop=info|revisions|langlinks|images|categories` with `lllimit/imlimit/cllimit=max`
and `rvslots=main`, then stores the `<ref` count, infobox flag and the three
list counts (all nullable). Pages the API returns with `pageid: null` (deleted
between the replica pass and the metadata query) get a `missing_at` tombstone
and their cached values cleared. The same refresh cycle marks every page id the
batch reported missing as deleted in the in-memory metadata map used to build
the snapshot, so a tombstoned article cannot keep publishing old
refs/langlinks/images/categories while its `deleted` status stays filterable.
`metadata_needed` skips a fresh tombstone for seven days (`MISSING_RETRY_S`),
then retries it once: success clears it in `save_metadata`, while a page still
missing is restamped. A failed batch keeps the previous cached values and does
not fail the run.

#### Orphan `article_refs` sweep

`metadata_needed` only looks at the current creation set, so a never-filled
`article_refs` row that dropped out of it would otherwise never be retried.
Each refresh also asks `stale_orphan_refs` for rows with no tombstone
(`missing_at IS NULL`), at least one NULL metadata column, `updated_at` at
least 24 hours old (`ORPHAN_RETRY_S`), a page id outside the current creation
set, and a stored title from the newest `revisions` row. Rows without a stored
title cannot be looked up and are skipped, never deleted. The titles join the
same API batch:

- a live page is refilled by `save_metadata` and leaves the sweep;
- an API answer with `pageid: null` tombstones it via `mark_missing` and prunes
  it from the metadata map used to build the snapshot.

The sweep itself never tombstones anything, and ids in the current creation set
are excluded, so a live page cannot be tombstoned by this pass.

Counts differ by construction: the «المقالات» card and `articles_total` count
creation **events** (`rev_parent_id = 0` rows in `articles[]`), while
`article_refs` holds one row per page id. A page with two parent-less revisions
therefore makes the article count exceed the refs count — the observed 603
creations versus 602 distinct page ids — which is expected, not a missing
metadata row.

Schema version 3 added the nullable metadata columns; version 4 adds the
nullable `missing_at` tombstone and version 5 adds the nullable `redirected`
status flag. The constant is `SCHEMA_VERSION` in
`src/db/schema.rs` (re-exported as `db::SCHEMA_VERSION`). Opening the DB
(`web` or `refresh`) checks
`PRAGMA table_info(article_refs)` and adds any missing column with `ALTER TABLE
… ADD COLUMN`, then stamps `schema_version=5`; the migration is idempotent,
needs no manual command, and old rows simply read `NULL` until the next
metadata refresh fills them. Because list continuation is not followed, counts
are capped at the API list limit (`max`); this is a documented lower bound, not
an exact total for link/image/category-heavy articles.

### Cron on Toolforge

The scheduled job uses the same build image as the webservice. After a successful
deployment (image shortname `web`):

```bash
ssh -i ~/.ssh/lokasBot_id -o IdentitiesOnly=yes lokas7755@login.toolforge.org
become quarry-documentation toolforge jobs run kwwiki-refresh \
  --image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest \
  --schedule '*/5 * * * *' \
  --command '/workspace/target/release/kwwiki refresh' \
  --mount all \
  --timeout 240 \
  --filelog

# prove one run first if you prefer:
become quarry-documentation toolforge jobs run kwwiki-refresh-once \
  --image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest --command '/workspace/target/release/kwwiki refresh' --mount all --wait

become quarry-documentation toolforge jobs list
become quarry-documentation toolforge jobs logs kwwiki-refresh

# reproducible definition (optional): loads only the named job
become quarry-documentation toolforge jobs load toolforge-jobs.yaml
```

`--mount all` is required: the job must see `$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3`.
The job gets `TOOL_REPLICA_USER`/`TOOL_REPLICA_PASSWORD` from the build-service
environment. Changing the interval means deleting and re-creating the job with a
new `--schedule`.

Set the shared DB aside if you need to test the web UI locally with real data:

```bash
scp -i ~/.ssh/lokasBot_id lokas7755@login.toolforge.org:/data/project/quarry-documentation/kwwiki/kwwiki.sqlite3 /tmp/kwtest.db
DB_PATH=/tmp/kwtest.db cargo run
```

Never commit `data/*.db*`.

## Backup and restore

`kwwiki backup` takes a consistent online copy of the SQLite snapshot with
`VACUUM INTO`, verifies it, and keeps the newest seven archives. It is the
supported path on Toolforge because the runtime image has **no `sqlite3` CLI**;
`scripts/backup.sh` does the same through the `sqlite3` shell and remains a
local convenience only. The Rust command is the **scheduled path**:
`toolforge-jobs.yaml` includes `kwwiki-backup` (daily 03:10 UTC), and that job is
live in the `quarry-documentation` namespace.

```bash
become quarry-documentation toolforge jobs load toolforge-jobs.yaml
become quarry-documentation toolforge jobs list
become quarry-documentation toolforge jobs logs kwwiki-backup
```

Loading the manifest also refreshes `kwwiki-refresh`; both jobs use the same
`web:latest` image and `--mount all`. The job **is scheduled live** (created
2026-12-13): `kwwiki-backup`, daily at `10 3 * * *`, running
`/workspace/target/release/kwwiki backup …`; `toolforge-jobs.yaml` reproduces it.
Verify with `toolforge jobs list` and `toolforge jobs logs kwwiki-backup`.

```bash
# local: data/kwwiki.db → backups/kwwiki-YYYYmmddTHHMMSSZ.sqlite3
cargo run -- backup

# explicit database and destination
cargo run -- backup /tmp/kwtest.db /tmp/kwwiki-backups

# on Toolforge, from the tool account (absolute paths; a job's cwd is not the repo)
become quarry-documentation /workspace/target/release/kwwiki backup \
  "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3" "$TOOL_DATA_DIR/kwwiki/backups"

# local convenience only — needs the sqlite3 shell, which Toolforge lacks
bash scripts/backup.sh
```

The Rust command defaults the database to `$DB_PATH`, else
`$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3`, else `data/kwwiki.db`, and the
destination to `backups/`. The shell script keeps its own fallbacks (`$KW_DB`,
then `$DB_PATH`, then `data/kwwiki.db`) and requires `sqlite3` on `PATH`.

Both write a temp file beside the final name, require
`PRAGMA integrity_check` and `PRAGMA quick_check` to return `ok`, and only then
rename the file to `kwwiki-<UTC stamp>.sqlite3`; the Rust command prints that
final path on stdout and exits non-zero on error. On any failure the temp file is
removed. Neither writes to the source database or replaces an existing archive:
a second run in the same second fails instead of clobbering the first.
`VACUUM INTO` and `.backup` both read the source in a single transaction, so the
copy is safe while the five-minute refresh is writing, though it reflects the
state at the moment it ran.

Retention: after each successful archive the `kwwiki-*.sqlite3` names in the
destination are sorted newest-first and everything past the seventh is deleted.
Copy archives elsewhere if you need a longer history; the store is derived data,
so a lost database costs a reconstruction after the next refresh, not analytics
history. Keep the destination outside the checkout or add it to `.gitignore`:
archives are data and are never committed.

### Restore

`/status` shows the newest archive in its ninth card, «آخر نسخة احتياطية»
(UTC stamp plus a size such as «1.1 م.ب», or «لا توجد نسخة بعد»), and
`/api/status` carries the same values as `last_backup_at` / `last_backup_size`
(null when no archive exists). The card's dot badge reads «حديثة» when the
newest archive is inside the 26-hour window and «تحتاج نسخة» when it is
missing or older; the threshold is the daily 03:10 UTC job plus two hours of
grace (`backup_stale` in `/api/status`, `now - last_backup_at > 93,600` s), so
a missed or failing backup job shows up the same day instead of waiting for a
human to compare dates. The page reads the `backups` sibling of the
live database file — `$TOOL_DATA_DIR/kwwiki/backups` on Toolforge,
`data/backups` locally — unless `KW_BACKUP_DIR` overrides the directory.
A missing or unreadable directory only shows the empty state and never fails
the page, so check the card after the first scheduled run to confirm the
backup job is writing where the web app reads.

Restore only while nothing writes the file, and verify before restarting:

```bash
# 1. stop the writer (the scheduled refresh) and the readers (web service)
become quarry-documentation toolforge jobs delete kwwiki-refresh
become quarry-documentation toolforge webservice stop

# 2. check the archive, then put it in place of the live database
sqlite3 backups/kwwiki-YYYYmmddTHHMMSSZ.sqlite3 'pragma integrity_check;'  # expect ok
cp backups/kwwiki-YYYYmmddTHHMMSSZ.sqlite3 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3"
chmod 664 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3"
sqlite3 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3" 'pragma integrity_check;'

# 3. restart the readers, then re-create the writer
become quarry-documentation toolforge webservice start
become quarry-documentation toolforge jobs load toolforge-jobs.yaml
```

Copy only the `.sqlite3` archive. Do not restore the live database's leftover
`-wal`/`-journal` file with it: the archive is self-contained.

To inspect a backup without touching the live file, restore to a new path
instead — every `DB_PATH` consumer, including a local `cargo run`, reads that
copy:

```bash
cp backups/kwwiki-YYYYmmddTHHMMSSZ.sqlite3 /tmp/restored.sqlite3
sqlite3 /tmp/restored.sqlite3 'pragma quick_check; select count(*) from revisions;'
DB_PATH=/tmp/restored.sqlite3 cargo run
```

Scheduling is live: `kwwiki-backup` in `toolforge-jobs.yaml` runs daily at
03:10 UTC with `--mount all` and an absolute destination under
`$TOOL_DATA_DIR`, so backups stop only if you delete the job or stop loading
the manifest. Do not create a second backup job; check `toolforge jobs list`
first and use `toolforge jobs logs kwwiki-backup` after the first scheduled run.

## Pages and lazy endpoints

- `/` — the contests index: the «المسابقات» heading, a one-line note and one
  card per registered competition (name, period, status «نشطة») linking
  `/overview`; below the list a disabled «إضافة مسابقة» button and a hint that
  points to لوقا on arwiki (adding a contest is a code/registry edit). The page
  renders no snapshot metrics, cards or charts and starts no `/api/home` fetch:
  it is only the selector into `/overview`.
- `/overview` — the dashboard (the former home content): header metrics, today
  cards and the today-scoped index cards («مقالات أُنشئت اليوم», «تعديلات
  اليوم», «تعديلات اليوم على المقالات القائمة», «مستخدمون نشطون اليوم», each
  change labelled «مقارنة بالأمس») are server-rendered from the snapshot; the
  page fetches `/api/home` immediately on script start and fills progress, the
  today-vs-yesterday table,
  needs-attention, «خريطة الحرارة» (with its inline filter tray), pulse,
  participation (bars, SMA/Bollinger chips and the «اتجاه آخر 7 أيام» trend),
  rankings, the daily-only «أفضل المشاركين» table, daily chart, quality,
  recent articles and the feature rows (streaks, records, arrivals, review
  flags); the visibility observers only re-call the guarded loader. The tray's search,
  minimum today's edits, change threshold, scope/size/metric/color and
  wiki-group filters repaint client-side without a refetch; the scope pill is
  الكل/حسب القواعد/«الأكثر تغيرًا» (top three by absolute percent change of
  the selected metric vs yesterday)/«الأكثر نشاطًا»/«الأقل نشاطًا» (top three
  by the selected metric). «أرقام قياسية خلال المسابقة» shows the window
  peaks. «مقالات تحتاج مراجعة» links to `/articles?sort=refs&dir=asc` and
  `?sort=categories&dir=asc`
  because the articles page has no zero/max metadata filter. «نشاط الساعة»
  draws the 48 ascending UTC buckets from `hours` as edits/articles bars plus a
  «عرض البيانات كجدول» disclosure (newest first: الساعة UTC/تعديلات/مقالات/
  محررون); `edits` includes creations, `articles` is the creation subset, and
  `editors` is distinct. An all-zero window reads «لا نشاط مسجل في آخر 48
  ساعة». The chart is focusable and its `aria-label` carries the window totals,
  peak hour and current hour; the «خريطة الحرارة» tiles use one roving tab stop
  (arrows move, Home/End jump). A «المدة» selector above the cards switches
  the index cards, heatmap and participation chart to `?range=` (`1h`/`6h`/
  `12h`/`1d`/`2d`/`3d`/`yesterday`/`1w`/`2w`/`1m`/`3m`/`all`; the default اليوم
  removes the query); each
  today-only section keeps its snapshot data and shows «هذا القسم يعرض بيانات
  اليوم فقط». The status line reports the range and its UTC window.
- `/monitor` — filters and table markup are static; rows arrive from
  `/api/monitor` when the table is near the viewport. «الأعمدة» hides the
  pace/edits/articles/gaps/summary groups (persisted in `localStorage`),
  «المجموعة» multi-selects distinct `wiki_groups` keys (Arabic labels only,
  «الكل»/«مسح» plus a count badge), «الوتيرة» filters صاعدة/مستقرة/هادئة,
  «الفترة» filters rows by a windowed edit count (`1h`→`edits_1h`,
  `6h`→`edits_6h`, `1d`→`edits_24h`, `3d`→`edits_72h`,
  `yesterday`→`edits_yesterday`, `1w`→`edits_7d`, `all`→`edits_total`; the
  rolling `12h`/`2d`/`2w`/`1m`/`3m` choices lazily fetch
  `/api/home?range=<key>` once per key and filter on that per-user count; a
  non-`all` choice keeps counts > 0),
  «أدنى تعديلات/ساعة» thresholds `edits_1h` (0 = off), and all of them compose
  with search, the presets and each other; footer totals/count and CSV export
  follow the filtered rows. Sorting uses a real button inside each
  `th[data-key]`; the active column toggles direction and carries `aria-sort`
  (name/group ascending, numeric descending). The table wrapper is a named
  `role="region"` scroll area with a screen-reader caption and scoped header
  cells, radio sets sit in `role="group"` blocks, and each saved-view delete
  carries «حذف العرض: <name>». The rolling month option (like 12h/2d/2w/3m)
  reads `/api/home?range=1m` `range_stats.users`, including users with no
  seven-day activity; an all-zero legacy 72-hour column is repaired from
  `/api/home?range=3d`. The scope pill offers الكل/حسب القواعد/«الأكثر
  تغيرًا» (stored key `observer`, top five by absolute `change_24h`)/«الأكثر
  نشاطًا»/«الأقل نشاطًا» (top five by `edits_24h`); there is no watchlist
  scope, and an older stored `watch` or any unknown value falls back to
  «الكل». The gap columns are «متوسط الفاصل (تعديل)» (بين التعديلات) and
  «متوسط الفاصل (مقالة)» (بين المقالات). «العروض المحفوظة» restores a named
  search/preset/column/filter combination (scope, contest groups, size, change,
  wiki groups, the «الفترة» range, pace, minimum edits) from
  `kwwiki.monitor.views.v4` (the default view applies on load; v1–v3 views
  still load, with missing population filters defaulted and an absent range as
  «الكل», then are rewritten as v4). «تصدير العروض» downloads
  `kwwiki-monitor-views-YYYYMMDD-HHMM.json` with `version: 4`, an `exported_at`
  stamp and every view's id, name, search, preset, columns, scope/contest
  groups, size/change buckets, wiki groups (`wikiGroups`), pace, `range` and
  `min1h` — but no default id. «استيراد العروض» reads such a file as UTF-8,
  validates every view before touching the list, accepts version 3 (migrated
  with `range: all`) or 4, then merges by name (default; same-name view
  replaced in place, colliding ids reassigned) or replaces all; a default id
  that no longer exists afterwards is cleared, and any failed check prints
  «ملف JSON غير صالح…», «بنية الملف غير صحيحة…», «إصدار الملف غير مدعوم؛
  المطلوب الإصدار 4 (أو 3 للترحيل).» or «عرض غير صالح في الملف…» in the tray
  alert. «تنزيل CSV»
  writes the filtered and sorted rows with exactly the
  visible groups, «تحديث» refetches, and the three presets set common filters
  while resetting the wiki group, pace and minimum-edit filters. The leading
  «تحديد» checkbox column is a comparison selector, not a data column: column
  toggles, CSV export and saved views ignore it. Two users can be picked; a
  third check is reverted with «يمكن تحديد مستخدمين اثنين فقط للمقارنة.», one
  pick shows «اختر مستخدمًا آخر للمقارنة», and two show «قارن المحددين» →
  `/compare?mode=user&a=<first>&b=<second>` in pick order. Picks are keyed by
  name and survive sorting/«تحديث», but presets, a user-scope change and
  applying a saved view clear them. Keyboard:
  arrows move between rows, Enter opens the user, `c` copies the focused row as
  TSV (textarea fallback when the clipboard is blocked). «وتيرة» is derived
  from last-hour edits / (24-hour edits ÷ 24): ≥1.5 صاعدة, ≤0.5 هادئة, else
  مستقرة.
- `/users`, `/indices` — sidebar is server-rendered; `/api/series` is fetched
  for the selected user/index at the 5-minute default interval. Both open on
  the «المقالات المنشأة» (`articles`) user metric; the time and indicator
  controls sit above the chart and the sidebar search is a compact 18rem-max
  field. An `#stock-summary` strip above the chart derives total edits from the
  summed `volume`, created articles from the cumulative `articles` series
  (last close − the balance before the first visible bucket) and the average
  edits per bucket; when the chart shows another metric the page fetches
  `/api/series?metric=articles` once and caches it. `?i=` selects
  1m/5m/10m/15m/1h/2h/1d/1w/1M; `?r=1h|6h|12h|1d|2d|3d|1w|2w|1M|3m|all` applies a range preset
  (1h→1m×60, 6h→5m×72, 12h→15m×48, 1d→15m×96, 2d→1h×48, 3d→1h×72,
  1w→2h×84, 2w→1d×14, 1M→1d×30, 3m→1d×90, all→1d with every loaded bar), «ملاءمة» clears it, «نسخ رابط العرض» copies the canonical
  `u/i/r/m` URL (`m` = articles default, edits/bytes/net/perArticle; index
  pages omit it), and `R` refetches. Bollinger(20, 2σ) is on by default; RSI 14
  and ATR 14 are optional and join the crosshair legend when enabled. «تنزيل
  CSV» exports the same seven columns as the «عرض البيانات كجدول» disclosure
  (time, open, high, low, close, the active metric's close value, volume) from
  the loaded candles only, with raw numbers to two decimals, blank volume when
  absent, UTF-8 BOM + CRLF and a
  `kwwiki-<symbol>-<interval>-<metric>-<YYYYMMDD-HHMM>.csv` filename; the
  button is disabled until rows exist. With no participants the sidebar and
  chart read «لا يوجد مستخدمون في هذه اللقطة بعد؛ ستظهر القائمة بعد أول
  تحديث.»; a selected user with no chart points shows «لا توجد بيانات كافية
  لهذا المستخدم بعد؛ ستظهر بعد أول تحديث.», an unknown `?u=` is rewritten to
  the first listed user, and a failed `/api/user` leaves the server-rendered
  summary cards unchanged. The latest-articles panel reads «لا بيانات لعرض
  المقالات.» with no selection or «لا مقالات مسجلة لهذا المستخدم بعد.» when
  the selected user has no creation.
- `/compare` — server-rendered shell plus two `/api/series` fetches. `mode=user|index`,
  `a`/`b` are canonicalized (exact, then case-insensitive; unknown/blank uses
  the first two accepted participants or the first two indices), `i` accepts
  1m/5m/10m/15m/1h/2h/1d/1w/1M (default 5m), and `m=articles|edits|bytes|net` is
  user-only. Both sides are normalized to percent change from their own first
  visible close by default; «قيمة مطلقة» switches to raw values, and a zero or
  negative baseline forces absolute with a note. The «ب − أ» table shows first
  value, current value, change %, high and low; user mode also lists articles,
  edits, bytes, refs, average gap and last edit. Picker links keep the current
  interval/metric; changing a side to the other side's symbol swaps the pair.
  Each picker search matches the English key and the Arabic label, and the
  canonical URL plus both picker hrefs are synced before the two series
  requests, so the address bar survives a failed fetch. «تبديل الطرفين» works
  without JavaScript through its rendered href (`mode`, the swapped `a`/`b`,
  `i`, and `m` for user mode). With JavaScript, a plain click swaps in place:
  picker heads/highlights, legend keys, chart colors (side أ keeps `--c1`, side
  ب keeps `--c2`, so the entities trade colors), the participant table's أ/ب
  cells and mirrored deltas, and the client-rendered «ب − أ» deltas, which
  change sign; the canonical URL and every picker/swap href are rewritten.
  Modified and middle clicks follow the href instead. «نسخ رابط المقارنة»
  starts hidden and appears only after the script initializes; it copies the
  canonical absolute `/compare?mode=…&a=…&b=…&i=…[&m=…]` URL via the Clipboard
  API on a secure context, otherwise it reveals a readonly input with the URL
  selected and tries `execCommand("copy")`, reporting in an aria-live status.
  «تنزيل CSV» exports the
  comparison disclosure rows (time, side أ, side ب, difference) over the union
  of both series, with blanks where a side is missing, one-decimal percent
  values in relative mode and three-decimal absolute values, BOM + CRLF and a
  `kwwiki-compare-<a>-<b>-<metric>-<scale>-<interval>-<YYYYMMDD-HHMM>.csv`
  filename; it is disabled until rows exist. With no usable pair the shell
  shows «لا يوجد مشاركون صالحون للمقارنة في البيانات المحمّلة بعد؛ ستظهر
  المقارنة بعد أول تحديث.» (users) or «لا توجد مؤشرات صالحة للمقارنة بعد؛
  ستظهر المقارنة بعد أول تحديث.» (indices); one empty side reads «لا توجد
  بيانات كافية للطرف أ («…») بعد؛ يُعرض الطرف ب وحده.» (or the mirrored ب/أ
  sentence), and both empty read «لا توجد بيانات كافية للمقارنة بعد؛ لم
  تُسجَّل أي تعديلات لأي من الطرفين.».
- `/articles` — server-rendered snapshot rows; `per_page=25|50|100|200`
  (default 100, `articles::PAGE_SIZE`). Filters: `range` (creations in the
  shared UTC window; `all`/absent/unknown means no filter), `q`
  (title/creator substring), `creator`, `min_bytes`, `min_refs`, `min_images`,
  `min_categories`, the `has_langlinks`/`has_infobox`/`has_refs` flags (`1`),
  `dir=asc|desc`, and
  `sort=created|title|bytes|edits|refs|langlinks|images|categories`; unknown
  sort falls back to creation date, newest first. A «الفترة» strip of
  `range` buttons sits above the filters; each button carries the other active
  filters and resets to page 1. Filtering and sorting run
  before pagination, `?page=` is clamped to the filtered result set, and
  pager/jump links preserve the active filters (including flags and
  `per_page`). A non-default `range` also appears first in the chip row (the
  full chip order is range, q, creator, min_bytes, min_refs, has_langlinks,
  has_infobox, min_images, min_categories, has_refs, sort, dir, per_page). When
  any filter is non-default the page shows active-filter chips above the table:
  each chip drops its own parameter, keeps the rest (defaults omitted) and
  resets to `?page=1`; «نسخ رابط التصفية» copies
  `/articles?page=<n>` plus that same canonical suffix (clipboard API when
  available, otherwise a readonly fallback input and `execCommand("copy")`,
  with the aria-live status reporting success or manual copying), and «مسح
  الكل» links to plain `/articles`. «معلومات» renders «نعم» when present,
  «لا» when the fetched page is known to have none, and «—» when not collected;
  «الفاصل عن المقالة السابقة» (the gap بين المقالات; «أول مقالة» for a
  creator's first) stays `—` when that gap is unknown. Other metadata columns
  show `—` until the six-hour cache fills;
  metadata filters and sorts treat `—` as unknown (`min_refs`/`min_images`/
  `min_categories` never match, metadata sorts keep it last). There is no
  zero/max metadata filter; use ascending refs/categories sorts for zero-count
  review. The filtered summary strip reports count, summed bytes, average known
  refs and average known «الفاصل عن المقالة السابقة» (بين المقالات).
  «التصفيات المحفوظة» stores named query strings
  (minus `page`, including `range`) in `localStorage` under
  `kwwiki.articles.filters.v1`, each row
  linking back to `/articles?<filters>&page=1` with an × delete and a count of
  active filters; saving the same name replaces that entry, and no saved filter
  is auto-applied on load.
- `/articles.csv` — same `select_articles` filters, `status` filter, `range` window and sorts as
  `/articles`, without paging. UTF-8 BOM + CRLF, 14 Arabic headers (including «الحالة»), timestamped attachment
  filename, at most 10,000 rows; `X-Truncated` is `1` when clipped, and
  `X-Total-Rows` is the full filtered count. A text field starting with `=`,
  `+`, `-`, `@`, tab or CR is quoted and prefixed with `'` so a spreadsheet
  treats it as text, not a formula. Verify with
  `curl -sS -D- 'https://quarry-documentation.toolforge.org/articles.csv?min_refs=1' -o /tmp/a.csv`
  and check for `content-disposition`, `x-truncated`, `x-total-rows`; open the
  first bytes to see the BOM (`EF BB BF`).
- `/status` — footer-only operator page (not in the nav): eight server-rendered
  cards for snapshot age/ISO time, participants, article creations, schema
  version, the last refresh run, the newest ingested revision with its replica
  lag, the data source and a `/healthz` link, with a freshness chip
  and a 1-second countdown. It re-fetches `/api/status` every 60 s and
  re-renders the cards without a reload; a failed poll shows a soft error line
  and keeps the last values. No snapshot means «بانتظار أول تحديث» and `—`
  counts; no stored revision means `—` for the import time and lag. Its
  freshness window is 300 s, stricter than the shell's 15-minute
  chip. See the status section above for the JSON fields.
- `/api/meta`, `/api/status`, `/api/home`, `/api/monitor`, `/api/series`,
  `/api/user` — JSON only; read SQLite; no wiki calls. `/api/status` returns
  `now`, optional `generated_at`/`age_s`, `stale` (no snapshot or
  `age_s >= 300`), `latest_revision_at`/`replica_lag_s` (newest stored revision
  and its clamped distance behind `generated_at`), the two snapshot counts,
  `schema_version` and the last
  `refresh` without its detail. `/api/home` includes `hours` (48 ascending
  UTC buckets with `t`, `edits`, `articles`, `editors`) and accepts
  `?range=<key>`: a valid key adds `range` and `range_stats` (`key`, inclusive
  `since`/`until`, `totals` and per-user `edits`/`articles`/`bytes`/`net`),
  while absent/blank/`today`/unknown keeps the plain payload. `hours` and the
  range aggregate are computed from `revisions` per request instead of read
  from the snapshot; `/api/series` likewise queries `revisions` on demand.
  `/api/meta` is polled by the shell and `/api/status` by `/status`.
- `/healthz` — plain `ok`; never touches the database.
- `/robots.txt` — plain text with `Allow: /` for the eight pages, `Disallow:`
  lines for `/api/`, `/articles.csv` and `/healthz`, and a `Sitemap:` pointer;
  see the crawl surface section above.
- `/sitemap.xml` — eight-URL sitemap.org 0.9 `urlset`, with the snapshot
  `generated_at` as `lastmod` on every entry when a snapshot is live and no
  `lastmod` without one.

## Live development

```bash
./scripts/dev.sh
```

`cargo-watch` watches `src/`, `templates/`, `static/`, `data/`, `Cargo.toml`, and
`rust-toolchain`; debug builds poll `/__dev/version` and reload. Notes:

- Editing `data/home.json` only changes labels/placeholder values; the live snapshot comes from SQLite.
- SQLite files under `data/` are ignored by the watcher (`--ignore 'data/*.db*'`).
- Chart assets are pinned, not floating: ApexCharts `4.7.0` (JS + CSS) on `/overview`
  only, Lightweight Charts `4.2.0` on `/users`, `/indices` and `/compare`, both
  from jsDelivr with `integrity="sha384-…"` + `crossorigin="anonymous"` (hashes
  in `design.md` §External assets). Without network the chart box shows its
  fallback text.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same three on every push/PR to `main`. The deploy workflow additionally
builds release.

## Filter popover manual check

At 1280×800 open a tray whose trigger sits near the bottom of the viewport
(scroll so the heatmap toolbar in «خريطة الحرارة» is low on screen): with CSS
anchor positioning the panel flips above the trigger (`--filter-up`, 0.35rem
clear of the summary); in an engine without it the panel shifts up via the
`toggle` clamp and stays 8px inside the viewport. Then, with the tray still
open, resize 1280 → 360: crossing 700px closes every open
`details.filter`/`details.subfilter`. On desktop also open a nested subfilter
(«حسب القواعد» → «المجموعات», or «حد التغير») and confirm its menu opens as a
side flyout beside the parent panel, flips to the side with room, and points
its chevron at that side; below 701px the same subfilter must stay inline under
its summary. Reopen a tray at 360 and confirm the sheet keeps 12px insets,
stays inside the layout viewport (`max-inline-size:
calc(100% - 1.5rem)`, so a classic scrollbar cannot push it off-screen), adds
no horizontal document scrollbar, and closes as soon as focus tabs outside it.

## Mobile manual check

At 360px wide open `/articles` with a filter applied and measure the export
pill (a reset link rendered as `a.articles-reset` uses the same rule):

```js
document.querySelector(".articles-actions .export-link").getBoundingClientRect().height; // ≥ 44
```

On the same viewport open `/monitor` and measure a row checkbox; it fills a
44×44 target around its 1rem glyph:

```js
const box = document.querySelector("#monitor-table .row-select").getBoundingClientRect();
[box.width, box.height]; // 44, 44
```

The shared ≤700px rule raises the page-scoped sub-11px labels; no element with
visible text may compute below 11px:

```js
[...document.querySelectorAll("main *")].filter((el) =>
  el.getClientRects().length &&
  [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) &&
  parseFloat(getComputedStyle(el).fontSize) < 11
).map((el) => el.className); // []
```

Open any home filter tray: `<html>` gains `sheet-open`, `html` and `body`
compute `overflow: hidden`, a touch drag behind the sheet does not scroll the
page, and `--sheet-scrollbar` holds the measured scrollbar gap. Close the tray
(or resize past 700px): the class and the property are gone and scrolling is
restored. On desktop the class never appears.

With a sheet open, its first child must be the injected close row (e.g. on
home «حجم المقالة»):

```js
const row = document.querySelector(".filter-menu > .filter-sheet-head");
const btn = row && row.querySelector(".filter-close");
[row && row.className, btn && btn.textContent, btn && btn.getAttribute("aria-label"),
 btn && btn.getBoundingClientRect().height]; // ["filter-sheet-head", "إغلاق", "إغلاق فلتر: حجم المقالة", ≥44]
```

Click it: the tray closes, focus lands on its `summary`, the row is removed,
and `html.sheet-open` plus `--sheet-scrollbar` clear. Open a nested subfilter
(«حسب القواعد» → «المجموعات») and click the parent's close row: the subfilter
collapses first, then the parent closes and focuses its `summary`. Reopen the
tray and resize past 700px: every tray closes and no `.filter-sheet-head`
remains. At ≥701px opening a tray must not add the row. On home the
page-level «إغلاق» still closes all trays; it sits outside the menus, so each
tray still carries its own injected row.

On `/monitor`, open «المستخدمون» (`#m-users`), choose «حسب القواعد» so the
nested «المجموعات» subfilter (`#m-groups`) appears, open it, and press Escape
with focus inside: the subfilter closes first and focus lands on its
`summary`; a second Escape closes the parent filter and focuses its `summary`.
A hidden subfilter (no layout box) is never the target.

At 360px the header keeps the brand mark, theme/language menus and the
scrollable stat strip (thin 4px WebKit scrollbar, inline-end fade, stat snap),
the tabs stay one horizontally scrollable 44px row, and
`scroll-padding-block-start` is `8rem`, so a skip-link landing clears the
sticky chrome.

## Deploy

Live at <https://quarry-documentation.toolforge.org>.

Every push to `main` runs `.github/workflows/deploy.yml`: tests, clippy, release
build, then the Toolforge components API. A missing `TOOLS_DEPLOY_TOKEN` skips
the deploy with a notice. The repository must stay public (anonymous clone).

`toolforge.yaml` defines the `web` component: `command: web`, port 8000,
`mount: all`, health `/healthz`, and `replicas: 2` so a deploy replaces one pod
while the other keeps serving. The build image contains `/workspace`, the
release binary at `target/release/kwwiki`, and `Procfile` (`web: …`). After the
first deployment, create the refresh job as above and run it once so the site
leaves the placeholder/empty state.

Verify:

```bash
curl -sS -o /dev/null -w '%{http_code}\n' https://quarry-documentation.toolforge.org/healthz
curl -sS https://quarry-documentation.toolforge.org/api/meta
curl -sS https://quarry-documentation.toolforge.org/api/status | jq '{stale, age_s, replica_lag_s, schema_version}'
curl -sS https://quarry-documentation.toolforge.org/api/home | head -c 200
curl -sS https://quarry-documentation.toolforge.org/api/home | jq '.hours | length'  # 48
curl -sS 'https://quarry-documentation.toolforge.org/api/home?range=3d' | jq '.range, .range_stats.key, .range_stats.totals'
gh run list --repo loka1/kwwiki --workflow deploy.yml --limit 3
gh repo view loka1/kwwiki --json description,repositoryTopics,licenseInfo
```

Release metadata is part of the deliverable: `LICENSE` carries GPL-3.0, and
`Cargo.toml` declares `license = "GPL-3.0-or-later"` with the description,
repository and homepage. The footer credits لوقا (developer), LokasBot (bot),
`@lokas7755` (X), the repository and «الترخيص: GPL-3.0». The GitHub
repository description is «تحليلات مساهمات مسابقة ويكيبيديا العربية الكبرى —
موقع Rust/axum للجنة التنظيم» with topics `analytics`, `arabic-wikipedia`,
`axum`, `rust`, `toolforge`, `wikipedia`, and license GPL-3.0.


The rollout is rolling: with `replicas: 2` one pod keeps serving while the
other is replaced. Measured on a forced rebuild: the single-replica setup had
about 67 s of 503 responses; with two replicas the rebuild showed about 4 s of
connection churn and no 503s. Still poll `/healthz` until it returns 200 after
the first rollout or any change to the component definition.

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| Footer says «بانتظار أول تحديث» | no snapshot row; run `refresh` on Toolforge and check `refresh_runs` |
| Footer shows «بيانات قديمة» | snapshot older than 15 min; check that the scheduled job still runs (`toolforge jobs list`, logs) |
| `/status` says «بانتظار أول تحديث» | no snapshot row; run `refresh` on Toolforge and check `refresh_runs` |
| `/status` says «بيانات قديمة» while the footer chip is absent | expected window difference: `/status` uses 300 s, the shell chip 15 min; check the job if the snapshot is over 5 min old |
| `/status` article count is one above the distinct ids in `article_refs` | `articles_total` counts creation events in `articles[]`, not page ids; a page with a second parent-less revision explains 603 vs 602 — expected, not a missing metadata row |
| saved article filters are missing | they live in `localStorage` for that browser/origin only; they are never auto-applied on load, and a new device starts empty |
| Header countdown sits at «جارٍ التحديث…» | refresh is overdue or has been failing; check `refresh_runs` and the job logs |
| `/api/home` returns empty users | no snapshot; or every participant query failed |
| «نشاط الساعة» is empty or all zero | no stored revisions in the trailing 48 hours; check that `refresh` is running and `/api/home` returns 48 `hours` buckets |
| `refresh` fails with “no replica credentials” | set `TOOL_REPLICA_USER`/`TOOL_REPLICA_PASSWORD` or run with `~/replica.my.cnf` |
| `refresh` times out | replicate: `SET max_statement_time` is 120s; check the job timeout (240s) and the replica load |
| 503 after deploy | with `replicas: 2` a rolling deploy should not produce 503s; if it does, both pods may be down or starting — check the deploy run, then `toolforge logs` for the pod |
| `/favicon.ico` returns the 404 page | expected: the favicon is an inline data URI and there is no asset route; normal page loads never request the file |
| `/robots.txt` still returns the Toolforge default | the app route ships with the web image, and the platform answers until the new pod is live; check the deploy run and retry after the rollout. The app's body starts with `User-agent: *` and ends with the `Sitemap:` line |
| `/sitemap.xml` has no `<lastmod>` | no live snapshot (`source` empty or `demo`), so the tag is omitted by design; run `refresh` on Toolforge and re-check |
| a public page is missing from `/sitemap.xml` | only `SITEMAP_PATHS` in `src/web/meta.rs` is listed; add the route and its entry together, then update the sitemap test that counts eight |
| `/sitemap.xml` URLs are wrong on localhost | expected: `SITE_ORIGIN` is a constant, so the sitemap always advertises the production origin |
| `POST` or another method returns the HTML 404 | expected: `method_not_allowed_fallback` uses the same page as an unknown path; only `/api/*` yields JSON, and `HEAD` always has an empty body |
| table/chart empty on mobile | the overview loads `/api/home` immediately, but the monitor table and stock charts load when their panel approaches the viewport; scroll the section into view |
| article metadata columns all `—` | metadata cache not filled yet (six-hour TTL, API failure) or an old DB before schema v3/v4; run `refresh` and check the log line |
| «تنزيل CSV» says «البيانات لم تُحمَّل بعد» | rows have not arrived from `/api/monitor`; wait for the table or press «تحديث» |
| monitor «الفترة» hides every row | the chosen window has a zero count for all loaded rows; snapshots older than the 72-hour/yesterday fields can lag by one refresh; «آخر 30 يومًا» reads `/api/home?range=1m` and shows nothing if that request fails; choose «الكل» or press «تحديث» |
| `/api/home?range=…` has no `range_stats` | the value was absent, blank, `today` or unknown (the default payload deliberately omits both fields); use one of the twelve documented keys |
| `/api/home?range=…` returns zero totals | the rows in that window have no stored revisions yet (common right after a refresh), or the SQLite range query failed and was logged; compare `/api/meta` and the refresh run |
| third «تحديد» click unchecks itself | comparison picks are capped at two; uncheck one user first — «قارن المحددين» appears only with exactly two picks |
| «استيراد العروض» rejects a file | version-4 exports and version-3 (migrated) are accepted; the tray alert names the failed check (invalid JSON, wrong structure, unsupported version, invalid view); re-export from a current page |
| Saved views or column toggles disappeared | they live in `localStorage` for that browser and origin; private windows, cleared site data or another device start empty — restore from an «تصدير العروض» file |
| «نسخ رابط التصفية» shows a text field | the Clipboard API needs a secure context; the readonly input is selected for manual copy and the status says so |
| «نسخ رابط المقارنة» is missing | JavaScript did not initialize, or the snapshot has no two usable sides (the action row is not rendered when `insufficient`); the button is deliberately hidden until the script can copy, so a no-JS page never shows a dead control |
| «نسخ رابط المقارنة» reveals a text field | the Clipboard API needs a secure context, or `writeText` rejected; the readonly input is selected for manual copy and the status says «انسخ الرابط يدويًا» |
| chart colors seem to follow the users after «تبديل الطرفين» | expected: side أ keeps `--c1` and side ب keeps `--c2`, so the two entities trade line colors; the «ب − أ» deltas also flip sign and the participant table mirrors its phrases |
| «تنزيل CSV» is disabled on `/users`, `/indices` or `/compare` | the disclosure table has no rows: the series is still loading, the selected period is empty, or the fetch failed; check the chart status and press `R` to retry |
| 404 on a known `/api/...` endpoint | old deployment; merge and wait for the build. An unknown `/api/*` path is a deliberate JSON 404 (`{"error":"not_found"}`), not a broken deploy |
| `address already in use` | another server; change `PORT`/`BIND` |
| page does not reload on edit | run `./scripts/dev.sh`; plain `cargo run` does not rebuild |

## Known limits

- Deleted revisions are not removed from SQLite; the competition window is short
  and this does not affect the aggregate ranking materially.
- Article metadata (refs, langlinks, images, categories, infobox) is cached for
  six hours; an article edited after that can show a stale value until the next
  refresh.
- The snapshot version is revalidated at most once per second, so a page or
  `/api/meta` can render the previous snapshot version for up to one second
  after a refresh; the next snapshot read reloads it. This bounds SQLite reads
  without changing the five-minute data cadence.
- `/articles.csv` is capped at 10,000 rows per download. Only the matching
  article table's filters/sorts decide which rows are included; narrow the
  filters to export a larger set.
- The stock and compare CSV files are client-side exports of the bars already
  loaded in the page (each side at most the 96-bucket `/api/series` response;
  compare exports the union of both sides, so up to 192 rows), not a
  server-side full-history export. They use the disclosure tables' values and
  raw number formatting; indicator overlays are not included. Filename
  transliteration is lossy for Arabic symbols (unmapped letters are dropped),
  but the download itself is unaffected.
- «نشاط الساعة» always covers the trailing 48 hours ending at request time, so
  it shifts continuously and the newest bucket is the current partial UTC hour.
  The query is capped at 168 hours server-side even if a caller asks for more;
  it reads stored revisions, so it inherits the replica's lag.
- `?range=` windows are computed from stored `revisions` at request time (the
  monitor's fixed counters excepted, which come from the snapshot). Both ends
  are inclusive, `yesterday` is a UTC calendar day, and `all` begins at
  `MIN(ts)`, so an empty store gives an empty `now…now` window. The web
  process needs its SQLite file for any range request; a query failure is
  logged and returns empty/zero statistics rather than an error page.
- Monitor saved views and the «الأعمدة» column toggles are browser-local
  (`localStorage`), not server state, so they do not follow an organizer across
  devices or browsers. Move them with «تصدير العروض»/«استيراد العروض»; the
  import accepts version-4 files and migrates version 3, and the export carries
  no default-view marker (the default is chosen per browser). The «الفترة»
  choice is part of a saved view and of a version-4 export. The «تحديد» comparison picks are
  not stored anywhere (no `localStorage`, view or export): they last for the
  current page, survive sorting/«تحديث», and are cleared by a preset, a
  user-scope change or applying a saved view. Because they are keyed by user
  name, filtering a picked row out of the table (with anything other than a
  scope change) leaves it selected and still counted.
- `/compare` needs a positive first close on both sides for percent mode. When
  a series starts at zero (common for cumulative indices and new users), the
  page shows absolute values and says so; compare deltas in that mode are raw
  values, not percentage points.
- Metadata list counts are capped at the API `max` limit because continuation
  is not followed; treat link/image/category counts as lower bounds.
- A page the API reports as deleted is tombstoned by page id and not refetched
  for seven days, then retried once (success clears the tombstone; still
  missing restamps it). If it is recreated with the same title it normally gets
  a new page id, which is fetched and cached normally.
- `/api/meta`'s `stale` is computed from server time and `generated_at`
  (15-minute window); the client countdown ticks against the browser clock, so
  a skewed client can show an offset countdown without affecting the chip.
- Article saved filters (`kwwiki.articles.filters.v1`) live in `localStorage`
  for that browser and origin, not on the server. A saved entry is only a
  stored query string: it is listed as a link and never auto-applied on load,
  and clearing site data or switching devices starts empty.
- `/status` computes `stale` and `age_s` from server time; the page then
  recomputes the displayed age from the browser clock. Its 300 s window is
  deliberately stricter than the shell's 15-minute chip, so the two surfaces
  can disagree without either being wrong.
- The «المقالات» card and `articles_total` count creation events
  (`rev_parent_id = 0`), not distinct page ids; `article_refs` keeps one row per
  page id, so a page with a second parent-less revision makes the article count
  exceed the refs count (the observed 603 vs 602).
- The replica can lag the live wiki by seconds to minutes; the footer timestamp
  is the snapshot time, not the wiki's current time.
- Binds `0.0.0.0:$PORT` by default for the Toolforge proxy; use
  `BIND=127.0.0.1:$PORT` for loopback-only local runs.
- `/sitemap.xml` is not a per-page freshness signal: all eight URLs share the
  snapshot `generated_at` as `lastmod`, the tag disappears without a live
  snapshot, and there is no `changefreq`, `priority`, sitemap index, `hreflang`
  or per-article URL (articles link out to arwiki).
- Robots has one `User-agent: *` group and no per-bot rule: `Allow: /` covers
  the eight documents, while `Disallow:` covers only `/api/`, `/articles.csv`
  and `/healthz` (worst case, a crawler that ignores robots can still fetch
  them). Every sitemap URL is absolute against the fixed `SITE_ORIGIN`, so a
  local or custom-host deployment still advertises the production origin.

### Known operational limits (read-only audit)

The limits below come from a read-only check of the live Toolforge deployment;
the only change made afterwards is the daily backup job added on 2026-12-13.

- **Backups are daily, not continuous.** `kwwiki-backup` runs at 03:10 UTC with
  seven-archive retention and verified copies under
  `$TOOL_DATA_DIR/kwwiki/backups/`. Up to 24 hours of writes can be lost between
  runs; the five-minute refresh rewrites the live file in place from the replica
  and Action API, and `article_refs` refills lazily (six-hour TTL, 24-hour
  orphan sweep), so losing the live file costs a reconstruction, not analytics
  history: the SQLite store is derived data, not a system of record. See
  *Backup and restore* for `kwwiki backup` and the `sqlite3`-based
  `scripts/backup.sh` (local convenience only).
- **Thin failure evidence.** The platform retains about an hour of job logs and
  one retained Job. A failure older than that leaves only its `refresh_runs`
  row (`started_at`, `status`, `detail`), so the log line explaining an
  `error` status may already be gone.
- **Freshness is not ingestion lag.** `generated_at` is the refresh run's
  start and advances with the run even when the replica returns rows only up to
  a few minutes earlier. A fresh footer or `/api/meta` therefore proves the job
  ran, not that the newest stored revision is current. `/status` and
  `/api/status` close that gap with `latest_revision_at` (`MAX(ts)` in
  `revisions`) and `replica_lag_s = max(0, generated_at - latest_revision_at)`,
  rendered as «متزامن» up to two minutes, «متأخر N دقيقة» under an hour,
  «متأخر N ساعة وM دقيقة» under a day (zero minutes dropped) and
  «متأخر N يوم وM ساعة» beyond (zero hours dropped); without a revision row
  both are `null` and the card shows `—`.
- **Free pages; a bounded run log.** Each snapshot rewrite leaves free pages in
  the file (`PRAGMA freelist_count` above zero). `refresh_runs` gains a row every
  five minutes, but the insert prunes rows whose `started_at` is more than 30
  days old in the same transaction, so the table holds at most ~30 days of runs
  (about 8.6k rows) and its growth is bounded rather than monotonic. The status
  surface only reads the latest row, so pruning changes no reported status.
  Free pages remain the one unbounded file-level effect.

The audit used only read-only commands:

```bash
# Scheduled jobs (refresh + daily backup).
kubectl get cronjobs

# What survived of the failure history (older Jobs/logs are already gone).
sqlite3 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3" \
  'select started_at,status,substr(detail,1,120) from refresh_runs order by id desc limit 20;'

# Lag and growth, integrity, and the journal left on disk.
sqlite3 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3" \
  'pragma quick_check; pragma freelist_count;
   select strftime("%Y-%m-%dT%H:%M:%SZ", max(ts), "unixepoch") from revisions;'
sqlite3 "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3" 'pragma journal_mode;'  # truncate
ls -l "$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3"*                          # no stale journal file alongside
```
