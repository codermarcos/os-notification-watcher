use tokio::sync::mpsc::Sender;

use crate::notification::{Notification, NotificationListener};

pub struct WindowsListener;

impl WindowsListener {
    pub fn new() -> Self {
        WindowsListener
    }
}

impl NotificationListener for WindowsListener {
    async fn listen(self, _sender: Sender<Notification>) -> anyhow::Result<()> {
        anyhow::bail!(
            "Windows notification listening is not implemented yet; \
             it will be backed by the WinRT UserNotificationListener API"
        )
    }
}
