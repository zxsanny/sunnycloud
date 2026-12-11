//! The settings (AC-5).

use super::*;

const NOTHING: SettingsPatch = SettingsPatch {
    bandwidth_limit: None,
    hash_throttle: None,
    autostart: None,
    tray: None,
};

impl<F> Daemon<F> {
    fn pace(&self) -> Pace {
        let paces = self.server.extras.paces.lock().expect("paces");
        *paces.last().expect("a pace")
    }
}

#[tokio::test]
async fn a_valid_patch_is_applied_at_once_answered_and_kept() {
    // Arrange
    let daemon = daemon().await;
    let before = daemon.pace();
    let patch = SettingsPatch {
        bandwidth_limit: Some(500),
        hash_throttle: Some(1.0),
        autostart: Some(true),
        tray: Some(false),
    };

    // Act
    let applied = daemon.control.set_settings(patch).await;
    let pace = daemon.pace();
    let read = daemon.control.get_settings().await;
    let stored = super::super::Stored::load(&daemon.index).expect("stored");

    // Assert
    let expected = Settings {
        bandwidth_limit: 500,
        hash_throttle: 1.0,
        autostart: true,
        tray: false,
    };
    assert_eq!(applied, Ok(expected.clone()));
    assert_eq!(read, Ok(expected.clone()));
    assert_eq!(stored.view(true), expected);
    assert!(daemon.autostart.on.load(Ordering::SeqCst));
    assert_eq!((before.bytes_per_second, before.hash_cpu_share), (0, 25));
    assert_eq!((pace.bytes_per_second, pace.hash_cpu_share), (500_000, 100));
}

#[tokio::test]
async fn a_patch_with_one_bad_value_changes_nothing() {
    // Arrange
    let daemon = daemon().await;
    let before = daemon.control.get_settings().await;
    let shares = [0.0, -1.0, 1.5, f64::NAN, f64::INFINITY];
    let bad = shares.map(|share| SettingsPatch {
        bandwidth_limit: Some(500),
        hash_throttle: Some(share),
        autostart: Some(true),
        tray: Some(false),
    });

    for patch in bad {
        // Act
        let refused = daemon.control.set_settings(patch).await;

        // Assert
        let key = "hash_throttle".to_owned();
        assert_eq!(refused, Err(ControlError::SettingInvalid { key }));
        assert_eq!(daemon.control.get_settings().await, before);
        assert!(!daemon.autostart.on.load(Ordering::SeqCst));
        assert_eq!(daemon.pace().bytes_per_second, 0);
    }
}

#[tokio::test]
async fn when_the_system_refuses_the_autostart_the_rest_is_not_applied_either() {
    // Arrange
    let daemon = daemon().await;
    daemon.autostart.refuses.store(true, Ordering::SeqCst);
    let patch = SettingsPatch {
        bandwidth_limit: Some(500),
        autostart: Some(true),
        ..NOTHING
    };

    // Act
    let refused = daemon.control.set_settings(patch).await;

    // Assert
    assert!(matches!(refused, Err(ControlError::Internal { .. })));
    let settings = daemon.control.get_settings().await.expect("settings");
    assert_eq!((settings.bandwidth_limit, settings.autostart), (0, false));
}
