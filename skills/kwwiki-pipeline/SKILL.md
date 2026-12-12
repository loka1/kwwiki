---
name: kwwiki-pipeline
description: Operate and debug kwwiki's five-minute data pipeline: refresh job, SQLite schema, snapshot cache, lazy JSON endpoints, and Toolforge cron/deploy checks. Use when data is stale/empty, refresh fails, or the cron job must be installed or verified.
---

# kwwiki pipeline

## Flow

`toolforge jobs run kwwiki-refresh --image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest --schedule '*/5 * * * *' --command '/workspace/target/release/kwwiki refresh' --mount all`

1. Action API participant list + account metadata.
2. Replica `arwiki_p` revision rows for those participants (namespace 0, window).
3. Upsert into SQLite (`revisions`), fetch missing/stale article refs.
4. Build one snapshot in `src/model/` (`build_snapshot`), write `snapshot`
   (version + JSON). It carries per-user rolling windows (including
   `edits_month`) and the seven-day `daily_top` leaderboard, both serde-defaulted
   for older payloads.
5. Web handlers read `SnapshotCache`; `/api/*` reads snapshot/revisions. The
   cache revalidates `snapshot.version` at most once per second (memory-only
   inside that window) and reloads a changed snapshot in the request that sees
   it, so a refresh can trail by up to 1 s. `/api/series` computes in
   `spawn_blocking` and reuses a 60 s / 32-entry
   cache keyed by db identity + snapshot version + mode/symbol/interval/metric,
   so a refresh invalidates it.

No snapshot? Pages show placeholders («—») and empty states; nothing is faked.
A corrupt payload or a failed version read keeps the last good snapshot at
runtime (retried once per one-second window); only a deleted `snapshot` row
produces the empty placeholder.

## Diagnose

```bash
python3 - <<'PY'
import sqlite3
c=sqlite3.connect("data/kwwiki.db")
print(c.execute("select started_at,status,detail from refresh_runs order by id desc limit 3").fetchall())
print(c.execute("select count(*) from revisions").fetchone())
print(c.execute("select version,generated_at,source from snapshot").fetchone())
PY

curl -sS localhost:8000/healthz
curl -sS localhost:8000/api/home | head -c 300
become <tool> toolforge jobs list
become <tool> toolforge jobs logs kwwiki-refresh
```

| Symptom | Check |
|---|---|
| placeholder values | no snapshot row; run refresh once |
| refresh fails | credentials (`TOOL_REPLICA_*`/`~replica.my.cnf`), replica host/DNS, 120 s SQL timeout |
| stale footer | job not scheduled / failing; `refresh_runs.status` |
| `/api/*` 404 | deployment predates the route |
| 503 after deploy | pod rollout gap; wait and re-check `/healthz` |

## Rules

- One writer: only `refresh`; web reads.
- Keep `journal_mode=TRUNCATE`, `synchronous=FULL`, `busy_timeout=5000` (NFS).
- Schema bump = update `SCHEMA_VERSION`, migration, docs.
- Fetch refs only when missing/older than 6 h; keep the old cache on API error.
- A failed refresh must not clear the snapshot; a failed cache reload must not
  replace the last good snapshot with empty data.

## Verify after deploy

```bash
curl -sS -o /dev/null -w '%{http_code}\n' https://quarry-documentation.toolforge.org/healthz
curl -sS https://quarry-documentation.toolforge.org/api/home | head -c 200
ssh -i ~/.ssh/lokasBot_id lokas7755@login.toolforge.org \
  'become quarry-documentation toolforge jobs list'
```

Open `/` in a browser: header numbers, heatmap, rankings, `/monitor` rows,
`/users` candles, and `/articles` rows must all match the snapshot timestamp in
the footer. Check 360 px width for horizontal overflow.
