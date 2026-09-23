use anyhow::{Context, Result};
use std::process::Command;

/// A resolved action: what to launch and with which arguments, for a
/// specific URL/URI.
pub struct Action {
    pub command: String,
    pub args: Vec<String>,
}

impl Action {
    /// Spawns the target command with the URL substituted in place of
    /// "%u", or appended as the last argument if "%u" is absent.
    pub fn execute(&self, url: &str) -> Result<()> {
        let has_placeholder = self.args.iter().any(|a| a.contains("%u"));

        let mut args: Vec<String> = if has_placeholder {
            self.args
                .iter()
                .map(|a| a.replace("%u", url))
                .collect()
        } else {
            self.args.clone()
        };

        if !has_placeholder {
            args.push(url.to_string());
        }

        Command::new(&self.command)
            .args(&args)
            .spawn()
            .with_context(|| format!("launching `{} {}`", self.command, args.join(" ")))?;

        Ok(())
    }
}
