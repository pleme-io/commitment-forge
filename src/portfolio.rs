//! Commitment portfolio model. Four layers (bedrock / foundation / elastic /
//! experimental), each with a target coverage percentage of the *measured
//! baseline*. The analyzer computes the gap between target and current
//! commits and recommends purchases.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Top-level portfolio config: target coverage per layer + current commits +
/// (optionally) an `exclude_dimensions` filter that subtracts certain
/// workloads from the baseline before commitment math runs.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PortfolioConfig {
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub current_commits: Vec<CommitHolding>,
    /// Exclude resources whose dimensions match any of these filters.
    /// Each filter is a key/value map — a resource matches if it has all
    /// the listed key=value pairs.
    #[serde(default)]
    pub exclude_dimensions: Vec<std::collections::HashMap<String, String>>,
    /// Discount percentages applied to each layer's commit; expressed
    /// as a fraction (e.g. 0.40 = 40% off list).
    #[serde(default)]
    pub layer_discounts: LayerDiscounts,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Layer {
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Commit horizon in human duration (`1y`, `3y`).
    pub commit_horizon: String,
    /// Target percentage of the measured baseline (0.0..1.0).
    pub target_coverage: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CommitHolding {
    pub layer_id: String,
    /// Hourly committed spend in USD (the rate the commit applies to —
    /// not the absolute saving). For an AWS Savings Plan: this is the
    /// commitment $/hr.
    pub committed_hourly_usd: f64,
    #[serde(default)]
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LayerDiscounts {
    /// Default discounts per layer when a layer's own discount isn't specified.
    #[serde(default = "default_bedrock_discount")]
    pub bedrock: f64,
    #[serde(default = "default_foundation_discount")]
    pub foundation: f64,
    #[serde(default)]
    pub elastic: f64,
    #[serde(default)]
    pub experimental: f64,
}

fn default_bedrock_discount() -> f64 {
    0.55 // 3-year all-upfront ≈ 55% off list
}
fn default_foundation_discount() -> f64 {
    0.30 // 1-year ≈ 30% off list
}

impl Default for LayerDiscounts {
    fn default() -> Self {
        Self {
            bedrock: default_bedrock_discount(),
            foundation: default_foundation_discount(),
            elastic: 0.0,
            experimental: 0.0,
        }
    }
}

impl LayerDiscounts {
    pub fn for_layer(&self, layer_id: &str) -> f64 {
        match layer_id {
            "bedrock" => self.bedrock,
            "foundation" => self.foundation,
            "elastic" => self.elastic,
            "experimental" => self.experimental,
            _ => 0.0,
        }
    }
}

pub fn load(path: &Path) -> Result<PortfolioConfig> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("reading portfolio config from {}", path.display()))?;
    let cfg: PortfolioConfig = serde_yaml::from_str(&raw)
        .with_context(|| format!("parsing portfolio YAML at {}", path.display()))?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn parses_full_portfolio() {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(
            br#"
layers:
  - id: bedrock
    description: 3-year stable baseline
    commit_horizon: 3y
    target_coverage: 0.25
  - id: foundation
    description: 1-year stable baseline
    commit_horizon: 1y
    target_coverage: 0.40
current_commits:
  - layer_id: foundation
    committed_hourly_usd: 5.0
    description: legacy savings plan
exclude_dimensions:
  - { environment: dev }
layer_discounts:
  bedrock: 0.55
  foundation: 0.30
"#,
        )
        .unwrap();
        let cfg = load(f.path()).unwrap();
        assert_eq!(cfg.layers.len(), 2);
        assert_eq!(cfg.current_commits.len(), 1);
        assert_eq!(cfg.exclude_dimensions.len(), 1);
        assert!((cfg.layer_discounts.bedrock - 0.55).abs() < 1e-9);
    }

    #[test]
    fn defaults_layer_discounts() {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(
            br#"
layers:
  - id: bedrock
    commit_horizon: 3y
    target_coverage: 0.25
"#,
        )
        .unwrap();
        let cfg = load(f.path()).unwrap();
        assert!((cfg.layer_discounts.bedrock - 0.55).abs() < 1e-9);
        assert!((cfg.layer_discounts.foundation - 0.30).abs() < 1e-9);
        assert_eq!(cfg.layer_discounts.elastic, 0.0);
    }
}
