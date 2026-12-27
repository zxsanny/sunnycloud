//! Shares between users (AZ-4666; AC-84, AC-89) as the owner and the member use them: grant, role change, end, leave
//! and what the member is shown.

use std::time::Duration;

use contracts::{NodeKind, ShareMember, ShareRole, SharedScope, UserShareError, UserShareService};
use sunnycloud_testkit::sealed_name;
use uuid::Uuid;

use crate::sharing::content_support::Owner;
use crate::sharing::harness::START;
use crate::sharing::owner_support::audit_rows;
use crate::sharing::user_share_support::World;

#[tokio::test]
async fn a_second_grant_changes_the_role_of_the_one_share_and_each_step_is_audited() {
    // Arrange
    let mut world = World::new().await;
    let (owner, member, folder) = (world.owner.account, world.member, world.folder);

    // Act
    world.grant(folder, member, ShareRole::Viewer).await;
    let as_viewer = world.shares.list(owner, folder).await.expect("list");
    world.grant(folder, member, ShareRole::Editor).await;
    world.grant(folder, member, ShareRole::Editor).await;
    let as_editor = world.shares.list(owner, folder).await.expect("list");
    let foreign = world.shares.list(world.other, folder).await.expect("list");

    // Assert
    assert_eq!(
        (as_viewer[0].name.as_str(), as_viewer[0].role),
        ("Mia", ShareRole::Viewer)
    );
    assert_eq!(as_editor.len(), 1);
    assert_eq!(
        (
            as_editor[0].member_id,
            as_editor[0].role,
            as_editor[0].created_at
        ),
        (member, ShareRole::Editor, START)
    );
    assert!(
        foreign.is_empty(),
        "another user sees no shares of the node"
    );
    let audit = audit_rows(world.owner.probe()).await;
    let steps: Vec<(&str, Option<Uuid>, Option<&str>)> = audit
        .iter()
        .map(|(event, actor, subject, _, _)| (event.as_str(), *actor, subject.as_deref()))
        .collect();
    assert_eq!(
        steps,
        [("share_created", Some(owner), Some("user_share")); 2],
        "the grant that changed nothing is not an event"
    );
    for ((_, _, _, _, detail), role) in audit.iter().zip(["viewer", "editor"]) {
        let detail = detail.as_deref().expect("an event has a detail");
        for part in [role.to_owned(), folder.to_string(), member.to_string()] {
            assert!(detail.contains(&part), "{detail}");
        }
    }
    world.finish().await;
}

#[tokio::test]
async fn two_members_with_one_name_are_listed_with_the_time_their_account_was_made() {
    // Arrange
    let mut world = World::new().await;
    let (owner, folder) = (world.owner.account, world.folder);
    world.grant(folder, world.member, ShareRole::Viewer).await;
    let alone = world.shares.list(owner, folder).await.expect("list");
    sqlx::query("UPDATE accounts SET display_name = 'Mia' WHERE id = $1")
        .bind(world.other)
        .execute(world.owner.probe())
        .await
        .expect("give both one name");

    // Act
    world.grant(folder, world.other, ShareRole::Editor).await;
    let both = world.shares.list(owner, folder).await.expect("list");

    // Assert
    let joined = |members: &[ShareMember]| -> Vec<_> {
        members.iter().map(|member| member.joined_at).collect()
    };
    assert_eq!(joined(&alone), [None]);
    assert_eq!(joined(&both), [Some(START), Some(START)]);
    world.finish().await;
}

#[tokio::test]
async fn the_vault_root_is_shared_with_its_role_while_a_folder_inside_the_vault_is_refused() {
    // Arrange
    let mut world = World::new().await;
    let (owner, root, member) = (world.owner.account, world.owner.root, world.member);
    let vault = world.owner.folder(root, "vault").await;
    world.owner.make_vault(&world.harness, vault).await;
    let in_vault = world.owner.folder(vault, &sealed_name("inner")).await;

    // Act
    world.grant(vault, member, ShareRole::Editor).await;
    let inside = world
        .shares
        .grant(owner, in_vault, member, ShareRole::Viewer)
        .await;

    // Assert
    assert!(
        matches!(inside, Err(UserShareError::TargetNotShareable)),
        "{inside:?}"
    );
    assert_eq!(
        world.rows().await,
        [(vault, member, "editor".to_owned())],
        "ADR-021: only the vault root is shared"
    );
    world.finish().await;
}

#[tokio::test]
async fn targets_and_people_that_cannot_be_shared_are_refused_and_write_nothing() {
    // Arrange
    let mut world = World::new().await;
    let (owner, root) = (world.owner.account, world.owner.root);
    let vault = world.owner.folder(root, "vault").await;
    world.owner.make_vault(&world.harness, vault).await;
    let in_vault = world.owner.folder(vault, &sealed_name("inner")).await;
    let deleted = world.owner.folder(root, "deleted").await;
    world.owner.delete(deleted).await;
    let stranger = Owner::new(&world.harness).await;
    let foreign = stranger.folder(stranger.root, "theirs").await;
    world.set_state(world.other, "disabled").await;
    let (member, folder) = (world.member, world.folder);

    // Act
    let mut answers = Vec::new();
    for (node, person) in [
        (deleted, member),
        (foreign, member),
        (Uuid::new_v4(), member),
        (root, member),
        (in_vault, member),
        (folder, world.other),
        (folder, Uuid::new_v4()),
        (folder, owner),
    ] {
        let answer = world
            .shares
            .grant(owner, node, person, ShareRole::Editor)
            .await;
        answers.push(answer.expect_err("refused").to_string());
    }

    // Assert
    let expected = [
        UserShareError::TargetNotFound,
        UserShareError::TargetNotFound,
        UserShareError::TargetNotFound,
        UserShareError::TargetNotShareable,
        UserShareError::TargetNotShareable,
        UserShareError::MemberNotFound,
        UserShareError::MemberNotFound,
        UserShareError::MemberNotFound,
    ]
    .map(|error| error.to_string());
    assert_eq!(answers, expected);
    assert!(world.rows().await.is_empty());
    stranger.finish().await;
    world.finish().await;
}

#[tokio::test]
async fn the_member_finds_live_items_of_active_owners_newest_first() {
    // Arrange
    let mut world = World::new().await;
    let (root, member, folder) = (world.owner.root, world.member, world.folder);
    let file = world
        .owner
        .new_file(&world.harness, folder, "plan.txt")
        .await
        .node;
    let deleted = world.owner.folder(root, "deleted").await;
    world.grant(folder, member, ShareRole::Viewer).await;
    world.harness.clock.tick(Duration::from_secs(1));
    world.grant(deleted, member, ShareRole::Viewer).await;
    world.harness.clock.tick(Duration::from_secs(1));
    world.grant(file, member, ShareRole::Editor).await;
    world.owner.delete(deleted).await;

    // Act
    let received = world.received().await;
    let others = world.shares.received(world.other).await.expect("received");
    world.set_state(world.owner.account, "disabled").await;
    let while_disabled = world.received().await;

    // Assert
    let seen: Vec<_> = received
        .iter()
        .map(|share| {
            (
                share.item.id,
                share.item.kind,
                share.item.name.as_str(),
                share.item.parent_id,
                share.owner_name.as_str(),
                share.role,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                file,
                NodeKind::File,
                "plan.txt",
                None,
                "Fixture",
                ShareRole::Editor
            ),
            (
                folder,
                NodeKind::Folder,
                "holiday",
                None,
                "Fixture",
                ShareRole::Viewer
            ),
        ]
    );
    assert!(others.is_empty());
    assert!(while_disabled.is_empty());
    world.finish().await;
}

#[tokio::test]
async fn only_the_member_opens_a_share_and_nobody_after_it_ended() {
    // Arrange
    let mut world = World::new().await;
    let (owner, member, folder) = (world.owner.account, world.member, world.folder);
    world.grant(folder, member, ShareRole::Editor).await;
    let share_id = world.received().await[0].share_id;

    // Act
    let scope = world.shares.open(member, share_id).await.expect("open");
    let mut refused = vec![
        world.shares.open(world.other, share_id).await,
        world.shares.open(owner, share_id).await,
        world.shares.open(member, Uuid::new_v4()).await,
    ];
    world.set_state(owner, "disabled").await;
    refused.push(world.shares.open(member, share_id).await);
    world.set_state(owner, "active").await;
    world
        .shares
        .leave(world.other, share_id)
        .await
        .expect("leaving a foreign share changes nothing");
    let after_a_foreign_leave = world.rows().await.len();
    for _ in 0..2 {
        world.shares.end(owner, folder, member).await.expect("end");
    }
    refused.push(world.shares.open(member, share_id).await);
    world.grant(folder, member, ShareRole::Viewer).await;
    let second = world.received().await[0].share_id;
    for _ in 0..2 {
        world.shares.leave(member, second).await.expect("leave");
    }
    refused.push(world.shares.open(member, second).await);

    // Assert
    assert_eq!(
        scope,
        SharedScope::from_share(share_id, owner, member, folder, ShareRole::Editor)
    );
    for answer in &refused {
        assert!(
            matches!(answer, Err(UserShareError::NotFound)),
            "{answer:?}"
        );
    }
    assert_eq!(after_a_foreign_leave, 1);
    assert!(world.rows().await.is_empty());
    let audit = audit_rows(world.owner.probe()).await;
    let events: Vec<(&str, Option<Uuid>)> = audit
        .iter()
        .map(|(event, actor, ..)| (event.as_str(), *actor))
        .collect();
    assert_eq!(
        events,
        [
            ("share_created", Some(owner)),
            ("share_revoked", Some(owner)),
            ("share_created", Some(owner)),
            ("share_revoked", Some(member)),
        ],
        "a repeated end is not an event"
    );
    world.finish().await;
}
