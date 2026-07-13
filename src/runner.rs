use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::{Mutex, Semaphore};
use tokio::time::Instant;

use crate::config::Action;
use crate::notification::Notification;

pub struct Runner {
    action: Action,
    cooldown: Duration,
    last_run: Mutex<Option<Instant>>,
    semaphore: Arc<Semaphore>,
    pass_notification_env: bool,
}

impl Runner {
    pub fn new(
        action: Action,
        cooldown_seconds: u64,
        max_concurrent: usize,
        pass_notification_env: bool,
    ) -> Self {
        Self {
            action,
            cooldown: Duration::from_secs(cooldown_seconds),
            last_run: Mutex::new(None),
            semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))),
            pass_notification_env,
        }
    }

    pub async fn trigger(self: &Arc<Self>, notification: Notification) {
        let permit = {
            let mut last_run = self.last_run.lock().await;

            if let Some(previous) = *last_run {
                if previous.elapsed() < self.cooldown {
                    tracing::debug!(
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
                    tracing::warn!("maximum concurrent commands reached, skipping");
                    return;
                }
            }
        };

        let runner = Arc::clone(self);
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = runner.execute(&notification).await {
                tracing::error!("command execution failed: {error:#}");
            }
        });
    }

    async fn execute(&self, notification: &Notification) -> Result<()> {
        let program = substitute(&self.action.command, notification);
        let mut command = tokio::process::Command::new(&program);

        for argument in &self.action.args {
            command.arg(substitute(argument, notification));
        }

        if let Some(directory) = &self.action.working_dir {
            command.current_dir(directory);
        }

        for (key, value) in &self.action.env {
            command.env(key, substitute(value, notification));
        }

        if self.pass_notification_env {
            command.env("NOTIFY_APP_NAME", &notification.app_name);
            command.env("NOTIFY_SUMMARY", &notification.summary);
            command.env("NOTIFY_BODY", &notification.body);
        }

        tracing::info!(command = %program, "executing command");

        let status = command
            .status()
            .await
            .with_context(|| format!("spawning command '{program}'"))?;

        tracing::info!(?status, "command finished");
        Ok(())
    }
}

fn substitute(template: &str, notification: &Notification) -> String {
    template
        .replace("$$APP$$", &notification.app_name)
        .replace("$$TITULO$$", &notification.summary)
        .replace("$$TITLE$$", &notification.summary)
        .replace("$$SUMMARY$$", &notification.summary)
        .replace("$$MENSAGEM$$", &notification.body)
        .replace("$$MESSAGE$$", &notification.body)
        .replace("$$BODY$$", &notification.body)
}
