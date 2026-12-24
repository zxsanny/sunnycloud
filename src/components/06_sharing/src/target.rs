//! What a visitor gets for a link and its target: the decision of `open` (`public`), without any I/O.

use contracts::{
    LiveFileLookup, NodeKind, NodeState, NodeView, PublicShareError, ShareOpen, TreeReaderError,
};
use sc_clock::Timestamp;
use sc_ids::FileHash;
use uuid::Uuid;

use crate::lookup_repo::LinkRow;

/// The target read for a link that is not live: an account and a node that no row has, read by primary key
/// through the same `TreeReader` calls as a live link's target.
pub(crate) const DUMMY_TARGET: (Uuid, Uuid) = (Uuid::nil(), Uuid::nil());

/// What the two target reads found, reduced to what a visitor may see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Live {
        name: String,
        size: i64,
        media_type: Option<String>,
        content_hash: FileHash,
    },
    /// A folder outside every vault.
    Folder {
        name: String,
    },
    Gone,
}

/// The link when it is live: not revoked and `expires_at > now` (G-06-3); `expires_at <= now` is gone.
pub(crate) fn live_link(row: Option<LinkRow>, now: Timestamp) -> Option<LinkRow> {
    row.filter(|row| !row.revoked && row.expires_at > now)
}

/// A live file whose current revision is known, or a live folder outside every vault, live in `get_node` too; every
/// other answer, including the `NotFound` of the dummy read, is `Gone`. A failure of either read is `Unexpected`.
pub(crate) fn target_of(
    file: Result<LiveFileLookup, TreeReaderError>,
    view: Result<NodeView, TreeReaderError>,
) -> Result<Target, PublicShareError> {
    let file = match file {
        Ok(file) => Some(file),
        Err(TreeReaderError::NotFound) => None,
        Err(other) => return Err(PublicShareError::Unexpected(Box::new(other))),
    };
    let view = match view {
        Ok(view) => Some(view),
        Err(TreeReaderError::NotFound) => None,
        Err(other) => return Err(PublicShareError::Unexpected(Box::new(other))),
    };
    let (Some(LiveFileLookup::Found(found)), Some(view)) = (file, view) else {
        return Ok(Target::Gone);
    };
    if view.kind != found.kind || view.state != NodeState::Live {
        return Ok(Target::Gone);
    }
    Ok(match (found.kind, found.revision) {
        (NodeKind::File, Some(revision)) => Target::Live {
            name: view.name,
            size: revision.size,
            media_type: revision.media_type,
            content_hash: revision.content_hash,
        },
        // A folder that became a vault in the moment its link was made takes nothing either.
        (NodeKind::Folder, _) if !found.vault => Target::Folder { name: view.name },
        _ => Target::Gone,
    })
}

/// The answer from the live link (if any), its target and whether a valid grant of this link was presented.
pub(crate) fn decide(link: Option<&LinkRow>, target: Target, granted: bool) -> ShareOpen {
    let Some(link) = link else {
        return ShareOpen::NotFound;
    };
    let open = match (link.upload, target) {
        (
            None,
            Target::Live {
                name,
                size,
                media_type,
                content_hash,
            },
        ) => ShareOpen::Available {
            name,
            size,
            media_type,
            content_hash,
            expires_at: link.expires_at,
        },
        (Some(upload), Target::Folder { name }) => ShareOpen::Upload {
            name,
            expires_at: link.expires_at,
            bytes_left: upload.bytes_left(),
        },
        _ => return ShareOpen::NotFound,
    };
    if link.has_password && !granted {
        ShareOpen::PasswordRequired
    } else {
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{LiveFile, RevisionView, ThumbState, UploadAllowance};
    use sc_db::DbError;

    const NOW: Timestamp = Timestamp::from_unix_micros(1_794_052_800_000_000);
    const MICRO: std::time::Duration = std::time::Duration::from_micros(1);

    fn row(expires_at: Timestamp, revoked: bool, has_password: bool) -> LinkRow {
        LinkRow {
            id: Uuid::from_u128(8),
            account_id: Uuid::from_u128(1),
            node_id: Uuid::from_u128(2),
            has_password,
            expires_at,
            revoked,
            upload: None,
        }
    }

    fn later() -> Timestamp {
        NOW.checked_add(MICRO).expect("in range")
    }

    fn earlier() -> Timestamp {
        NOW.checked_sub(MICRO).expect("in range")
    }

    fn live_target() -> Target {
        Target::Live {
            name: "f.jpg".to_owned(),
            size: 5,
            media_type: Some("image/jpeg".to_owned()),
            content_hash: FileHash::from_bytes([7; 32]),
        }
    }

    fn revision(size: i64) -> RevisionView {
        RevisionView {
            id: Uuid::from_u128(3),
            node_id: Uuid::from_u128(2),
            blob_id: Uuid::from_u128(4),
            size,
            content_hash: FileHash::from_bytes([7; 32]),
            blocklist: None,
            media_type: Some("image/png".to_owned()),
            client_mtime: None,
            client_meta: None,
            created_at: NOW,
        }
    }

    fn view(kind: NodeKind, state: NodeState) -> NodeView {
        NodeView {
            id: Uuid::from_u128(2),
            parent_id: Some(Uuid::from_u128(9)),
            kind,
            name: "f.png".to_owned(),
            state,
            current_revision_id: None,
            size: Some(1),
            content_hash: None,
            media_type: Some("text/plain".to_owned()),
            client_mtime: None,
            created_at: NOW,
            updated_at: NOW,
            seq: 1,
            thumb_state: ThumbState::None,
            vault: false,
        }
    }

    fn found(kind: NodeKind, size: i64) -> LiveFileLookup {
        LiveFileLookup::Found(LiveFile {
            kind,
            revision: (kind == NodeKind::File).then(|| revision(size)),
            blob_ref: None,
            vault: false,
        })
    }

    #[test]
    fn every_combination_but_a_live_link_on_a_live_file_is_not_found() {
        // Arrange
        let rows = [
            None,
            Some(row(later(), true, false)),
            Some(row(later(), true, true)),
            Some(row(NOW, false, false)),
            Some(row(NOW, false, true)),
            Some(row(earlier(), false, false)),
            Some(row(earlier(), true, true)),
        ];
        let mut cases: Vec<(Option<LinkRow>, Target)> = rows
            .iter()
            .flat_map(|row| [(*row, live_target()), (*row, Target::Gone)])
            .collect();
        cases.push((Some(row(later(), false, false)), Target::Gone));
        cases.push((Some(row(later(), false, true)), Target::Gone));

        // Act
        let answers: Vec<ShareOpen> = cases
            .into_iter()
            .map(|(row, target)| decide(live_link(row, NOW).as_ref(), target, true))
            .collect();

        // Assert
        assert_eq!(answers.len(), 16);
        for answer in answers {
            assert_eq!(answer, ShareOpen::NotFound);
        }
    }

    #[test]
    fn a_live_link_on_a_live_file_is_available_or_asks_for_its_password() {
        // Arrange
        let plain = row(later(), false, false);
        let protected = row(later(), false, true);

        // Act
        let available = decide(live_link(Some(plain), NOW).as_ref(), live_target(), false);
        let password = decide(
            live_link(Some(protected), NOW).as_ref(),
            live_target(),
            false,
        );

        // Assert
        assert_eq!(
            available,
            ShareOpen::Available {
                name: "f.jpg".to_owned(),
                size: 5,
                media_type: Some("image/jpeg".to_owned()),
                content_hash: FileHash::from_bytes([7; 32]),
                expires_at: later(),
            }
        );
        assert_eq!(password, ShareOpen::PasswordRequired);
    }

    #[test]
    fn a_valid_grant_opens_a_password_link_and_no_grant_does_not() {
        // Arrange
        let protected = row(later(), false, true);

        // Act
        let granted = decide(Some(&protected), live_target(), true);
        let not_granted = decide(Some(&protected), live_target(), false);

        // Assert
        assert!(matches!(granted, ShareOpen::Available { .. }));
        assert_eq!(not_granted, ShareOpen::PasswordRequired);
    }

    #[test]
    fn available_has_exactly_name_size_media_type_hash_and_expiry() {
        // Arrange
        let answer = decide(Some(&row(later(), false, false)), live_target(), false);

        // Act
        // The pattern names every field without `..`: a sixth field fails to compile.
        let ShareOpen::Available {
            name,
            size,
            media_type,
            content_hash,
            expires_at,
        } = answer
        else {
            panic!("expected Available, got {answer:?}");
        };

        // Assert
        assert_eq!(
            (
                name.as_str(),
                size,
                media_type.as_deref(),
                content_hash,
                expires_at
            ),
            (
                "f.jpg",
                5,
                Some("image/jpeg"),
                FileHash::from_bytes([7; 32]),
                later()
            )
        );
    }

    #[test]
    fn the_target_is_what_both_reads_find_live_and_a_file_takes_its_current_revision() {
        // Arrange
        let cases = [
            (
                Ok(found(NodeKind::File, 42)),
                Ok(view(NodeKind::File, NodeState::Live)),
            ),
            (
                Ok(LiveFileLookup::Gone),
                Ok(view(NodeKind::File, NodeState::Tombstone)),
            ),
            (Ok(LiveFileLookup::Gone), Err(TreeReaderError::NotFound)),
            (
                Ok(found(NodeKind::File, 42)),
                Ok(view(NodeKind::File, NodeState::Tombstone)),
            ),
            (
                Ok(found(NodeKind::Folder, 0)),
                Ok(view(NodeKind::Folder, NodeState::Live)),
            ),
            (
                Err(TreeReaderError::NotFound),
                Err(TreeReaderError::NotFound),
            ),
        ];

        // Act
        let targets: Vec<Target> = cases
            .into_iter()
            .map(|(file, node)| target_of(file, node).expect("no read failed"))
            .collect();

        // Assert
        assert_eq!(
            targets[0],
            Target::Live {
                name: "f.png".to_owned(),
                size: 42,
                media_type: Some("image/png".to_owned()),
                content_hash: FileHash::from_bytes([7; 32]),
            }
        );
        let folder = Target::Folder {
            name: "f.png".to_owned(),
        };
        assert_eq!(targets[4], folder);
        for gone in [1, 2, 3, 5] {
            assert_eq!(targets[gone], Target::Gone);
        }
    }

    #[test]
    fn a_link_opens_only_the_kind_of_target_it_was_made_for() {
        // Arrange
        let download = row(later(), false, false);
        let upload = LinkRow {
            upload: Some(UploadAllowance {
                limit_bytes: 10,
                received_bytes: 4,
                received_files: 1,
            }),
            ..download
        };
        let folder = || Target::Folder {
            name: "inbox".to_owned(),
        };
        let locked = LinkRow {
            has_password: true,
            ..upload
        };

        // Act
        let answer = decide(Some(&upload), folder(), false);
        let crossed = [
            decide(Some(&upload), live_target(), true),
            decide(Some(&download), folder(), true),
        ];
        let locked = decide(Some(&locked), folder(), false);

        // Assert
        assert_eq!(
            answer,
            ShareOpen::Upload {
                name: "inbox".to_owned(),
                expires_at: later(),
                bytes_left: 6,
            }
        );
        assert_eq!(crossed, [ShareOpen::NotFound, ShareOpen::NotFound]);
        assert_eq!(locked, ShareOpen::PasswordRequired);
    }

    #[test]
    fn a_failed_target_read_is_unexpected_not_a_gone_target() {
        // Arrange
        let failure = || TreeReaderError::Unexpected(Box::new(DbError::Unavailable));

        // Act
        let first = target_of(Err(failure()), Ok(view(NodeKind::File, NodeState::Live)));
        let second = target_of(Ok(found(NodeKind::File, 1)), Err(failure()));

        // Assert
        assert!(matches!(first, Err(PublicShareError::Unexpected(_))));
        assert!(matches!(second, Err(PublicShareError::Unexpected(_))));
    }
}
