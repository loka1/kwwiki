#!/usr/bin/env bash
set -euo pipefail

USER_NAME="${1:-}"
if [[ -z "$USER_NAME" ]]; then
  echo "usage: $0 <username>" >&2
  exit 2
fi

START="${START:-2026-12-10T00:00:00Z}"
END="${END:-2027-01-30T23:59:59Z}"
API="https://ar.wikipedia.org/w/api.php"
UA='kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)'

json="$(curl -sS -G "$API" \
  -A "$UA" \
  --data-urlencode 'action=query' \
  --data-urlencode 'list=usercontribs' \
  --data-urlencode "ucuser=$USER_NAME" \
  --data-urlencode 'ucnamespace=0' \
  --data-urlencode 'ucprop=ids|title|timestamp|comment|size|sizediff|tags|flags' \
  --data-urlencode 'ucdir=newer' \
  --data-urlencode "ucstart=$START" \
  --data-urlencode "ucend=$END" \
  --data-urlencode 'uclimit=500' \
  --data-urlencode 'maxlag=5' \
  --data-urlencode 'format=json' \
  --data-urlencode 'formatversion=2')"

jq -r '
  (.query.usercontribs // []) as $c
  | ($c | map((.sizediff // 0) | if . > 0 then . else 0 end) | add // 0) as $added
  | ($c | map(.sizediff // 0) | max // 0) as $max
  | ($c | map(.tags[]?) | unique | join(",")) as $tags
  | "revisions=\($c | length) added_bytes=\($added) max_sizediff=\($max) tags=\($tags)"
' <<<"$json"
