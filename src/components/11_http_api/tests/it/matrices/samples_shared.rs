//! Case data for the routes of an item shared with the caller: an open share, then the answer of 02 or 03.

use contracts::*;
use uuid::Uuid;

use super::samples::{NODE, REVISION, WHEN, committed, download, node, revision};
use crate::auth::support::MEMBER_ACCOUNT;
use crate::harness::Script;
use crate::sharing::support::{SHARE_ACCOUNT, derived, upload_scope};

const SHARE: Uuid = Uuid::from_u128(0xF8);

/// A share of another account that is open for the member of the test authenticator.
fn open_share(script: &Script) {
    let scope = SharedScope::from_share(
        SHARE,
        SHARE_ACCOUNT,
        MEMBER_ACCOUNT,
        NODE,
        ShareRole::Viewer,
    );
    script.push("UserShareService::open", Ok::<_, UserShareError>(scope));
}

fn version() -> FileVersion {
    FileVersion {
        revision_id: REVISION,
        size: 4,
        created_at: WHEN,
        kept_until: Some(WHEN),
        author: Some(MEMBER_ACCOUNT),
        upload_link: None,
    }
}

/// The routes of an upload link: a live link, then the answer of 03.
pub(super) fn prepare_link_upload(script: &Script, owner: &str) -> bool {
    script.push(
        "PublicShareService::authorize_upload",
        Ok::<_, PublicShareError>(upload_scope()),
    );
    match owner {
        "LinkUploads::start_upload" => script.push(
            "LinkUploads::start_upload",
            Ok::<_, UploadError>(LinkUploadOutcome::Received),
        ),
        "LinkUploads::get_upload" => script.push(
            "LinkUploads::get_upload",
            Ok::<_, UploadError>(UploadState {
                need_blocks: Vec::new(),
                received_count: 0,
                expires_at: WHEN,
            }),
        ),
        "LinkUploads::abort_upload" => {
            script.push("LinkUploads::abort_upload", Ok::<(), UploadError>(()));
        }
        "LinkUploads::put_block" => {
            script.push("LinkUploads::put_block", Ok::<_, UploadError>(BlockAck));
        }
        "LinkUploads::stage_small" => script.push(
            "LinkUploads::stage_small",
            Ok::<_, UploadError>(Staged {
                staged_key: Uuid::from_u128(0xF5),
                size: 0,
            }),
        ),
        "LinkUploads::commit_upload" => script.push(
            "LinkUploads::commit_upload",
            Ok::<(), CommitServiceError>(()),
        ),
        "LinkUploads::commit_batch" => script.push(
            "LinkUploads::commit_batch",
            Ok::<Vec<Result<(), EntryError>>, CommitServiceError>(vec![Ok(())]),
        ),
        _ => return false,
    }
    true
}

pub(super) fn prepare_shared(script: &Script, owner: &str) -> bool {
    open_share(script);
    script.push(
        "PeopleDirectory::describe",
        Ok::<_, PeopleError>(vec![Person {
            id: MEMBER_ACCOUNT,
            name: "Mia".to_owned(),
            active: true,
            joined_at: None,
        }]),
    );
    match owner {
        // The same operations answer the owner, whose requests open no share.
        "FileVersions::list_versions" => {
            script.push(
                "FileVersions::list_versions",
                Ok::<_, VersionError>(VersionPage {
                    current: version(),
                    earlier: vec![version()],
                    next: None,
                }),
            );
        }
        "FileVersions::get_version" => {
            script.push(
                "FileVersions::get_version",
                Ok::<_, VersionError>(version()),
            );
            download(script, "DownloadService::open_revision_content");
        }
        "FileVersions::restore_version" => {
            script.push(
                "FileVersions::get_version",
                Ok::<_, VersionError>(version()),
            );
            script.push("FileVersions::restore_version", Ok::<(), VersionError>(()));
        }
        "SharedTree::get_node" => {
            script.push("SharedTree::get_node", Ok::<_, TreeReaderError>(node()));
        }
        "SharedTree::list_children" => {
            script.push(
                "SharedTree::list_children",
                Ok::<_, TreeReaderError>(ListingPage {
                    items: Vec::new(),
                    next: None,
                }),
            );
        }
        "SharedTree::create_folder" => {
            script.push(
                "SharedTree::create_folder",
                Ok::<_, TreeServiceError>(node()),
            );
        }
        "SharedTree::update_node" => {
            script.push("SharedTree::update_node", Ok::<_, TreeServiceError>(node()));
        }
        "SharedTree::delete_node" => {
            script.push("SharedTree::delete_node", Ok::<(), TreeServiceError>(()));
        }
        // The revision itself, and its content.
        "SharedTree::get_revision" => {
            script.push(
                "SharedTree::get_revision",
                Ok::<_, TreeReaderError>(revision()),
            );
            download(script, "DownloadService::open_revision_content");
        }
        // The content, the thumbnail and the transcode of a file.
        "SharedTree::resolve_live_file" => {
            script.push(
                "SharedTree::resolve_live_file",
                Ok::<_, TreeReaderError>(LiveFileLookup::Found(LiveFile {
                    kind: NodeKind::File,
                    revision: Some(revision()),
                    blob_ref: Some(revision().blob_id),
                    vault: false,
                })),
            );
            script.push(
                "DerivedOpener::open_derived_for",
                Ok::<_, DerivedError>(derived("image/webp")),
            );
            download(script, "DownloadService::open_revision_content");
            download(script, "DownloadService::open_blob_content");
        }
        "SharedUploads::start_upload" => script.push(
            "SharedUploads::start_upload",
            Ok::<_, UploadError>(StartUploadOutcome::Started(Started {
                upload_id: Uuid::from_u128(0xF4),
                need_blocks: Vec::new(),
                block_size: 4 << 20,
                lane_limit: 4,
                expires_at: WHEN,
            })),
        ),
        "SharedUploads::get_upload" => script.push(
            "SharedUploads::get_upload",
            Ok::<_, UploadError>(UploadState {
                need_blocks: Vec::new(),
                received_count: 0,
                expires_at: WHEN,
            }),
        ),
        "SharedUploads::abort_upload" => {
            script.push("SharedUploads::abort_upload", Ok::<(), UploadError>(()));
        }
        "SharedUploads::put_block" => {
            script.push("SharedUploads::put_block", Ok::<_, UploadError>(BlockAck));
        }
        "SharedUploads::stage_small" => script.push(
            "SharedUploads::stage_small",
            Ok::<_, UploadError>(Staged {
                staged_key: Uuid::from_u128(0xF5),
                size: 0,
            }),
        ),
        "SharedUploads::commit_upload" => {
            script.push(
                "SharedUploads::commit_upload",
                Ok::<_, CommitServiceError>(committed()),
            );
        }
        "SharedUploads::commit_batch" => script.push(
            "SharedUploads::commit_batch",
            Ok::<_, CommitServiceError>(BatchResult {
                per_entry: vec![BatchEntryResult::Committed(committed())],
            }),
        ),
        "VaultService::get_shared_header" => script.push(
            "VaultService::get_shared_header",
            Ok::<_, VaultError>(SharedVaultHeader {
                vault_id: Uuid::from_u128(0xF9),
                header: VaultHeader {
                    header: vec![0],
                    etag: ETag("f".repeat(64)),
                    root_node_id: NODE,
                },
            }),
        ),
        "VaultService::report_shared_unlock_failure" => script.push(
            "VaultService::report_shared_unlock_failure",
            Ok::<(), VaultError>(()),
        ),
        _ => return false,
    }
    true
}
