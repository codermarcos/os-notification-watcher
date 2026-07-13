use tokio::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub struct Notification {
    pub app_name: String,
    pub summary: String,
    pub body: String,
}

pub trait NotificationListener {
    async fn listen(self, sender: Sender<Notification>) -> anyhow::Result<()>;
}
