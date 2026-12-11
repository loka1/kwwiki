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

`cargo-watch` watches `src/`, `templates/`, `static/`, `data/`, `Cargo.toml`, and `rust-toolchain`, rebuilds with `cargo run`, and restarts on every change. The open page polls `/__dev/version` (debug builds only) and reloads itself when the process restarts, so template and CSS edits appear without a manual refresh.

- Requires `cargo-watch` on `PATH`.
- Editing `data/home.json` triggers a rebuild (`--watch data`) and the page refresh; SQLite files under `data/` are excluded (`--ignore 'data/*.db*'`), so opening the database does not restart the loop; the JSON is embedded with `include_str!` and parsed at startup, so malformed JSON stops the server at boot with the file path and serde's line/column.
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

## Data connections

SQLite and the arwiki Action API client are initialized at startup; no page reads them yet.

- **SQLite** opens `DB_PATH` (locally `data/kwwiki.db`; on Toolforge `$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3`) with `journal_mode=TRUNCATE`, `synchronous=FULL`, `busy_timeout=5000`, and `foreign_keys=ON` for NFS safety. It creates the `meta` table and stores `schema_version=1`. Startup retries five times, then fails; `/healthz` never touches the database.
- **arwiki** builds a `reqwest` client with a descriptive User-Agent and 10s connect / 15s request timeouts. Set `ARWIKI_PROBE=1` to log one `siteinfo` round trip at boot:

```bash
ARWIKI_PROBE=1 RUST_LOG=info cargo run
# INFO kwwiki: arwiki connected site=ويكيبيديا generator=MediaWiki ...
```

- Both live in `AppState` (`web::AppState`) so future pages can use them without changing the router signature.
- Persistence proof on Toolforge: insert a unique sentinel, redeploy, read it back. `schema_version=1` is recreated on a fresh database, so it proves nothing:

```bash
# as the tool, against $TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3
python3 -c "import sqlite3; c=sqlite3.connect('/data/project/quarry-documentation/kwwiki/kwwiki.sqlite3'); c.execute(\"INSERT OR REPLACE INTO meta(key,value) VALUES('persistence_probe','probe-20261211T093950Z')\"); c.commit()"
become quarry-documentation toolforge deploy create --force-run --description "persistence check"
# then read meta.persistence_probe back and compare the exact value
```

The deployed process logs `sqlite ready path=/data/project/quarry-documentation/kwwiki/kwwiki.sqlite3`, which is the actual path it opened.

`toolforge.yaml` uses `mount: all`; the build service defaults to `mount: none`, and the container home is not the tool data dir.

## Deploy (Toolforge)

Live at <https://quarry-documentation.toolforge.org> (same tool account as the retired arwikistar deployment).

Every push to `main` runs `.github/workflows/deploy.yml`: tests, clippy, release build, then a POST to the Toolforge components API. A missing `TOOLS_DEPLOY_TOKEN` secret skips the deploy step with a notice; the build still gates bad code.

Prerequisite: the GitHub repository must be **public** — the build service clones `build.repository` without credentials and reads `source_url` anonymously.

One-time setup (the build service needs a published component config and a deploy token):

```bash
ssh -i ~/.ssh/lokasBot_id -o IdentitiesOnly=yes lokas7755@login.toolforge.org
become quarry-documentation toolforge webservice stop || true     # only one component may publish
become quarry-documentation toolforge config create < <(curl -fsSL https://raw.githubusercontent.com/loka1/kwwiki/main/toolforge.yaml)
become quarry-documentation toolforge config show                  # component web, port 8000, /healthz
become quarry-documentation toolforge deploy create --description "kwwiki static dashboard"
become quarry-documentation toolforge deploy show                  # wait for successful
become quarry-documentation toolforge deploy token create          # copy the uuid
```

```bash
gh secret set TOOLS_DEPLOY_TOKEN --repo loka1/kwwiki --body '<uuid>'
gh workflow run deploy.yml --repo loka1/kwwiki                     # prove the CI path
```

After a merge, confirm the deployed build and the health check:

```bash
curl -sS -o /dev/null -w '%{http_code}\n' https://quarry-documentation.toolforge.org/healthz   # 200
gh run list --repo loka1/kwwiki --workflow deploy.yml --limit 3
```

The Rust buildpack copies only executables and does not run from the repo, so every asset must stay embedded: Askama templates at compile time, `static/app.css` via `include_str!`, and `data/home.json` via `include_str!`. `rust-toolchain` is a plain `stable` file (the buildpack `cat`s it; TOML breaks it).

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
| HTML rendered without styles | each page template must receive `include_str!("../static/app.css")`; check the `css` field |
| `404` on any path other than `/`, `/monitor`, `/articles`, `/users`, `/indices`, or `/healthz` | expected outside debug; debug builds also serve `/__dev/version` |
| page does not refresh after an edit | run through `./scripts/dev.sh`; a plain `cargo run` does not rebuild. Check `cargo-watch` is installed and the browser console shows the `/__dev/version` poll |
| `probe.sh` prints zeros | wrong username, outside the window, or the API returned an error; inspect the raw response by adding `set -x` |

## Known limitations

- Static demo data; SQLite and arwiki connections exist but are not read by pages yet.
- Binds `0.0.0.0:$PORT` by default for the Toolforge proxy; set `BIND=127.0.0.1:$PORT` for loopback-only local runs.
- Deployed to Toolforge by `.github/workflows/deploy.yml` (see Deploy above); the build service needs the GitHub repository to stay public.
