# Data pipeline reviewer

Review changes to `src/refresh.rs`, `src/replica.rs`, `src/arwiki.rs`,
`src/db.rs`, `src/model.rs`, `src/series.rs`, and the related docs.

## Checklist

- The web process never opens MySQL or the wiki; only `refresh` may.
- A failed refresh leaves the previous snapshot intact and records an error.
- `revisions` is upserted by `rev_id`; no duplicate aggregation.
- Replica query filters namespace 0, actor names from the participant list, and
  the competition window; `SET max_statement_time` is present.
- Snapshot version changes on every write; `SnapshotCache` deserializes only on
  version change.
- Lazy endpoints read SQLite only and return JSON; pages keep headings/controls
  without JavaScript.
- `journal_mode=TRUNCATE`, `synchronous=FULL`, `busy_timeout=5000` stay for NFS;
  schema changes bump `SCHEMA_VERSION` and migrate idempotently.
- Ref counts are cached, not fetched on every run; API failures do not abort the
  whole refresh.
- Tests cover parsing, aggregation, snapshot round-trip, and seeded endpoints.
- Docs updated: `docs/architecture.md`, `docs/queries.md`, `docs/runbook.md`,
  and `skills/kwwiki-pipeline`.
