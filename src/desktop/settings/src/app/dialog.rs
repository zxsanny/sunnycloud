//! The folder dialog of the system. The window never lists local folders itself (AC-17).

#[cfg(target_os = "linux")]
use std::time::Duration;

use slint::ComponentHandle;

use super::{post, ui};
use crate::model::{Msg, folders};

/// The first question may have to start the portal. One that cannot start keeps the bus waiting for 25 s and more.
#[cfg(target_os = "linux")]
const PORTAL_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn pick_folder(window: &ui::App) {
    let handle = window.window().window_handle();
    let picked = async move {
        if !has_backend().await {
            tracing::error!("no folder dialog: neither a portal with a file chooser nor zenity");
            return folders::Msg::NoDialog;
        }
        let dialog = rfd::AsyncFileDialog::new()
            .set_title("Choose a folder to sync")
            .set_parent(&handle);
        let folder = dialog.pick_folder().await;
        // The daemon takes text. A name that is none would come out as another folder.
        match folder.map(|folder| folder.path().to_str().map(str::to_owned)) {
            Some(None) => folders::Msg::LocalUnreadable,
            Some(path) => folders::Msg::LocalChosen(path),
            None => folders::Msg::LocalChosen(None),
        }
    };
    if let Err(error) = slint::spawn_local(async move { post(Msg::Folders(picked.await)) }) {
        tracing::error!(%error, "the folder dialog was not opened");
    }
}

/// The dialog library answers "cancelled" when there is nothing that could show a dialog, so this is asked first.
#[cfg(target_os = "linux")]
async fn has_backend() -> bool {
    has_portal().await || has_zenity()
}

#[cfg(not(target_os = "linux"))]
async fn has_backend() -> bool {
    true
}

/// The portal service alone is not enough: with some backends it runs without a file chooser.
#[cfg(target_os = "linux")]
async fn has_portal() -> bool {
    let version = async {
        let session = zbus::connection::Builder::session()?
            .method_timeout(PORTAL_TIMEOUT)
            .build()
            .await?;
        let chooser = zbus::Proxy::new(
            &session,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.FileChooser",
        )
        .await?;
        chooser.get_property::<u32>("version").await
    };
    match version.await {
        Ok(_) => true,
        Err(error) => {
            tracing::info!(%error, "no portal with a file chooser");
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn has_zenity() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| dir.join("zenity").is_file())
}
