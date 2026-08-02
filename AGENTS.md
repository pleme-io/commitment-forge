# AGENTS.md

See `CLAUDE.md` for full design.

## Quick rules

- Baseline = MIN over observed buckets (after exclusions). Conservative;
  don't change to mean / median casually.
- `PortfolioReport` JSON is wire-format for downstream consumers.
- `analyze::run` is pure — no I/O, no clock reads.
- Default layer discounts (55% bedrock, 30% foundation) reflect industry-
  typical contracts; org overlays should set negotiated rates.
- Edition 2024, Rust 1.89+. Consumes forge-core.
- No real organization-specific values in this public repo, ever.
