use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub filters: Filters,
    pub action: Action,
    #[serde(default)]
    pub behavior: Behavior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchMode {
    #[default]
    Any,
    All,
}

#[derive(Debug, Default, Deserialize)]
pub struct Filters {
    #[serde(default)]
    pub match_mode: MatchMode,
    pub app_name: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Action {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct Behavior {
    #[serde(default = "default_cooldown_seconds")]
    pub cooldown_seconds: u64,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: usize,
    #[serde(default)]
    pub pass_notification_env: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            cooldown_seconds: default_cooldown_seconds(),
            max_concurrent: default_max_concurrent(),
            pass_notification_env: false,
        }
    }
}

fn default_cooldown_seconds() -> u64 {
    30
}

fn default_max_concurrent() -> usize {
    1
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config file {}", path.display()))?;
        let config: Config = toml::from_str(&text)
            .with_context(|| format!("parsing config file {}", path.display()))?;
        Ok(config)
    }
}
