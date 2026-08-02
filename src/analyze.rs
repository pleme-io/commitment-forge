//! Portfolio analyzer. Pure function over (events, portfolio) → Report.
//!
//! Computes:
//! 1. Measured baseline — `min_per_bucket × buckets / window_hours`
//!    converted to a steady $/hour rate. Excludes resources matching
//!    `exclude_dimensions` filters.
//! 2. Target coverage per layer (target % × baseline).
//! 3. Current coverage per layer (from current_commits).
//! 4. Gap per layer (target − current). Negative = over-committed.
//! 5. Recommended additional purchase + estimated annual savings at the
//!    layer's discount.

use chrono::{DateTime, TimeZone, Utc};
use forge_core::duration::parse_seconds;
use serde::Serialize;
use std::collections::HashMap;

use crate::event::Event;
use crate::portfolio::PortfolioConfig;

#[derive(Debug, Clone, Serialize)]
pub struct PortfolioReport {
    pub window: String,
    pub bucket: String,
    pub baseline_hourly_usd: f64,
    pub baseline_buckets_observed: usize,
    pub total_current_commit_hourly_usd: f64,
    pub layers: Vec<LayerStatus>,
    pub total_annual_recommended_savings_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LayerStatus {
    pub layer_id: String,
    pub commit_horizon: String,
    pub target_coverage_pct: f64,
    pub target_hourly_usd: f64,
    pub current_hourly_usd: f64,
    pub gap_hourly_usd: f64,
    pub recommended_purchase_hourly_usd: f64,
    pub layer_discount_pct: f64,
    pub estimated_annual_savings_usd: f64,
}

const HOURS_PER_YEAR: f64 = 8760.0;

impl PortfolioReport {
    pub fn render_human(&self) -> String {
        let mut lines = vec![
            format!(
                "window {} ({} buckets of {})  baseline = ${:.2}/hr (${:.0}/yr)",
                self.window,
                self.baseline_buckets_observed,
                self.bucket,
                self.baseline_hourly_usd,
                self.baseline_hourly_usd * HOURS_PER_YEAR,
            ),
            format!(
                "current commits: ${:.2}/hr total",
                self.total_current_commit_hourly_usd
            ),
            String::new(),
            format!(
                "  {:<14}  {:>9}  {:>10}  {:>10}  {:>10}  {:>10}  {:>14}",
                "layer", "target_%", "target_$/h", "curr_$/h", "gap_$/h", "buy_$/h", "ann_savings"
            ),
            "  ".to_string() + &"-".repeat(94),
        ];
        for l in &self.layers {
            lines.push(format!(
                "  {:<14}  {:>8.1}%  {:>10.2}  {:>10.2}  {:>+10.2}  {:>10.2}  {:>14.2}",
                l.layer_id,
                l.target_coverage_pct * 100.0,
                l.target_hourly_usd,
                l.current_hourly_usd,
                l.gap_hourly_usd,
                l.recommended_purchase_hourly_usd,
                l.estimated_annual_savings_usd,
            ));
        }
        lines.push("  ".to_string() + &"-".repeat(94));
        lines.push(format!(
            "  total recommended annual savings: ${:.2}",
            self.total_annual_recommended_savings_usd
        ));
        lines.join("\n")
    }
}

pub fn run(events: &[Event], cfg: &PortfolioConfig, bucket: &str) -> anyhow::Result<PortfolioReport> {
    let bucket_s = parse_seconds(bucket)?;
    if bucket_s == 0 {
        anyhow::bail!("bucket size cannot be zero");
    }

    // Step 1: filter out excluded resources and bucket the remainder.
    let mut bucket_totals: HashMap<DateTime<Utc>, f64> = HashMap::new();
    for ev in events {
        if event_excluded(ev, &cfg.exclude_dimensions) {
            continue;
        }
        let b = align_bucket(ev.ts, bucket_s);
        *bucket_totals.entry(b).or_insert(0.0) += ev.cost_usd;
    }

    // Step 2: baseline = floor (minimum) over observed buckets. The
    // intuition: the spend that's ALWAYS present is the commit-eligible
    // baseline; the spend that fluctuates above it is the elastic top.
    let mut bucket_values: Vec<f64> = bucket_totals.values().copied().collect();
    bucket_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let baseline_total = bucket_values.first().copied().unwrap_or(0.0);
    let baseline_hourly_usd = baseline_total / (bucket_s as f64 / 3600.0);

    // Step 3: current commits per layer.
    let mut current_per_layer: HashMap<String, f64> = HashMap::new();
    for c in &cfg.current_commits {
        *current_per_layer.entry(c.layer_id.clone()).or_insert(0.0) += c.committed_hourly_usd;
    }
    let total_current: f64 = current_per_layer.values().sum();

    // Step 4: per-layer status + recommendations.
    let mut layers = vec![];
    let mut total_annual_savings = 0.0;
    for layer in &cfg.layers {
        let target_hourly = baseline_hourly_usd * layer.target_coverage;
        let current_hourly = *current_per_layer.get(&layer.id).unwrap_or(&0.0);
        let gap = target_hourly - current_hourly;
        let recommended_purchase = gap.max(0.0);
        let layer_discount = cfg.layer_discounts.for_layer(&layer.id);
        // Annual savings = the committed hourly × discount × hours/year.
        // (The commit "saves" by replacing on-demand rate at the discount.)
        let annual_savings = recommended_purchase * layer_discount * HOURS_PER_YEAR;
        total_annual_savings += annual_savings;
        layers.push(LayerStatus {
            layer_id: layer.id.clone(),
            commit_horizon: layer.commit_horizon.clone(),
            target_coverage_pct: layer.target_coverage,
            target_hourly_usd: target_hourly,
            current_hourly_usd: current_hourly,
            gap_hourly_usd: gap,
            recommended_purchase_hourly_usd: recommended_purchase,
            layer_discount_pct: layer_discount,
            estimated_annual_savings_usd: annual_savings,
        });
    }

    Ok(PortfolioReport {
        window: humanize_buckets(bucket_values.len(), bucket_s),
        bucket: bucket.to_string(),
        baseline_hourly_usd,
        baseline_buckets_observed: bucket_values.len(),
        total_current_commit_hourly_usd: total_current,
        layers,
        total_annual_recommended_savings_usd: total_annual_savings,
    })
}

fn event_excluded(
    ev: &Event,
    filters: &[std::collections::HashMap<String, String>],
) -> bool {
    filters.iter().any(|f| {
        f.iter()
            .all(|(k, v)| ev.dim(k) == Some(v.as_str()))
    })
}

fn align_bucket(ts: DateTime<Utc>, bucket_s: u64) -> DateTime<Utc> {
    let secs = ts.timestamp().max(0) as u64;
    let aligned = (secs / bucket_s) * bucket_s;
    Utc.timestamp_opt(aligned as i64, 0).single().unwrap_or(ts)
}

fn humanize_buckets(n: usize, bucket_s: u64) -> String {
    let total_s = (n as u64).saturating_mul(bucket_s);
    forge_core::duration::humanize(total_s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portfolio::{CommitHolding, Layer, LayerDiscounts, PortfolioConfig};
    use chrono::TimeZone;

    fn ev(day: u32, cost: f64) -> Event {
        Event {
            ts: Utc.with_ymd_and_hms(2026, 1, day, 12, 0, 0).unwrap(),
            cost_usd: cost,
            dimensions: HashMap::new(),
        }
    }

    fn portfolio_2layer() -> PortfolioConfig {
        PortfolioConfig {
            layers: vec![
                Layer {
                    id: "bedrock".into(),
                    description: None,
                    commit_horizon: "3y".into(),
                    target_coverage: 0.25,
                },
                Layer {
                    id: "foundation".into(),
                    description: None,
                    commit_horizon: "1y".into(),
                    target_coverage: 0.40,
                },
            ],
            current_commits: vec![],
            exclude_dimensions: vec![],
            layer_discounts: LayerDiscounts::default(),
        }
    }

    #[test]
    fn baseline_is_min_over_buckets() {
        // Three "days" of cost: 240, 480, 360 (total per day).
        // Each daily bucket = 86400s ⇒ baseline hourly = 240 / 24 = $10/hr.
        let events = vec![ev(1, 240.0), ev(2, 480.0), ev(3, 360.0)];
        let report = run(&events, &portfolio_2layer(), "1d").unwrap();
        assert!((report.baseline_hourly_usd - 10.0).abs() < 1e-9);
        assert_eq!(report.baseline_buckets_observed, 3);
    }

    #[test]
    fn target_per_layer_uses_coverage_pct() {
        let events = vec![ev(1, 240.0), ev(2, 480.0), ev(3, 360.0)];
        let report = run(&events, &portfolio_2layer(), "1d").unwrap();
        // baseline_hourly = 10.0
        // bedrock target: 0.25 × 10 = 2.5/hr
        // foundation target: 0.40 × 10 = 4.0/hr
        let bedrock = &report.layers[0];
        let foundation = &report.layers[1];
        assert!((bedrock.target_hourly_usd - 2.5).abs() < 1e-9);
        assert!((foundation.target_hourly_usd - 4.0).abs() < 1e-9);
        // No current commits → recommended purchase = full target
        assert_eq!(bedrock.recommended_purchase_hourly_usd, 2.5);
        assert_eq!(foundation.recommended_purchase_hourly_usd, 4.0);
    }

    #[test]
    fn current_commits_reduce_recommendation() {
        let events = vec![ev(1, 240.0), ev(2, 480.0), ev(3, 360.0)];
        let mut cfg = portfolio_2layer();
        cfg.current_commits = vec![CommitHolding {
            layer_id: "foundation".into(),
            committed_hourly_usd: 3.0,
            expires_at: None,
            description: None,
        }];
        let report = run(&events, &cfg, "1d").unwrap();
        let foundation = &report.layers[1];
        // target = 4.0/hr, current = 3.0/hr, gap = 1.0/hr
        assert!((foundation.gap_hourly_usd - 1.0).abs() < 1e-9);
        assert!((foundation.recommended_purchase_hourly_usd - 1.0).abs() < 1e-9);
    }

    #[test]
    fn over_commit_does_not_recommend_negative_purchase() {
        let events = vec![ev(1, 240.0), ev(2, 480.0), ev(3, 360.0)];
        let mut cfg = portfolio_2layer();
        cfg.current_commits = vec![CommitHolding {
            layer_id: "bedrock".into(),
            committed_hourly_usd: 10.0, // way over target of 2.5
            expires_at: None,
            description: None,
        }];
        let report = run(&events, &cfg, "1d").unwrap();
        let bedrock = &report.layers[0];
        // gap = 2.5 - 10 = -7.5/hr (over-committed)
        assert!(bedrock.gap_hourly_usd < 0.0);
        // But recommended purchase is clamped to 0 (don't recommend buying more)
        assert_eq!(bedrock.recommended_purchase_hourly_usd, 0.0);
        assert_eq!(bedrock.estimated_annual_savings_usd, 0.0);
    }

    #[test]
    fn excluded_dimensions_reduce_baseline() {
        let mut prod_ev = ev(1, 240.0);
        prod_ev.dimensions.insert("environment".into(), "prod".into());
        let mut dev_ev = ev(1, 200.0);
        dev_ev.dimensions.insert("environment".into(), "dev".into());
        let events = vec![prod_ev, dev_ev, ev(2, 480.0), ev(3, 360.0)];
        let mut cfg = portfolio_2layer();
        let mut filter = HashMap::new();
        filter.insert("environment".into(), "dev".into());
        cfg.exclude_dimensions = vec![filter];

        let report = run(&events, &cfg, "1d").unwrap();
        // Day 1: only prod_ev (240) counts → that's the min, baseline_hourly = 10
        assert!((report.baseline_hourly_usd - 10.0).abs() < 1e-9);
    }

    #[test]
    fn annual_savings_use_layer_discount() {
        let events = vec![ev(1, 240.0), ev(2, 480.0), ev(3, 360.0)];
        let report = run(&events, &portfolio_2layer(), "1d").unwrap();
        // bedrock recommended 2.5/hr × default 55% discount × 8760 hrs = 12_045
        let bedrock = &report.layers[0];
        let expected = 2.5 * 0.55 * 8760.0;
        assert!((bedrock.estimated_annual_savings_usd - expected).abs() < 1.0);
    }
}
