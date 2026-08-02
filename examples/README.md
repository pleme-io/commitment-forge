# commitment-forge examples

```bash
cargo build --release
BIN=./target/release/commitment-forge

# List the configured layers
$BIN portfolio layers --portfolio examples/portfolio.yaml

# Print the full portfolio config back as canonical YAML
$BIN portfolio print --portfolio examples/portfolio.yaml

# Analyze cost events against the portfolio
$BIN analyze examples/events.jsonl --portfolio examples/portfolio.yaml --bucket 1d

# JSON output for embedding in review packets
$BIN analyze examples/events.jsonl --portfolio examples/portfolio.yaml --bucket 1d --format json
```

The sample dataset is 28 days of hourly cost on a `cc-platform` workload
(prod), with a few `environment: dev` events that the portfolio's
`exclude_dimensions` should filter out before the baseline math runs.
