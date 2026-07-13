use crate::notification::NotificationListener;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("os-notification-watcher currently supports only Linux and Windows");

#[cfg(target_os = "linux")]
pub fn listener() -> impl NotificationListener {
    linux::LinuxListener::new()
}

#[cfg(target_os = "windows")]
pub fn listener() -> impl NotificationListener {
    windows::WindowsListener::new()
}
