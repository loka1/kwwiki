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

## Live development

```bash
./scripts/dev.sh
```

`cargo-watch` watches `src/`, `templates/`, `static/`, `Cargo.toml`, and `rust-toolchain.toml`, rebuilds with `cargo run`, and restarts on every change. The open page polls `/__dev/version` (debug builds only) and reloads itself when the process restarts, so template and CSS edits appear without a manual refresh.

- Requires `cargo-watch` on `PATH`.
- Editing `data/home.json` triggers a rebuild (`--watch data`) and the page refresh; the JSON is embedded with `include_str!` and parsed at startup, so malformed JSON stops the server at boot with the file path and serde's line/column.
- While a rebuild fails, the server is down; the page reloads as soon as a new build starts successfully.
- Release builds (`cargo run --release`) have no `/__dev/version` route and no reload script.
- The overview heatmap loads ApexCharts 4 from jsDelivr; the user/index pages load Lightweight Charts 4.2 from jsDelivr. Without network each shows `تعذّر تحميل مكتبة الرسم البياني.` in its chart box.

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
| `404` on any path other than `/`, `/monitor`, `/articles`, `/users`, or `/indices` | expected outside debug; debug builds also serve `/__dev/version` |
| page does not refresh after an edit | run through `./scripts/dev.sh`; a plain `cargo run` does not rebuild. Check `cargo-watch` is installed and the browser console shows the `/__dev/version` poll |
| `probe.sh` prints zeros | wrong username, outside the window, or the API returned an error; inspect the raw response by adding `set -x` |

## Known limitations

- Single route, no persistence, no authentication.
- Bind defaults to loopback; exposing the port requires `BIND=0.0.0.0:...` and an external access control layer.
- No deployment configuration in this repository yet.
