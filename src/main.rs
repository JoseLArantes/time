use clap::Parser;
use tracing_subscriber::EnvFilter;

use time_tracker::cli::{run_cli, Cli};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cli = Cli::parse();
    run_cli(cli).await
}
