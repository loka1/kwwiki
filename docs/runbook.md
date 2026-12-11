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

The web process opens SQLite but never connects to MySQL or the wiki. With no
snapshot row it renders placeholder values («—») and empty states; nothing is
invented. The lazy sections report that no data is available yet.

## Header status and `/api/meta`

Every page server-renders the countdown and footer line from the snapshot; the
shell then keeps them current. `/api/meta` returns `generated_at`, `source`,
`participants_total`, `articles_total` and `stale`. The script ticks the
countdown every second (anchor `generated_at + 300 s`), polls `/api/meta` every
60 s, and retries after 10 s while a snapshot exists. A snapshot absent or older
than 15 minutes (three missed refreshes) is `stale` and the footer shows the
«بيانات قديمة» chip; the header shows «جارٍ التحديث…» once the countdown
expires and «بانتظار أول تحديث» before the first snapshot.

```bash
curl -sS https://quarry-documentation.toolforge.org/api/meta
# {"generated_at":…,"source":"replica+api","participants_total":…,
#  "articles_total":…,"stale":false}
```

## Refresh the data

`refresh` is the heavy command that cron runs every five minutes:

```bash
# local SQLite path is data/kwwiki.db, but a local machine cannot reach the
# replica; run this on Toolforge (or the bastion with replica.my.cnf).
cargo run -- refresh
```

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

### Article metadata and the schema

The same refresh step fills `article_refs` for creations whose row is missing
or older than six hours (`REFS_MAX_AGE_S`). Each ≤50-title batch asks
`prop=revisions|langlinks|images|categories` with `lllimit/imlimit/cllimit=max`
and `rvslots=main`, then stores the `<ref` count, infobox flag and the three
list counts (all nullable). A failed batch keeps the previous cached values and
does not fail the run.

These columns arrived in schema version 3. Opening the DB (`web` or `refresh`)
checks `PRAGMA table_info(article_refs)` and adds any missing nullable column
with `ALTER TABLE … ADD COLUMN`, then stamps `schema_version=3`; the migration
is idempotent, needs no manual command, and old rows simply read `NULL` until
the next metadata refresh fills them. Because list continuation is not
followed, counts are capped at the API list limit (`max`); this is a documented
lower bound, not an exact total for link/image/category-heavy articles.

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

## Pages and lazy endpoints

- `/` — header/today/indices are server-rendered from the snapshot; progress,
  the today-vs-yesterday table, needs-attention, heatmap (with its inline
  filter tray), pulse, participation, rankings, daily chart, quality and recent
  articles fetch `/api/home` when they approach the viewport. The tray's
  search, minimum today's edits, change threshold, scope/size/metric/color and
  wiki-group filters repaint client-side without a refetch.
- `/monitor` — filters and table markup are static; rows arrive from
  `/api/monitor` when the table is near the viewport. «الأعمدة» hides the
  edits/articles/gaps/summary groups (persisted in `localStorage`), «تنزيل CSV»
  writes the filtered rows with only visible groups, «تحديث» refetches, and the
  three presets set common filters.
- `/users`, `/indices` — sidebar is server-rendered; `/api/series` is fetched
  for the selected user/index at the 5-minute default interval (1m–1M tabs).
- `/articles` — server-rendered snapshot rows; `per_page=25|50|100|200`
  (default 100, `articles::PAGE_SIZE`). Filters: `q` (title/creator substring),
  `creator`, `min_bytes`, `min_refs`, `min_images`, `min_categories`, the
  `has_langlinks`/`has_infobox`/`has_refs` flags (`1`), `dir=asc|desc`, and
  `sort=created|title|bytes|edits|refs|langlinks|images|categories`; unknown
  sort falls back to creation date, newest first. Filtering and sorting run
  before pagination, `?page=` is clamped to the filtered result set, and
  pager/jump links preserve the active filters (including flags and
  `per_page`). Metadata columns show `—` until the six-hour cache fills;
  metadata filters and sorts treat `—` as unknown (`min_refs`/`min_images`/
  `min_categories` never match, metadata sorts keep it last).
- `/api/meta`, `/api/home`, `/api/monitor`, `/api/series`, `/api/user` — JSON
  only; read SQLite; no wiki calls. `/api/meta` is polled by the shell.
- `/healthz` — plain `ok`; never touches the database.

## Live development

```bash
./scripts/dev.sh
```

`cargo-watch` watches `src/`, `templates/`, `static/`, `data/`, `Cargo.toml`, and
`rust-toolchain`; debug builds poll `/__dev/version` and reload. Notes:

- Editing `data/home.json` only changes labels/placeholder values; the live snapshot comes from SQLite.
- SQLite files under `data/` are ignored by the watcher (`--ignore 'data/*.db*'`).
- The overview uses ApexCharts 4 and the stock pages Lightweight Charts 4.2 from
  jsDelivr; without network the chart box shows its fallback text.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same three on every push/PR to `main`. The deploy workflow additionally
builds release.

## Deploy

Live at <https://quarry-documentation.toolforge.org>.

Every push to `main` runs `.github/workflows/deploy.yml`: tests, clippy, release
build, then the Toolforge components API. A missing `TOOLS_DEPLOY_TOKEN` skips
the deploy with a notice. The repository must stay public (anonymous clone).

`toolforge.yaml` defines the `web` component: `command: web`, port 8000,
`mount: all`, health `/healthz`. The build image contains `/workspace`, the
release binary at `target/release/kwwiki`, and `Procfile` (`web: …`). After the
first deployment, create the refresh job as above and run it once so the site
leaves the placeholder/empty state.

Verify:

```bash
curl -sS -o /dev/null -w '%{http_code}\n' https://quarry-documentation.toolforge.org/healthz
curl -sS https://quarry-documentation.toolforge.org/api/meta
curl -sS https://quarry-documentation.toolforge.org/api/home | head -c 200
gh run list --repo loka1/kwwiki --workflow deploy.yml --limit 3
```

The rollout has a short 503 window while the new pod starts; poll `/healthz`
until it returns 200.

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| Footer says «بانتظار أول تحديث» | no snapshot row; run `refresh` on Toolforge and check `refresh_runs` |
| Footer shows «بيانات قديمة» | snapshot older than 15 min; check that the scheduled job still runs (`toolforge jobs list`, logs) |
| Header countdown sits at «جارٍ التحديث…» | refresh is overdue or has been failing; check `refresh_runs` and the job logs |
| `/api/home` returns empty users | no snapshot; or every participant query failed |
| `refresh` fails with “no replica credentials” | set `TOOL_REPLICA_USER`/`TOOL_REPLICA_PASSWORD` or run with `~/replica.my.cnf` |
| `refresh` times out | replicate: `SET max_statement_time` is 120s; check the job timeout (240s) and the replica load |
| 503 after deploy | rollout gap; wait for the pod, then check `kubectl logs`/job logs |
| table/chart empty on mobile | scroll the section into view; sections load lazily |
| article metadata columns all `—` | metadata cache not filled yet (six-hour TTL, API failure) or an old DB before schema v3; run `refresh` and check the log line |
| «تنزيل CSV» says «البيانات لم تُحمَّل بعد» | rows have not arrived from `/api/monitor`; wait for the table or press «تحديث» |
| 404 on `/api/...` | old deployment; merge and wait for the build |
| `address already in use` | another server; change `PORT`/`BIND` |
| page does not reload on edit | run `./scripts/dev.sh`; plain `cargo run` does not rebuild |

## Known limits

- Deleted revisions are not removed from SQLite; the competition window is short
  and this does not affect the aggregate ranking materially.
- Article metadata (refs, langlinks, images, categories, infobox) is cached for
  six hours; an article edited after that can show a stale value until the next
  refresh.
- Metadata list counts are capped at the API `max` limit because continuation
  is not followed; treat link/image/category counts as lower bounds.
- `stale` is computed from server time and `generated_at` (15-minute window);
  the client countdown ticks against the browser clock, so a skewed client can
  show an offset countdown without affecting the chip.
- The replica can lag the live wiki by seconds to minutes; the footer timestamp
  is the snapshot time, not the wiki's current time.
- Binds `0.0.0.0:$PORT` by default for the Toolforge proxy; use
  `BIND=127.0.0.1:$PORT` for loopback-only local runs.
