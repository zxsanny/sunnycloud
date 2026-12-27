//! AZ-3789: the composition root built for `serve` against PostgreSQL 18 and a blob volume. AC-2 (the account
//! hook list in its documented order, each entry the owner's own hook instance).

use crate::root_support;

use sunnycloud_server::root::{
    AccountHooks, DataServers, Feed, Media, Quota, Sharing, Transfer, Tree,
};

use root_support::{Root, address};

/// 06, 21, (20 in a `vault` build), 02, 03, 08, 05, 07a: each entry is the owner's own hook instance.
#[tokio::test]
async fn hook_list_follows_the_documented_order_and_reaches_the_owners_hooks() {
    // Arrange
    let root = Root::new().await;

    // Act
    let hooks = root
        .services
        .get::<AccountHooks>()
        .await
        .expect("hook list");

    // Assert
    let services = &root.services;
    let sharing = services.get::<Sharing>().await.expect("06");
    let tree = services.get::<Tree>().await.expect("02");
    let transfer = services.get::<Transfer>().await.expect("03");
    let media = services.get::<Media>().await.expect("08");
    let feed = services.get::<Feed>().await.expect("05");
    let quota = services.get::<Quota>().await.expect("07a");
    let data_servers = services.get::<DataServers>().await.expect("21");
    let mut expected = vec![
        ("06", address(&sharing.lifecycle)),
        ("21", address(&data_servers.lending)),
    ];
    #[cfg(feature = "vault")]
    {
        let vault = services
            .get::<sunnycloud_server::root::Vault>()
            .await
            .expect("20");
        expected.push(("20", address(&vault.lifecycle)));
    }
    expected.extend([
        ("02", address(&tree.lifecycle)),
        ("03", address(&transfer.lifecycle)),
        ("08", address(&media.lifecycle)),
        ("05", address(&feed.lifecycle)),
        ("07a", address(&quota.admin)),
    ]);
    let actual: Vec<_> = hooks
        .0
        .iter()
        .map(|hook| (hook.owner, address(&hook.item)))
        .collect();
    assert_eq!(actual, expected);
    root.finish().await;
}
