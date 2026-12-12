# Analysis design

Goal: help organizers review how a participant produced their competition articles — patterns consistent with manual human editing, with automation, or with AI-assisted generation.

> **Status:** the per-participant aggregates (edits, bytes, creations, active
> days, gaps, windows, moving average) are implemented in `src/model/` (the
> snapshot aggregation modules; `mod.rs` re-exports the public types) and
> refreshed every five minutes. Article wikitext metrics, shingles, AI markers
> and the 0–100 score below are still planned; no page shows a score yet.

> **Evidence rule:** every number below is a signal, not proof. Any page that shows a score must also show the underlying counts, the thresholds, and the confidence, and must state that a high score does not establish misconduct.

## Per-participant aggregates (window: 2026-12-10 → 2027-01-30 UTC, namespace 0)

| Aggregate | Definition |
|---|---|
| `edits` | revisions in the window |
| `bytes_added` | sum of positive `sizediff` |
| `creations` | pages created in the window |
| `active_days` | distinct UTC days with at least one revision |
| `median_gap_s` | median seconds between consecutive revisions |
| `min_gap_s` | smallest gap |
| `sub60_share` | share of gaps < 60 s |
| `sub10_share` | share of gaps < 10 s |
| `max_hour_edits` | max revisions in any clock hour |
| `max_day_bytes` | max positive bytes added in any UTC day |
| `empty_comment_share` | share of revisions with an empty comment |
| `dup_comment_share` | `1 - unique non-empty comments / non-empty comments` |
| `reverted_share` | share of revisions tagged `mw-reverted` or `mw-rollback` |
| `account_age_days` | first revision timestamp minus registration |

## Per-article wikitext metrics (creations only)

Strip `<!-- -->`, `<ref>…</ref>`, templates, tables, and markup before prose statistics.

- bytes, word count, sentence count, unique-word ratio;
- `<ref` count and `{{cite`/`{{استشهاد` count (uncited refs = difference);
- headings (`==`), categories, images, infobox, portal bar present/absent;
- repeated 12-word shingles inside the article: `1 - unique_shingles / total_shingles` (0 when fewer than 20 shingles);
- `cross_shingle_share`: shingles that also occur in another article by the same participant, divided by the participant's total shingles (all articles, capped at 30 articles);
- AI-phrase hits from `data/ai_phrases.txt`, normalized (diacritics stripped, whitespace collapsed), per 1,000 words;
- em dash (`—`) count per 1,000 words.

## Score (0–100)

Each term is clamped to `[0, 1]` after normalization.

| Component | Max | Formula |
|---|---|---|
| Speed | 30 | `15·(sub10_share/0.30) + 10·(sub60_share/0.60) + 5·max((max_hour_edits-5)/15, 0)` |
| Volume | 25 | `15·max((max_day_bytes-20000)/80000, 0) + 10·max((creations/active_days - 1)/4, 0)` |
| Repetition | 20 | `10·(dup_comment_share/0.5) + 10·(cross_shingle_share/0.10)` |
| AI markers | 15 | `10·(ai_hits_per_1000_words/5) + 5·(em_dashes_per_1000_words/8)` |
| Account | 10 | `+6` if account age at first edit < 3 days, `+3` if < 14 days; `+4` if `reverted_share > 0.5` (component capped at 10) |

Total = sum of components, rounded to the nearest integer.

Bands:

- `high` ≥ 70
- `medium` 40–69
- `low` < 40

Confidence: `low` when `edits < 10` (too little data for any band to mean much), otherwise `normal`. A `bot` group membership is displayed as an account property, not folded into the score.

Article flags (displayed per article, not scored separately):

- `ai_suspect` when AI-phrase rate ≥ 3 per 1,000 words **or** `cross_shingle_share` ≥ 0.08;
- `below_min_size` when bytes < 4,000 (competition minimum);
- `thin_sourcing` when `<ref` count < 3;
- `uncited_refs` when `<ref` count exceeds cite-template count.

## Known limits

- Metadata cannot distinguish assisted translation from AI generation; only a human review of text and sources can.
- Article size, references, and template counts are cheap proxies; they do not measure accuracy.
- Repeated shingles also occur in legitimate translation work and in articles built from shared sources.
- Thresholds are initial, uncalibrated guesses. Calibrate them on a manually reviewed sample before publishing any ranking, and record the version of the thresholds next to any score.
