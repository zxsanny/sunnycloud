//! 22 live edit: the rooms of files that several people edit at once (ADR-025).

use std::path::PathBuf;
use std::sync::Arc;

use contracts::SecretSealer;
use sc_clock::Clock;
use sc_db::Db;
use sunnycloud_blobstore::MasterKeyring;
use sunnycloud_live_edit::{LiveLimits, LivePorts, LiveRooms};

use super::domain::{Identity, Sharing, Transfer, Tree};
use crate::command_config::ServeSettings;
use crate::context::ContextBuilder;

pub(super) fn register(builder: ContextBuilder) -> ContextBuilder {
    builder.register::<LiveRooms, _, _>(|services| async move {
        let tree = services.get::<Tree>().await?;
        let transfer = services.get::<Transfer>().await?;
        let sharing = services.get::<Sharing>().await?;
        let sealer: Arc<dyn SecretSealer> = services.get::<MasterKeyring>().await?;
        let settings = services.get::<ServeSettings>().await?;
        let ports = LivePorts {
            db: Db::clone(&*services.get::<Db>().await?),
            clock: services.get::<dyn Clock>().await?,
            sealer,
            tree: tree.reader.clone(),
            shared_tree: sharing.shared_tree.clone(),
            shares: sharing.users.clone(),
            people: services.get::<Identity>().await?.accounts.clone(),
            downloads: transfer.service.clone(),
            uploads: transfer.service.clone(),
            commits: transfer.service.clone(),
            shared_uploads: sharing.shared_uploads.clone(),
            office: settings.office_socket.as_ref().map(PathBuf::from),
        };
        Ok(Arc::new(LiveRooms::new(ports, LiveLimits::default())))
    })
}
