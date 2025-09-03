use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing::{info, warn};

mod config;
mod event_processor;
mod mcp_server;
mod project_detector;
mod session_storage;
mod types;

use config::DaemonConfig;
use event_processor::EventProcessor;
use mcp_server::McpServer;

#[derive(Parser)]
#[command(name = "codex-session-daemon")]
#[command(about = "Session management daemon for OpenAI Codex CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start MCP server mode for Codex integration
    Mcp,
    /// Process a notification event from Codex
    Event { event_json: String },
    /// Start daemon mode (both MCP server and event processing)
    Daemon,
    /// List sessions for current directory
    List,
    /// Show session details
    Show { session_id: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt::init();
    
    let cli = Cli::parse();
    let config = DaemonConfig::load()?;

    match cli.command {
        Commands::Mcp => {
            info!("Starting MCP server mode");
            let server = McpServer::new(config).await?;
            server.run().await?;
        }
        Commands::Event { event_json } => {
            info!("Processing notification event");
            let mut processor = EventProcessor::new(config)?;
            processor.process_event(&event_json).await?;
        }
        Commands::Daemon => {
            info!("Starting daemon mode");
            // Start both MCP server and event processing in parallel
            tokio::select! {
                result = run_mcp_server(config.clone()) => {
                    warn!("MCP server stopped: {:?}", result);
                }
                result = run_event_processor(config.clone()) => {
                    warn!("Event processor stopped: {:?}", result);
                }
            }
        }
        Commands::List => {
            let processor = EventProcessor::new(config)?;
            processor.list_sessions().await?;
        }
        Commands::Show { session_id } => {
            let processor = EventProcessor::new(config)?;
            processor.show_session(&session_id).await?;
        }
    }

    Ok(())
}

async fn run_mcp_server(config: DaemonConfig) -> Result<()> {
    let server = McpServer::new(config).await?;
    server.run().await
}

async fn run_event_processor(config: DaemonConfig) -> Result<()> {
    let processor = EventProcessor::new(config)?;
    processor.run_daemon().await
}