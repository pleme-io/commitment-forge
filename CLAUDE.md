# commitment-forge — Claude / agent guidance

## What this repo is

Layered commitment-portfolio modeling. Reads attribution events, computes
the floor (min over buckets, after exclusions) as the commit-eligible
baseline, and recommends per-layer commit purchases.

**Open source under MIT.** Generic framework; real commits / discounts /
exclude rules live in private overlays.

## Architecture in one paragraph

Pure analyzer over `(events, portfolio, bucket) → PortfolioReport`. Filter
events by `exclude_dimensions`, bucket-align to UTC grid, sum cost per
bucket. The MIN bucket total is the baseline (conservative — commits only
what was observed every period). Per layer: `target = target_coverage *
baseline`; `gap = target - current`; if positive, recommend purchase at
that hourly rate; annual savings = purchase × discount × 8760.

## Module map

- `src/main.rs` — clap CLI: `analyze`, `portfolio print/layers`.
- `src/event.rs` — minimal Event (subset of attribution-forge wire format)
  + JSONL loader.
- `src/portfolio.rs` — `PortfolioConfig`, `Layer`, `CommitHolding`,
  `LayerDiscounts`. Defaults: 55% bedrock, 30% foundation, 0% elastic.
- `src/analyze.rs` — pure analyzer + tests.

Consumes `forge-core::duration::parse_seconds` and `humanize` for window
display.

## Invariants

1. **Baseline = MIN over buckets, after exclusions.** Conservative-by-design.
2. **Negative gap → zero recommendation.** Over-commitment is a problem,
   but the analyzer doesn't recommend divesting — that's a human call.
3. **Exclusions match all-keys-present.** Each filter is AND on key-value
   pairs. Multiple filters are OR (resource excluded if matches any one).
4. **Layer discounts default to industry-typical values** (55% for 3yr
   all-upfront, 30% for 1yr). Org overlays should set their negotiated
   rates.
5. **`PortfolioReport` JSON is wire-format** for downstream consumers
   (review packets, finance integration, dashboards). Semver-relevant.

## When extending

- **New layer type** — just a new entry in the `layers` list with its own
  `target_coverage` and (optional) discount override. No code change
  needed.
- **Time-decayed baseline** — replace `min(bucket_totals)` with a
  weighted percentile in `analyze.rs`. Add a `baseline_strategy` field
  to the config.
- **Multi-cloud portfolios** — split events by cloud dimension, run the
  analyzer per cloud, sum recommendations. Either subcommand or post-
  processing.
- **`simulate` subcommand** — given a proposed commit, recompute report
  as if that commit existed. Helpful for "what if we buy X" reviews.

## Don't

- Don't commit real organization-specific values.
- Don't use the mean or median as the baseline — they over-recommend
  commits relative to observed minimum. Conservative on commitment is
  correct.
- Don't recommend divesting an over-committed layer. Human decision.
- Don't widen the Event shape — subset of attribution-forge's, kept lean.
