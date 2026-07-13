use std::collections::HashMap;

use anyhow::{Context, Result};
use futures_util::StreamExt;
use tokio::sync::mpsc::Sender;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

use crate::notification::{Notification, NotificationListener};

pub struct LinuxListener;

impl LinuxListener {
    pub fn new() -> Self {
        LinuxListener
    }
}

type FreedesktopNotifyArguments = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);

type PortalNotifyArguments = (String, HashMap<String, OwnedValue>);

const MATCH_RULES: [&str; 2] = [
    "interface='org.freedesktop.Notifications',member='Notify',type='method_call'",
    "interface='org.freedesktop.portal.Notification',member='AddNotification',type='method_call'",
];

impl NotificationListener for LinuxListener {
    async fn listen(self, sender: Sender<Notification>) -> Result<()> {
        let connection = Connection::session()
            .await
            .context("connecting to the D-Bus session bus")?;

        let monitor = zbus::fdo::MonitoringProxy::new(&connection)
            .await
            .context("creating the D-Bus monitoring proxy")?;

        let rules = MATCH_RULES
            .iter()
            .map(|rule| MatchRule::try_from(*rule))
            .collect::<zbus::Result<Vec<_>>>()
            .context("building the notification match rules")?;
        monitor
            .become_monitor(&rules, 0)
            .await
            .context("registering as a D-Bus monitor")?;

        tracing::info!("listening for notifications on the D-Bus session bus");

        let mut stream = MessageStream::from(connection.clone());
        while let Some(message) = stream.next().await {
            let message = match message {
                Ok(message) => message,
                Err(error) => {
                    tracing::warn!("failed to read a D-Bus message: {error}");
                    continue;
                }
            };

            let header = message.header();
            let member = header.member().map(|member| member.as_str().to_owned());

            let notification = match member.as_deref() {
                Some("Notify") => parse_freedesktop(&message),
                Some("AddNotification") => parse_portal(&message),
                _ => None,
            };

            let Some(notification) = notification else {
                continue;
            };

            tracing::debug!(
                app = %notification.app_name,
                summary = %notification.summary,
                "notification received"
            );

            if sender.send(notification).await.is_err() {
                tracing::info!("receiver dropped, stopping the listener");
                break;
            }
        }

        Ok(())
    }
}

fn parse_freedesktop(message: &zbus::Message) -> Option<Notification> {
    let body = message.body();
    match body.deserialize::<FreedesktopNotifyArguments>() {
        Ok(arguments) => Some(Notification {
            app_name: arguments.0,
            summary: arguments.3,
            body: arguments.4,
        }),
        Err(error) => {
            tracing::debug!("failed to parse a freedesktop Notify call: {error}");
            None
        }
    }
}

fn parse_portal(message: &zbus::Message) -> Option<Notification> {
    let body = message.body();
    match body.deserialize::<PortalNotifyArguments>() {
        Ok((identifier, hints)) => Some(Notification {
            app_name: hint_string(&hints, "app_name").unwrap_or(identifier),
            summary: hint_string(&hints, "title").unwrap_or_default(),
            body: hint_string(&hints, "body").unwrap_or_default(),
        }),
        Err(error) => {
            tracing::debug!("failed to parse a portal AddNotification call: {error}");
            None
        }
    }
}

fn hint_string(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let value = hints.get(key)?;
    <&str>::try_from(value).ok().map(|text| text.to_owned())
}
