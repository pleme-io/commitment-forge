//! commitment-forge — commitment-portfolio modeling.

mod analyze;
mod event;
mod portfolio;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "commitment-forge",
    version,
    about = "Commitment-portfolio modeling and recommendations",
    long_about = None,
)]
struct Cli {
    #[arg(short, action = clap::ArgAction::Count)]
    verbose: u8,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Compute baseline from events + portfolio status + recommendations.
    Analyze {
        events: PathBuf,
        #[arg(short, long)]
        portfolio: PathBuf,
        /// Bucket size — defaults to 1d (daily). Sized so a baseline window
        /// of weeks-to-months has enough buckets to be meaningful.
        #[arg(long, default_value = "1d")]
        bucket: String,
        #[arg(long, default_value = "human")]
        format: String,
    },

    /// Print the portfolio config in canonical form.
    Portfolio {
        #[command(subcommand)]
        action: PortfolioAction,
    },
}

#[derive(Subcommand, Debug)]
enum PortfolioAction {
    Print {
        #[arg(short, long)]
        portfolio: PathBuf,
    },
    Layers {
        #[arg(short, long)]
        portfolio: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    init_tracing(cli.verbose);

    match cli.command {
        Command::Analyze {
            events,
            portfolio,
            bucket,
            format,
        } => {
            let evs = event::load_jsonl(&events)?;
            let cfg = portfolio::load(&portfolio)?;
            let report = analyze::run(&evs, &cfg, &bucket)?;
            match format.as_str() {
                "json" => println!("{}", serde_json::to_string_pretty(&report)?),
                _ => println!("{}", report.render_human()),
            }
        }
        Command::Portfolio { action } => match action {
            PortfolioAction::Print { portfolio } => {
                let cfg = portfolio::load(&portfolio)?;
                println!("{}", serde_yaml::to_string(&cfg)?);
            }
            PortfolioAction::Layers { portfolio } => {
                let cfg = portfolio::load(&portfolio)?;
                for l in &cfg.layers {
                    let desc = l.description.as_deref().unwrap_or("(no description)");
                    println!(
                        "{:14}  horizon={:<4}  target={:>5.1}%  {}",
                        l.id,
                        l.commit_horizon,
                        l.target_coverage * 100.0,
                        desc
                    );
                }
            }
        },
    }
    Ok(())
}

fn init_tracing(verbosity: u8) {
    let level = match verbosity {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| format!("commitment_forge={level}"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();
}
