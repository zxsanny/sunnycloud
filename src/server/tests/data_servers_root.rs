//! AZ-4521 AC-2 and AC-3 on the main server: 21's main server side is built from the root on an installation with no
//! data server and no data server setting; its health item is in the list and reports nothing wrong, and the
//! rotation gate lets the configured key start.

use crate::root_support;

use sc_observability::{HealthContributor, HealthStatus};
use sunnycloud_data_server::check_current_key;
use sunnycloud_server::root::{DataServers, HealthContributors};

use root_support::{Root, address};

#[tokio::test]
async fn with_no_data_server_the_main_side_is_built_quiet_and_the_key_starts() {
    // Arrange
    let root = Root::new().await;
    let services = &root.services;

    // Act
    let data_servers = services.get::<DataServers>().await.expect("21 main side");
    let health = services
        .get::<HealthContributors>()
        .await
        .expect("health list");
    let gate = check_current_key(data_servers.key_delivery.as_ref(), 1).await;
    let item = data_servers.health.check().await;

    // Assert
    let names: Vec<&str> = health.0.iter().map(|item| item.name()).collect();
    assert_eq!(names.last(), Some(&"data_servers"), "{names:?}");
    assert_eq!(
        address(health.0.last().expect("item")),
        address(&data_servers.health),
        "the board the routes use"
    );
    assert_eq!(item.status, HealthStatus::Ok, "{}", item.detail);
    assert!(gate.is_ok(), "{gate:?}");
    assert!(!data_servers.database_address.is_empty());
    let routes = data_servers.services();
    assert_eq!(address(&routes.status_board), address(&data_servers.board));
    drop((data_servers, health, routes));
    root.finish().await;
}
