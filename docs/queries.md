# MediaWiki Action API queries

All queries target `https://ar.wikipedia.org/w/api.php`. This file is the canonical parameter contract: future ingestion code must match it.

## Common rules

- Always send `format=json` and `formatversion=2`.
- Send a descriptive `User-Agent`: the server client sends `kwwiki/<version> (https://github.com/loka1/kwwiki)`; `scripts/probe.sh` uses `kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)`.
- Send `maxlag=5`; if the response contains `"maxlag"`, wait and retry.
- Keep at least 150 ms between requests; a single ingest run is sequential.
- Follow the `continue` object exactly (`continue`, plus query-specific keys such as `uccontinue`/`rccontinue`) until it is absent. `uclimit`/`rclimit` cap each page at 500 for users.
- Treat `"error"` responses as failures; do not silently drop a participant.
- Batch `titles`/`ususers` up to 50 per request.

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

## 5. Article wikitext (batch up to 50 titles)

```text
action=query
prop=revisions
rvprop=content|timestamp|user
rvslots=main
titles=<title1>|<title2>|...
formatversion=2
```

Read `query.pages[].revisions[0].slots.main.content`. `missing` pages must be skipped, not treated as empty text.

## Failure handling

- HTTP 429/503 or `maxlag`: back off (start at 1 s, double, cap at 30 s), retry the same request.
- Network timeout: one retry per request, then mark the participant incomplete and continue; record the failure in the run log.
- Never write partial participant rows silently: a participant's revisions are replaced only after a fully successful window fetch.
