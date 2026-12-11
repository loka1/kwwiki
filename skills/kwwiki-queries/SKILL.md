---
name: kwwiki-queries
description: Query the MediaWiki Action API for competition participants, contributions, creations, and wikitext with correct window bounds and politeness limits. Use when adding ingestion or debugging probe output.
---

# kwwiki API queries

`docs/queries.md` is the canonical parameter contract. Read it before changing any query.

## Politeness

- `format=json&formatversion=2` on every call.
- `User-Agent: kwwiki/0.1 (competition analysis; contact: lokashafeek7755@gmail.com)`.
- `maxlag=5`; on `maxlag` or HTTP 429/503, back off from 1 s, doubling to 30 s.
- ≥150 ms between requests; batch titles/usernames up to 50.
- Follow `continue` (`uccontinue`, `rccontinue`, …) to completion.

## Window

```text
START = 2026-12-10T00:00:00Z
END   = 2027-01-30T23:59:59Z
```

With `ucdir=newer` / `rcdir=newer`, the `start` parameter is the **older** bound; results are ascending.

## Recipes

| Need | API |
|---|---|
| Participant rows | `action=parse&prop=wikitext` on `ويكيبيديا:مسابقة ويكيبيديا العربية الكبرى/المشاركون` |
| Account metadata | `list=users&usprop=editcount\|registration\|groups` |
| Contributions | `list=usercontribs&ucprop=ids\|title\|timestamp\|comment\|size\|sizediff\|tags\|flags` |
| Creations | `list=recentchanges&rctype=new&rcprop=ids\|title\|timestamp\|sizes\|tags\|comment` |
| Article text | `prop=revisions&rvprop=content&rvslots=main` |

## Probe

```bash
bash scripts/probe.sh 'Mr. Ibrahem'
# revisions=... added_bytes=... max_sizediff=... tags=...
```

The script reads the first page (≤500 revisions). For complete data, implement continuation, not a raised limit.
