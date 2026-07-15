use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub watchers: Vec<Watcher>,
    #[serde(default)]
    pub behavior: Behavior,
}

#[derive(Debug, Deserialize)]
pub struct Watcher {
    pub name: Option<String>,
    #[serde(default)]
    pub filters: Filters,
    pub action: Action,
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
#[serde(untagged)]
pub enum Action {
    ShellLine(String),
    Detailed(DetailedAction),
}

#[derive(Debug, Deserialize)]
pub struct DetailedAction {
    pub command: Option<String>,
    pub path: Option<PathBuf>,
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
        config
            .validate()
            .with_context(|| format!("validating config file {}", path.display()))?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.watchers.is_empty() {
            bail!("config must define at least one [[watchers]] entry");
        }

        for (index, watcher) in self.watchers.iter().enumerate() {
            watcher
                .action
                .validate()
                .with_context(|| format!("watcher '{}'", watcher.display_name(index)))?;
        }

        Ok(())
    }
}

impl Watcher {
    pub fn display_name(&self, index: usize) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("watcher-{}", index + 1))
    }
}

impl Action {
    fn validate(&self) -> Result<()> {
        match self {
            Action::ShellLine(line) => {
                if line.trim().is_empty() {
                    bail!("action string must not be empty");
                }
                Ok(())
            }
            Action::Detailed(detailed) => detailed.validate(),
        }
    }
}

impl DetailedAction {
    fn validate(&self) -> Result<()> {
        match (&self.command, &self.path) {
            (Some(_), Some(_)) => bail!("action must set either 'command' or 'path', not both"),
            (None, None) => bail!("action must set 'command' or 'path'"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config> {
        let config: Config = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    #[test]
    fn parses_watcher_with_shell_string_action() {
        let config = parse(
            r#"
            [[watchers]]
            name = "shell"
            action = "notify-send 'hello'"
            "#,
        )
        .unwrap();

        assert_eq!(config.watchers.len(), 1);
        match &config.watchers[0].action {
            Action::ShellLine(line) => assert_eq!(line, "notify-send 'hello'"),
            other => panic!("expected shell action, got {other:?}"),
        }
    }

    #[test]
    fn parses_watcher_with_path_action() {
        let config = parse(
            r#"
            [[watchers]]
            [watchers.filters]
            app_name = "(?i)slack"
            [watchers.action]
            path = "/home/user/scripts/handle.sh"
            args = ["--verbose"]
            "#,
        )
        .unwrap();

        match &config.watchers[0].action {
            Action::Detailed(detailed) => {
                assert_eq!(
                    detailed.path.as_deref(),
                    Some(Path::new("/home/user/scripts/handle.sh"))
                );
                assert_eq!(detailed.args, vec!["--verbose"]);
            }
            other => panic!("expected detailed action, got {other:?}"),
        }
    }

    #[test]
    fn parses_multiple_watchers_with_command_action() {
        let config = parse(
            r#"
            [[watchers]]
            name = "first"
            [watchers.filters]
            match_mode = "all"
            app_name = "(?i)slack"
            message = "(?i)review"
            [watchers.action]
            command = "claude"
            args = ["-p", "hello"]

            [[watchers]]
            name = "second"
            action = "echo done"

            [behavior]
            cooldown_seconds = 10
            "#,
        )
        .unwrap();

        assert_eq!(config.watchers.len(), 2);
        assert_eq!(config.watchers[0].display_name(0), "first");
        assert_eq!(config.behavior.cooldown_seconds, 10);
    }

    #[test]
    fn rejects_config_without_watchers() {
        let error = parse("[behavior]\ncooldown_seconds = 5\n").unwrap_err();
        assert!(error.to_string().contains("at least one [[watchers]]"));
    }

    #[test]
    fn rejects_action_with_command_and_path() {
        let error = parse(
            r#"
            [[watchers]]
            [watchers.action]
            command = "claude"
            path = "/tmp/script.sh"
            "#,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("not both"));
    }

    #[test]
    fn rejects_action_without_command_or_path() {
        let error = parse(
            r#"
            [[watchers]]
            [watchers.action]
            args = ["--flag"]
            "#,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("'command' or 'path'"));
    }

    #[test]
    fn display_name_falls_back_to_index() {
        let config = parse(
            r#"
            [[watchers]]
            action = "echo hi"
            "#,
        )
        .unwrap();
        assert_eq!(config.watchers[0].display_name(0), "watcher-1");
    }
}
