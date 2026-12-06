//! The data server class in the registry (AC-2 of AZ-4516): it is served on the public listener only, under its own
//! tree, and it admits a principal no other class admits.

use sunnycloud_http_api::registry::{AuthClass, ListenerKind, production_routes};

#[test]
fn the_data_server_class_admits_nothing_any_other_class_admits() {
    // Arrange
    let others: Vec<AuthClass> = AuthClass::ALL
        .into_iter()
        .filter(|class| !matches!(class, AuthClass::DataServer | AuthClass::Public))
        .collect();

    // Act
    let overlaps: Vec<(AuthClass, bool, bool)> = others
        .iter()
        .map(|class| {
            (
                *class,
                class.loosens(AuthClass::DataServer),
                AuthClass::DataServer.loosens(*class),
            )
        })
        .collect();

    // Assert
    assert!(!others.is_empty());
    for (class, other_admits_it, it_admits_other) in overlaps {
        assert!(!other_admits_it, "{class:?} admits a data server");
        assert!(!it_admits_other, "the data server class admits {class:?}");
    }
    assert!(AuthClass::Public.loosens(AuthClass::DataServer));
}

#[test]
fn data_server_routes_are_public_listener_routes_under_their_own_tree_and_no_other_class_uses_it() {
    // Arrange
    let routes = production_routes();

    // Act
    let (own, rest): (Vec<_>, Vec<_>) = routes
        .iter()
        .map(|route| route.spec)
        .partition(|spec| spec.auth == AuthClass::DataServer);

    // Assert
    assert_eq!(
        own.len(),
        6,
        "{:?}",
        own.iter().map(|s| s.path).collect::<Vec<_>>()
    );
    for spec in &own {
        assert_eq!(spec.listener, ListenerKind::Public, "{}", spec.path);
        assert!(
            spec.path.starts_with("/api/v1/data-server/"),
            "{}",
            spec.path
        );
    }
    for spec in &rest {
        assert!(
            !spec.path.starts_with("/api/v1/data-server/"),
            "{} is not a data server operation",
            spec.path
        );
    }
}
