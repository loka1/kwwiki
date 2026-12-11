# Runbook

## Run

```bash
cargo run
# http://127.0.0.1:8000
```

Custom address:

```bash
BIND=0.0.0.0:8080 cargo run
# or
PORT=8080 cargo run
```

`PORT` is ignored when `BIND` is set. Stop with Ctrl-C (the server shuts down gracefully).

Logging: `RUST_LOG=debug cargo run`.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same three commands on every push and pull request to `main`.

## Query probe

```bash
bash scripts/probe.sh 'Mr. Ibrahem'
# revisions=... added_bytes=... max_sizediff=... tags=wikieditor,visualeditor
```

Override the window:

```bash
START=2026-12-10T00:00:00Z END=2026-12-11T00:00:00Z bash scripts/probe.sh 'Mr. Ibrahem'
```

The script reads the first page of `usercontribs` (≤500 revisions). For a full fetch, follow the `continue` object as described in [`queries.md`](queries.md).

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `address already in use` | another instance is running; change `PORT` |
| HTML rendered without styles | `HomeTemplate` must pass `include_str!("../static/app.css")`; check the `css` field |
| `404` on any path other than `/` | expected: the scaffold has exactly one route |
| `probe.sh` prints zeros | wrong username, outside the window, or the API returned an error; inspect the raw response by adding `set -x` |

## Known limitations

- Single route, no persistence, no authentication.
- Bind defaults to loopback; exposing the port requires `BIND=0.0.0.0:...` and an external access control layer.
- No deployment configuration in this repository yet.
