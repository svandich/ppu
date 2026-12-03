use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Seed content written out the first time ppu runs and finds no config file.
const SEED_CONFIG: &str = include_str!("../config/config.toml");

fn default_true() -> bool {
    true
}

fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub pattern: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Treat `pattern` as a regex (matched against the whole URL) instead
    /// of a glob. Omitted from saved configs when false, so glob rules stay
    /// as they were.
    #[serde(default, skip_serializing_if = "is_false")]
    pub regex: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefaultAction {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub default: DefaultAction,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// A rules-only import file: `[[rules]]` blocks with no `[default]` table,
/// which is what "append rules from a file" naturally looks like when it's
/// hand-written rather than produced by `ppu export`.
#[derive(Debug, Deserialize)]
struct RulesFile {
    #[serde(default)]
    rules: Vec<Rule>,
}

impl Config {
    pub fn config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ppu")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.toml")
    }

    /// Loads the config from disk, seeding it with the bundled default
    /// config on first run if none exists yet.
    pub fn load() -> Result<Config> {
        let path = Self::config_path();
        if !path.exists() {
            let dir = Self::config_dir();
            fs::create_dir_all(&dir)
                .with_context(|| format!("creating config dir {}", dir.display()))?;
            fs::write(&path, SEED_CONFIG)
                .with_context(|| format!("writing seed config to {}", path.display()))?;
        }
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Result<Config> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("parsing config {}", path.display()))?;
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        let dir = Self::config_dir();
        fs::create_dir_all(&dir)
            .with_context(|| format!("creating config dir {}", dir.display()))?;
        let text = toml::to_string_pretty(self).context("serializing config")?;
        fs::write(&path, text).with_context(|| format!("writing config {}", path.display()))?;
        Ok(())
    }

    /// Exports the full config (default action + rules) to an arbitrary file.
    pub fn export(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).context("serializing config")?;
        fs::write(path, text).with_context(|| format!("writing export to {}", path.display()))?;
        Ok(())
    }

    /// Reads just the rules out of an import file, accepting both a full
    /// config (what `export` writes) and a rules-only file with no
    /// `[default]` table.
    fn load_rules_from(path: &Path) -> Result<Vec<Rule>> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("reading rules from {}", path.display()))?;
        if let Ok(config) = toml::from_str::<Config>(&text) {
            return Ok(config.rules);
        }
        let file: RulesFile = toml::from_str(&text)
            .with_context(|| format!("parsing rules from {}", path.display()))?;
        Ok(file.rules)
    }

    /// Imports a config from an arbitrary file and returns the resulting
    /// config. With `force`, the imported file replaces the current config
    /// (default action + rules) entirely, so it has to be a full config.
    /// Otherwise, the imported rules are appended to the current config's
    /// rules, leaving its default action untouched — and the file may then
    /// contain nothing but `[[rules]]`.
    pub fn import(path: &Path, force: bool) -> Result<Config> {
        let config = if force {
            Self::load_from(path).context(
                "a forced import replaces the whole config, so the file needs a [default] section",
            )?
        } else {
            let mut current = Self::load()?;
            current.rules.extend(Self::load_rules_from(path)?);
            current
        };
        config.save()?;
        Ok(config)
    }
}
