mod config;
mod matcher;
mod notification;
mod platform;
mod runner;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::sync::mpsc;

use crate::config::Config;
use crate::matcher::Matcher;
use crate::notification::NotificationListener;
use crate::runner::Runner;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config_path = resolve_config_path();
    tracing::info!(path = %config_path.display(), "loading configuration");
    let config = Config::load(&config_path)?;

    let matcher = Matcher::from_filters(&config.filters).context("building notification matcher")?;
    let runner = Arc::new(Runner::new(
        config.action,
        config.behavior.cooldown_seconds,
        config.behavior.max_concurrent,
        config.behavior.pass_notification_env,
    ));

    let (sender, mut receiver) = mpsc::channel(64);

    let consumer = tokio::spawn(async move {
        while let Some(notification) = receiver.recv().await {
            if matcher.matches(&notification) {
                tracing::info!(
                    app = %notification.app_name,
                    summary = %notification.summary,
                    "notification matched, triggering command"
                );
                runner.trigger(notification).await;
            }
        }
    });

    tokio::select! {
        result = platform::listener().listen(sender) => {
            result.context("notification listener stopped unexpectedly")?;
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("received Ctrl-C, shutting down");
        }
    }

    consumer.abort();
    Ok(())
}

fn resolve_config_path() -> PathBuf {
    if let Some(argument) = std::env::args().nth(1) {
        return PathBuf::from(argument);
    }

    if let Ok(path) = std::env::var("OS_NOTIFICATION_WATCHER_CONFIG") {
        return PathBuf::from(path);
    }

    PathBuf::from("config.toml")
}
