//! What [`super::super::detect`] reads on Linux: the XDG desktop portal's
//! `org.freedesktop.appearance` settings (light/dark via `dark-light`, the
//! accent color) -- watched through the portal's `SettingChanged` signal --
//! and `~/.config/kdeglobals` (KDE's full palette) -- watched as a file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use notify::Watcher as _;

use super::{Changed, WatchError};

#[zbus::proxy(
    interface = "org.freedesktop.portal.Settings",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait Settings {
    #[zbus(signal)]
    fn setting_changed(
        &self,
        namespace: &str,
        key: &str,
        value: zbus::zvariant::Value<'_>,
    ) -> zbus::Result<()>;
}

pub(super) struct Watcher {
    stopped: Arc<AtomicBool>,
    portal: Option<zbus::blocking::Connection>,
    _kdeglobals: Option<notify::RecommendedWatcher>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // No callback runs after this. Closing the connection ends the
        // portal thread's signal iteration; the thread is not joined, so a
        // slow bus can never block the drop.
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(connection) = self.portal.take() {
            let _ = connection.close();
        }
    }
}

pub(super) fn start(changed: Changed) -> Result<Watcher, WatchError> {
    let stopped = Arc::new(AtomicBool::new(false));
    let changed = Arc::new(Mutex::new(changed));
    let notify_change = {
        let stopped = stopped.clone();
        move || {
            if !stopped.load(Ordering::SeqCst) {
                let mut changed = changed.lock().unwrap_or_else(|e| e.into_inner());
                changed();
            }
        }
    };

    let portal = watch_portal(notify_change.clone());
    let kdeglobals = watch_kdeglobals(notify_change);
    match (&portal, &kdeglobals) {
        (Err(portal), Err(file)) => Err(WatchError(format!(
            "neither the desktop portal ({portal}) nor ~/.config/kdeglobals ({file}) can be watched"
        ))),
        _ => Ok(Watcher {
            stopped,
            portal: portal.ok(),
            _kdeglobals: kdeglobals.ok(),
        }),
    }
}

fn watch_portal(
    notify_change: impl Fn() + Send + 'static,
) -> Result<zbus::blocking::Connection, String> {
    let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let proxy = SettingsProxyBlocking::new(&connection).map_err(|e| e.to_string())?;
    let signals = proxy.receive_setting_changed().map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("origiri-theme-watch".into())
        .spawn(move || {
            let _proxy = proxy;
            for _ in signals {
                notify_change();
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(connection)
}

fn watch_kdeglobals(
    notify_change: impl Fn() + Send + 'static,
) -> Result<notify::RecommendedWatcher, String> {
    let config_dir = directories::BaseDirs::new()
        .ok_or("no home directory")?
        .config_dir()
        .to_path_buf();
    // Watch the directory, not the file: KDE replaces `kdeglobals` by
    // renaming a new file over it, which ends a watch on the old file.
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if event
            .paths
            .iter()
            .any(|p| p.file_name().is_some_and(|n| n == "kdeglobals"))
        {
            notify_change();
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(&config_dir, notify::RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}
