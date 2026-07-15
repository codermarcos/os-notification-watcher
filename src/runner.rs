use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::sync::{Mutex, Semaphore};
use tokio::time::Instant;

use crate::config::{Action, DetailedAction};
use crate::notification::Notification;

pub struct Runner {
    watcher_name: String,
    action: Action,
    cooldown: Duration,
    last_run: Mutex<Option<Instant>>,
    semaphore: Arc<Semaphore>,
    pass_notification_env: bool,
}

impl Runner {
    pub fn new(
        watcher_name: String,
        action: Action,
        cooldown_seconds: u64,
        semaphore: Arc<Semaphore>,
        pass_notification_env: bool,
    ) -> Self {
        Self {
            watcher_name,
            action,
            cooldown: Duration::from_secs(cooldown_seconds),
            last_run: Mutex::new(None),
            semaphore,
            pass_notification_env,
        }
    }

    pub fn watcher_name(&self) -> &str {
        &self.watcher_name
    }

    pub async fn trigger(self: &Arc<Self>, notification: Notification) {
        let permit = {
            let mut last_run = self.last_run.lock().await;

            if let Some(previous) = *last_run {
                if previous.elapsed() < self.cooldown {
                    tracing::debug!(
                        watcher = %self.watcher_name,
                        app = %notification.app_name,
                        "within cooldown window, skipping command"
                    );
                    return;
                }
            }

            match Arc::clone(&self.semaphore).try_acquire_owned() {
                Ok(permit) => {
                    *last_run = Some(Instant::now());
                    permit
                }
                Err(_) => {
                    tracing::warn!(
                        watcher = %self.watcher_name,
                        "maximum concurrent commands reached, skipping"
                    );
                    return;
                }
            }
        };

        let runner = Arc::clone(self);
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = runner.execute(&notification).await {
                tracing::error!(
                    watcher = %runner.watcher_name,
                    "command execution failed: {error:#}"
                );
            }
        });
    }

    async fn execute(&self, notification: &Notification) -> Result<()> {
        let (description, mut command) = self.build_command(notification)?;

        if self.pass_notification_env {
            command.env("NOTIFY_APP_NAME", &notification.app_name);
            command.env("NOTIFY_SUMMARY", &notification.summary);
            command.env("NOTIFY_BODY", &notification.body);
        }

        tracing::info!(
            watcher = %self.watcher_name,
            command = %description,
            "executing command"
        );

        let status = command
            .status()
            .await
            .with_context(|| format!("spawning command '{description}'"))?;

        tracing::info!(watcher = %self.watcher_name, ?status, "command finished");
        Ok(())
    }

    fn build_command(
        &self,
        notification: &Notification,
    ) -> Result<(String, tokio::process::Command)> {
        match &self.action {
            Action::ShellLine(line) => {
                let script = substitute(line, notification);
                let command = shell_command(&script);
                Ok((script, command))
            }
            Action::Detailed(detailed) => build_detailed_command(detailed, notification),
        }
    }
}

fn build_detailed_command(
    detailed: &DetailedAction,
    notification: &Notification,
) -> Result<(String, tokio::process::Command)> {
    let program = match (&detailed.command, &detailed.path) {
        (Some(command_name), None) => substitute(command_name, notification),
        (None, Some(path)) => path.to_string_lossy().into_owned(),
        _ => bail!("action must set exactly one of 'command' or 'path'"),
    };

    let mut command = tokio::process::Command::new(&program);

    for argument in &detailed.args {
        command.arg(substitute(argument, notification));
    }

    if let Some(directory) = &detailed.working_dir {
        command.current_dir(directory);
    }

    for (key, value) in &detailed.env {
        command.env(key, substitute(value, notification));
    }

    Ok((program, command))
}

#[cfg(unix)]
fn shell_command(script: &str) -> tokio::process::Command {
    let mut command = tokio::process::Command::new("sh");
    command.arg("-c").arg(script);
    command
}

#[cfg(windows)]
fn shell_command(script: &str) -> tokio::process::Command {
    let mut command = tokio::process::Command::new("cmd");
    command.arg("/C").arg(script);
    command
}

fn substitute(template: &str, notification: &Notification) -> String {
    template
        .replace("$$APP$$", &notification.app_name)
        .replace("$$SUMMARY$$", &notification.summary)
        .replace("$$BODY$$", &notification.body)
}
