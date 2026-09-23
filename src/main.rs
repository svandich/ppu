mod action;
mod config;
mod matcher;
mod tui;
mod xdg;

use anyhow::Result;
use clap::{Parser, Subcommand};
use config::Config;
use std::path::PathBuf;

/// Ping Pong URLs — route links and app-scheme URIs to the right browser
/// or app based on rules.
#[derive(Parser)]
#[command(name = "ppu", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,

    /// URL/URI to dispatch. This is how ppu is invoked when set as the
    /// default browser or scheme handler (`ppu %u` in ppu.desktop).
    url: Option<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the rule-editor TUI.
    #[command(alias = "gui")]
    Edit,
    /// Append rules from a TOML file to the current rule set. With
    /// --force, replace the current config (default action + rules)
    /// entirely instead of appending.
    Import {
        path: PathBuf,
        #[arg(short, long)]
        force: bool,
    },
    /// Write the current rule set to a TOML file.
    Export { path: PathBuf },
    /// Register ppu as the handler for an arbitrary URI scheme (e.g. "steam").
    RegisterScheme { scheme: String },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Some(Cmd::Edit) => tui::run(),
        Some(Cmd::Import { path, force }) => {
            let config = Config::import(&path, force)?;
            let mode = if force { "replaced with" } else { "appended, now" };
            println!("Imported from {}, config {mode} {} rule(s)", path.display(), config.rules.len());
            Ok(())
        }
        Some(Cmd::Export { path }) => {
            let config = Config::load()?;
            config.export(&path)?;
            println!("Exported {} rule(s) to {}", config.rules.len(), path.display());
            Ok(())
        }
        Some(Cmd::RegisterScheme { scheme }) => xdg::register_scheme(&scheme),
        None => match cli.url {
            Some(url) => {
                let config = Config::load()?;
                let action = matcher::find_action(&config, &url);
                action.execute(&url)
            }
            None => tui::run(),
        },
    }
}
