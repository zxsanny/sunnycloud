//! Per-account fake of 02's version history (see [`super::gates`]): the caller is the owner, or the member of the scope
//! as in [`super::gates_shared_tree`]. A file or version the caller does not own is `NotFound`.

use contracts::*;
use uuid::Uuid;

use super::gates::Gate;
use crate::harness::recording::RecordingVersions;

fn who(caller: &VersionCaller) -> Uuid {
    match caller {
        VersionCaller::Owner(account) => *account,
        VersionCaller::Member(scope) => scope.member(),
    }
}

#[contracts::async_trait]
impl FileVersions for Gate<RecordingVersions> {
    async fn list_versions(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        after: Option<&str>,
        limit: u32,
    ) -> Result<VersionPage, VersionError> {
        if !self.admit("FileVersions::list_versions", who(caller), &[node_id]) {
            return Err(VersionError::NotFound);
        }
        self.inner
            .list_versions(caller, node_id, after, limit)
            .await
    }

    async fn get_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<FileVersion, VersionError> {
        let ids = [node_id, revision_id];
        if !self.admit("FileVersions::get_version", who(caller), &ids) {
            return Err(VersionError::NotFound);
        }
        // The scripted answer names a version of the share's owner; the caller's own file has the one that was asked for.
        let version = self.inner.get_version(caller, node_id, revision_id).await?;
        Ok(match caller {
            VersionCaller::Owner(_) => FileVersion {
                revision_id,
                ..version
            },
            VersionCaller::Member(_) => version,
        })
    }

    async fn restore_version(
        &self,
        caller: &VersionCaller,
        node_id: Uuid,
        revision_id: Uuid,
    ) -> Result<(), VersionError> {
        let ids = [node_id, revision_id];
        if !self.admit("FileVersions::restore_version", who(caller), &ids) {
            return Err(VersionError::NotFound);
        }
        self.inner
            .restore_version(caller, node_id, revision_id)
            .await
    }
}
