//! AC-1 to AC-5 of the health aggregation. The contributors are test contributors (IT-07-6). The checks that
//! sleep run on tokio's paused clock, so elapsed times are virtual and exact.

use crate::support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use contracts::{
    Actor, AdminError, AdminService, HealthItem, HealthReport, HealthStatus, PrincipalKind, Role,
};
use support::harness::{Harness, admin_actor, principal};
use support::health_doubles::{TestContributor, as_ports, six};
use tokio::time::Instant;
use uuid::Uuid;

const TIMEOUT_300_MS: [(&str, &str); 1] = [("SUNNYCLOUD_HEALTH_CHECK_TIMEOUT", "300ms")];

fn operator_report(report: Result<HealthReport, AdminError>) -> Vec<(String, HealthItem)> {
    report.expect("the operator may read the health").items
}

fn named<'a>(items: &'a [(String, HealthItem)], name: &str) -> &'a HealthItem {
    &items
        .iter()
        .find(|(item_name, _)| item_name == name)
        .unwrap_or_else(|| panic!("{name} is missing from {items:?}"))
        .1
}

fn is_ok(items: &[(String, HealthItem)]) -> bool {
    items
        .iter()
        .all(|(_, item)| item.status == HealthStatus::Ok)
}

/// `every_contributor_is_reported_by_name_and_the_report_is_not_ok`, `a_report_of_healthy_contributors_is_ok`,
/// `a_sleeping_contributor_is_down_and_timed_out_and_the_others_are_kept`,
/// `several_sleeping_contributors_are_bounded_together_not_one_after_another`,
/// `a_contributor_that_answers_within_the_timeout_is_not_cut_short`,
/// `an_unset_timeout_still_bounds_a_sleeping_contributor`,
/// `a_failing_contributor_is_down_under_its_name_and_the_others_are_kept` and
/// `a_degraded_contributor_shows_degraded`: eight services with their own contributors and timeout over one
/// database; the checks that sleep run one after another on a paused clock that is resumed after each.
#[tokio::test]
async fn the_health_report_names_every_contributor_and_bounds_sleeping_and_failing_ones() {
    // Arrange
    let harness = Harness::new().await;
    let six_listed = six();
    let healthy = vec![
        TestContributor::answering("database", HealthStatus::Ok, ""),
        TestContributor::answering("scrub", HealthStatus::Ok, ""),
    ];
    let mut with_sleeper = six();
    with_sleeper.push(TestContributor::sleeping("sleeper", Duration::from_secs(5)));
    let several_sleeping = vec![
        TestContributor::sleeping("first", Duration::from_secs(5)),
        TestContributor::sleeping("second", Duration::from_secs(5)),
        TestContributor::sleeping("third", Duration::from_secs(5)),
    ];
    let in_time = vec![TestContributor::sleeping(
        "slow but in time",
        Duration::from_millis(299),
    )];
    let unset_timeout = vec![
        TestContributor::answering("database", HealthStatus::Ok, ""),
        TestContributor::sleeping("sleeper", Duration::from_secs(3600)),
    ];
    let mut with_flaky = six();
    with_flaky.insert(2, TestContributor::panicking("flaky"));
    let degraded = vec![
        TestContributor::answering("database", HealthStatus::Ok, ""),
        TestContributor::answering(
            "blob volume",
            HealthStatus::Degraded,
            "2 GiB above the floor",
        ),
    ];
    let services = [
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&six_listed))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&healthy))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&with_sleeper))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&several_sleeping))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&in_time))
            .await,
        harness
            .service_with_health(&[], as_ports(&unset_timeout))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&with_flaky))
            .await,
        harness
            .service_with_health(&TIMEOUT_300_MS, as_ports(&degraded))
            .await,
    ];

    // Act
    let [
        six_service,
        healthy_service,
        sleeper_service,
        several_service,
        in_time_service,
        unset_service,
        flaky_service,
        degraded_service,
    ] = &services;
    let six_items = operator_report(six_service.health(&Actor::Operator).await);
    let healthy_items = operator_report(healthy_service.health(&Actor::Operator).await);
    tokio::time::pause();
    let started = Instant::now();
    let sleeper_items = operator_report(sleeper_service.health(&Actor::Operator).await);
    let sleeper_elapsed = started.elapsed();
    tokio::time::resume();
    tokio::time::pause();
    let started = Instant::now();
    let several_items = operator_report(several_service.health(&Actor::Operator).await);
    let several_elapsed = started.elapsed();
    tokio::time::resume();
    tokio::time::pause();
    let in_time_items = operator_report(in_time_service.health(&Actor::Operator).await);
    tokio::time::resume();
    tokio::time::pause();
    let started = Instant::now();
    let unset_items = operator_report(unset_service.health(&Actor::Operator).await);
    let unset_elapsed = started.elapsed();
    tokio::time::resume();
    let flaky_items = operator_report(flaky_service.health(&Actor::Operator).await);
    let degraded_items = operator_report(degraded_service.health(&Actor::Operator).await);

    // Assert
    let expected = [
        ("database", HealthStatus::Ok, "reachable"),
        (
            "blob volume",
            HealthStatus::Degraded,
            "below the free floor",
        ),
        ("master key", HealthStatus::Ok, "loaded"),
        ("scrub", HealthStatus::Ok, "last run clean"),
        ("dead jobs", HealthStatus::Down, "3 dead jobs"),
        ("janitor lag", HealthStatus::Ok, "on time"),
    ];
    let expected: Vec<(String, HealthItem)> = expected
        .into_iter()
        .map(|(name, status, detail)| (name.to_owned(), HealthItem::new(status, detail)))
        .collect();
    assert_eq!(six_items, expected, "every contributor is reported by name");
    assert!(!is_ok(&six_items), "the report of six is not ok");

    assert_eq!(healthy_items.len(), 2, "healthy contributors");
    assert!(is_ok(&healthy_items), "healthy contributors are ok");

    let sleeper = named(&sleeper_items, "sleeper");
    assert_eq!(sleeper.status, HealthStatus::Down, "a sleeping contributor");
    assert!(
        sleeper.detail.contains("timed out"),
        "a sleeping contributor: {sleeper:?}"
    );
    assert_eq!(
        sleeper_items.len(),
        7,
        "a sleeping contributor: the others are kept"
    );
    assert_eq!(
        named(&sleeper_items, "blob volume").status,
        HealthStatus::Degraded,
        "a sleeping contributor: blob volume"
    );
    assert_eq!(
        named(&sleeper_items, "database").status,
        HealthStatus::Ok,
        "a sleeping contributor: database"
    );
    assert_eq!(
        named(&sleeper_items, "dead jobs").detail,
        "3 dead jobs",
        "a sleeping contributor: dead jobs"
    );
    assert!(
        sleeper_elapsed < Duration::from_millis(500),
        "a sleeping contributor: {sleeper_elapsed:?}"
    );

    assert!(
        several_items
            .iter()
            .all(|(_, item)| item.status == HealthStatus::Down),
        "several sleeping contributors are all down"
    );
    assert_eq!(several_items.len(), 3, "several sleeping contributors");
    assert!(
        several_elapsed < Duration::from_millis(600),
        "several sleeping contributors are bounded together: {several_elapsed:?}"
    );

    assert_eq!(
        named(&in_time_items, "slow but in time").status,
        HealthStatus::Ok,
        "a contributor within the timeout is not cut short"
    );

    assert_eq!(
        named(&unset_items, "sleeper").status,
        HealthStatus::Down,
        "an unset timeout still bounds a sleeper"
    );
    assert_eq!(
        named(&unset_items, "database").status,
        HealthStatus::Ok,
        "an unset timeout: database"
    );
    assert!(
        unset_elapsed < Duration::from_secs(3600),
        "an unset timeout: {unset_elapsed:?}"
    );

    let names: Vec<&str> = flaky_items.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "database",
            "blob volume",
            "flaky",
            "master key",
            "scrub",
            "dead jobs",
            "janitor lag"
        ],
        "a failing contributor: the names"
    );
    let flaky = named(&flaky_items, "flaky");
    assert_eq!(flaky.status, HealthStatus::Down, "a failing contributor");
    assert_eq!(flaky.detail, "check failed", "a failing contributor");
    assert_eq!(
        named(&flaky_items, "master key").status,
        HealthStatus::Ok,
        "a failing contributor: master key"
    );
    assert_eq!(
        named(&flaky_items, "scrub").detail,
        "last run clean",
        "a failing contributor: scrub"
    );

    assert_eq!(
        named(&degraded_items, "blob volume"),
        &HealthItem::new(HealthStatus::Degraded, "2 GiB above the floor"),
        "a degraded contributor"
    );
    assert!(!is_ok(&degraded_items), "a degraded report is not ok");
    drop(services);
    harness.finish().await;
}

#[tokio::test]
async fn a_user_session_and_an_admin_device_token_are_forbidden_and_no_check_runs() {
    // Arrange
    let contributors = six();
    let harness = Harness::with_health(&TIMEOUT_300_MS, as_ports(&contributors)).await;
    let account = Uuid::new_v4();
    let callers = [
        Actor::Admin(principal(account, PrincipalKind::Session, Role::User)),
        Actor::Admin(principal(account, PrincipalKind::Device, Role::Admin)),
    ];

    for caller in callers {
        // Act
        let result = harness.service.health(&caller).await;

        // Assert
        assert!(matches!(result, Err(AdminError::Forbidden)), "{result:?}");
    }
    for contributor in &contributors {
        assert_eq!(contributor.calls.load(Ordering::SeqCst), 0);
    }
    harness.finish().await;
}

#[tokio::test]
async fn an_admin_session_and_the_operator_are_accepted_and_each_call_runs_every_check() {
    // Arrange
    let contributors = six();
    let harness = Harness::with_health(&TIMEOUT_300_MS, as_ports(&contributors)).await;
    let admin = admin_actor(Uuid::new_v4());

    for caller in [&admin, &Actor::Operator] {
        // Act
        let items = operator_report(harness.service.health(caller).await);

        // Assert
        assert_eq!(items.len(), 6);
    }
    for contributor in &contributors {
        assert_eq!(contributor.calls.load(Ordering::SeqCst), 2);
    }
    harness.finish().await;
}
