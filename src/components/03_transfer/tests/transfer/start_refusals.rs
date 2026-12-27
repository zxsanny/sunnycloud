//! AZ-3734 AC-3 and AC-5 (IT-03-1): every refusal of a start is typed and leaves the reservation, the rows and
//! the volume as they were. One rig, one refusal after the other: a file above the declared size ceiling is too
//! large; a file above the remaining quota is quota exceeded; a start below the free space floor is refused and
//! compensated; a name with a slash is invalid; a missing parent, a deleted parent and a parent of another account
//! are not found; a file as parent is not a folder; a zero byte large upload is refused without a reservation; a
//! hundred starts refused after planning leave nothing and the next start opens; a ninth open session is refused
//! by the cap (last, it leaves eight sessions open).

use contracts::{StartUpload, StartUploadOutcome, UploadError};
use uuid::Uuid;

use crate::transfer::start_ports::CreateFault;
use crate::transfer::start_support::{GIB, MIB, Rig, close, file, hash, node, request, started};

type Footprint = (i64, i64, i64, usize);

/// Reserved bytes, session rows, uploading blob rows and files.
async fn footprint(rig: &Rig) -> Footprint {
    (
        rig.reserved().await,
        rig.sessions().await,
        rig.uploading_blobs().await,
        rig.files(),
    )
}

/// The answer to one start and the footprint before and after it.
async fn refused(
    rig: &Rig,
    start: StartUpload,
) -> (
    Result<StartUploadOutcome, UploadError>,
    Footprint,
    Footprint,
) {
    let before = footprint(rig).await;
    let result = rig.start(start).await;
    (result, before, footprint(rig).await)
}

#[tokio::test]
async fn every_refused_start_is_typed_and_leaves_the_reservation_the_rows_and_the_volume_as_they_were()
 {
    // Arrange
    let rig = Rig::new().await;
    let mut owner = rig.owner().await;
    let (parent, _) = file(&mut owner, rig.account, rig.root, "doc.txt", &hash(1)).await;
    let folder = node(&mut owner, rig.account, Some(rig.root), "folder", "gone").await;
    let other = Uuid::new_v4();
    crate::transfer::support::account(&mut owner, other).await;
    let foreign_root = node(&mut owner, other, None, "folder", "").await;
    close(owner).await;
    rig.exec(&format!(
        "UPDATE nodes SET deleted_at = 'epoch'::timestamptz WHERE id = '{folder}'"
    ))
    .await;
    let nothing: Footprint = (0, 0, 0, 0);

    // Act
    let ceiling = refused(&rig, request(rig.root, "big", 51 * GIB, "k1")).await;
    let quota = refused(&rig, request(rig.root, "big", 11 * GIB, "k1")).await;
    rig.writer.set(CreateFault::FreeSpaceFloor);
    let floor = refused(&rig, request(rig.root, "a.bin", 10 * MIB, "k1")).await;
    rig.writer.set(CreateFault::None);
    let slash = refused(&rig, request(rig.root, "a/b", MIB, "k1")).await;
    let for_vaults = sunnycloud_testkit::sealed_name("a");
    let long = refused(&rig, request(rig.root, &for_vaults, MIB, "k1")).await;
    let missing_parent = refused(&rig, request(Uuid::new_v4(), "a.bin", MIB, "k1")).await;
    let file_parent = refused(&rig, request(parent, "a.bin", MIB, "k1")).await;
    let deleted_parent = refused(&rig, request(folder, "a.bin", MIB, "k1")).await;
    let foreign_parent = refused(&rig, request(foreign_root, "a.bin", MIB, "k1")).await;
    let zero = refused(&rig, request(rig.root, "empty", 0, "k1")).await;
    let before_hundred = footprint(&rig).await;
    let mut hundred_refused = 0;
    for index in 0..100 {
        let result = rig
            .start(request(rig.root, "big", 11 * GIB, &format!("k{index}")))
            .await;
        hundred_refused += usize::from(matches!(result, Err(UploadError::QuotaExceeded)));
    }
    let after_hundred = footprint(&rig).await;
    started(rig.start(request(rig.root, "a.bin", MIB, "next")).await);
    let after_next = footprint(&rig).await;
    for index in 0..7 {
        started(
            rig.start(request(
                rig.root,
                &format!("f{index}"),
                MIB,
                &format!("k{index}"),
            ))
            .await,
        );
    }
    let ninth = refused(&rig, request(rig.root, "ninth", MIB, "k8")).await;

    // Assert
    assert!(
        matches!(ceiling.0, Err(UploadError::SizeTooLarge)),
        "a file above the declared size ceiling is too large: {:?}",
        ceiling.0
    );
    assert_eq!(ceiling.2, ceiling.1, "above the declared size ceiling");
    assert!(
        matches!(quota.0, Err(UploadError::QuotaExceeded)),
        "a file above the remaining quota is quota exceeded: {:?}",
        quota.0
    );
    assert_eq!(quota.2, quota.1, "above the remaining quota");
    assert!(
        matches!(floor.0, Err(UploadError::FreeSpaceFloor)),
        "a start below the free space floor: {:?}",
        floor.0
    );
    assert_eq!(floor.2, floor.1, "below the free space floor");
    assert!(
        matches!(slash.0, Err(UploadError::InvalidName)),
        "a name with a slash is invalid: {:?}",
        slash.0
    );
    assert_eq!(slash.2, nothing, "a name with a slash");
    assert!(
        matches!(long.0, Err(UploadError::InvalidName)),
        "a long encrypted name outside a vault is invalid: {:?}",
        long.0
    );
    assert_eq!(long.2, nothing, "a long encrypted name outside a vault");
    assert!(
        matches!(missing_parent.0, Err(UploadError::ParentNotFound)),
        "a missing parent is not found: {:?}",
        missing_parent.0
    );
    assert_eq!(missing_parent.2, nothing, "a missing parent");
    assert!(
        matches!(file_parent.0, Err(UploadError::NotAFolder)),
        "a file as parent is not a folder: {:?}",
        file_parent.0
    );
    assert_eq!(file_parent.2, nothing, "a file as parent");
    assert!(
        matches!(deleted_parent.0, Err(UploadError::ParentNotFound)),
        "a deleted parent is not found: {:?}",
        deleted_parent.0
    );
    assert_eq!(deleted_parent.2, nothing, "a deleted parent");
    assert!(
        matches!(foreign_parent.0, Err(UploadError::ParentNotFound)),
        "a parent of another account is not found: {:?}",
        foreign_parent.0
    );
    assert_eq!(foreign_parent.2, nothing, "a parent of another account");
    assert!(
        matches!(zero.0, Err(UploadError::Unexpected(_))),
        "a zero byte large upload is refused: {:?}",
        zero.0
    );
    assert_eq!(zero.2, nothing, "a zero byte large upload");
    assert_eq!(hundred_refused, 100, "a hundred refused starts");
    assert_eq!(after_hundred, before_hundred, "a hundred refused starts");
    assert_eq!(
        after_next,
        (MIB, 1, 1, 1),
        "the next start opens after a hundred refused ones"
    );
    assert!(
        matches!(ninth.0, Err(UploadError::SessionCapReached)),
        "a ninth open session is refused by the cap: {:?}",
        ninth.0
    );
    assert_eq!(ninth.2, ninth.1, "a ninth open session");
    rig.finish().await;
}
