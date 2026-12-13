#!/usr/bin/env bash
# Consistent online SQLite backup for kwwiki, with verification and retention.
#
#   bash scripts/backup.sh [db-path] [dest-dir]
#
# Defaults: db-path = $KW_DB, else $DB_PATH, else data/kwwiki.db
#           dest-dir = backups/
# Keeps the newest 7 archives. Never modifies the source database and never
# overwrites an existing archive. Scheduling is opt-in; nothing runs this.
set -euo pipefail

KEEP=7
PROG="${0##*/}"

usage() {
  cat >&2 <<EOF
usage: $PROG [db-path] [dest-dir]
  db-path   defaults to \$KW_DB, else \$DB_PATH, else data/kwwiki.db
  dest-dir  defaults to backups/
EOF
}

die() {
  printf '%s: %s\n' "$PROG" "$*" >&2
  exit 1
}

if (($# > 2)); then
  usage
  exit 2
fi

DB="${1:-${KW_DB:-${DB_PATH:-data/kwwiki.db}}}"
DEST="${2:-backups/}"

command -v sqlite3 >/dev/null 2>&1 || die "sqlite3 is required but not on PATH"
[[ -n "$DB" ]] || die "empty database path"
[[ -f "$DB" ]] || die "database not found: $DB"
[[ -r "$DB" ]] || die "database not readable: $DB"

mkdir -p -- "$DEST" || die "cannot create destination directory: $DEST"
[[ -d "$DEST" && -w "$DEST" ]] || die "destination is not a writable directory: $DEST"

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
DEST="${DEST%/}"
FINAL="$DEST/kwwiki-$STAMP.sqlite3"
if [[ -e "$FINAL" ]]; then
  die "refusing to overwrite existing archive: $FINAL"
fi

# Temp file lives beside the final name so the rename stays on one filesystem.
TMP="$(mktemp "$DEST/.kwwiki-$STAMP.XXXXXX.tmp")" || die "cannot create temp file in $DEST"
cleanup() { rm -f -- "$TMP"; }
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# SQLite string literal quoting for the shell's dot-command parser: ' -> ''.
sql_literal() { printf "'%s'" "${1//\'/\'\'}"; }
TMP_SQL="$(sql_literal "$TMP")"

# `.backup` uses the online backup API: a consistent snapshot even while the
# refresh job writes, and it needs no assumptions about journal mode.
sqlite3 "$DB" ".backup $TMP_SQL" || die "sqlite3 .backup failed for $DB"

for pragma in integrity_check quick_check; do
  result="$(sqlite3 "$TMP" "PRAGMA $pragma;")" \
    || die "$pragma failed on the archive of $DB"
  [[ "$result" == "ok" ]] || die "$pragma reported '$result' on the archive of $DB"
done

# `-n` refuses to replace an archive created by a concurrent run.
mv -n -- "$TMP" "$FINAL"
if [[ -e "$TMP" ]]; then
  die "refusing to overwrite existing archive: $FINAL"
fi

# Filenames sort chronologically (UTC, fixed width), so name order is age order.
mapfile -t archives < <(
  find "$DEST" -maxdepth 1 -type f -name 'kwwiki-*.sqlite3' -printf '%f\n' | sort -r
)
for ((i = KEEP; i < ${#archives[@]}; i++)); do
  rm -f -- "$DEST/${archives[i]}"
done

printf '%s\n' "$FINAL"
