//! IT-06-9 constant-work lookup (AZ-3698 AC-4, AC-6): the statement log of
//! `open` in the five not-found cases is the same (the lookup by `token_hash`, then the two primary-key target
//! reads), and so is that of `authorize_content` (the lookup, then its one target read; AZ-3700) and that of
//! `authorize_derived`, which runs the same statements as `authorize_content` (AZ-4310 AC-3).

use contracts::{PublicShareError, PublicShareService, ShareOpen};
use sc_ids::RawToken;
use sc_testdb::statements::StatementLog;
use sunnycloud_sharing::PgShareService;

use crate::sharing::harness::Harness;
use crate::sharing::visitor_support::{VISITOR, cases, malformed_tokens, unknown_token};

/// The data statements of one `open`, with its answer.
async fn logged_open(
    shares: &PgShareService,
    log: &StatementLog,
    token: &RawToken,
) -> (ShareOpen, Vec<String>) {
    log.take();
    let answer = shares.open(token, None, VISITOR).await.expect("open");
    (answer, log.take_data_statements())
}

#[tokio::test]
async fn the_five_not_found_cases_run_the_same_statements_as_each_other() {
    // Arrange
    let harness = Harness::new().await;
    let cases = cases(&harness).await;
    let log = StatementLog::install();
    let (unknown, [empty, long, non_ascii]) = (unknown_token(), malformed_tokens());
    let dead = [
        &unknown,
        &cases.expired,
        &cases.revoked,
        &cases.tombstoned,
        &cases.purged,
        &cases.expired_password,
        &empty,
        &long,
        &non_ascii,
    ];

    // Act
    let mut logged = Vec::new();
    for token in dead {
        logged.push(logged_open(&cases.shares, &log, token).await);
    }
    let (live_answer, live) = logged_open(&cases.shares, &log, &cases.live).await;

    // Assert
    let (_, reference) = &logged[0];
    assert_eq!(reference.len(), 3, "{reference:#?}");
    assert!(reference[0].contains("FROM share_links WHERE token_hash = $1"));
    assert!(reference[1].contains("WHERE n.id = $1 AND n.account_id = $2"));
    assert!(reference[2].contains("WHERE n.id = $1 AND n.account_id = $2"));
    for (answer, statements) in &logged {
        assert_eq!(*answer, ShareOpen::NotFound);
        assert_eq!(statements, reference);
    }
    assert!(matches!(live_answer, ShareOpen::Available { .. }));
    // A live target adds 02's ancestor walk inside each of the same two reads (a discovery of AZ-3698).
    assert_eq!(live.len(), 5, "{live:#?}");
    let live_without_ancestor_walk: Vec<String> = live
        .into_iter()
        .filter(|sql| !sql.starts_with("WITH RECURSIVE chain"))
        .collect();
    assert_eq!(&live_without_ancestor_walk, reference);
    drop(cases);
    harness.finish().await;
}

#[tokio::test]
async fn the_not_found_cases_of_authorize_content_run_the_same_statements_as_each_other() {
    // Arrange
    let harness = Harness::new().await;
    let cases = cases(&harness).await;
    let log = StatementLog::install();
    let (unknown, [empty, long, non_ascii]) = (unknown_token(), malformed_tokens());
    let dead = [
        &unknown,
        &cases.expired,
        &cases.revoked,
        &cases.tombstoned,
        &cases.purged,
        &cases.expired_password,
        &empty,
        &long,
        &non_ascii,
    ];

    // Act
    let mut logged = Vec::new();
    for token in dead {
        log.take();
        let answer = cases
            .shares
            .authorize_content(token, None, VISITOR, true)
            .await;
        logged.push((answer, log.take_data_statements()));
    }

    // Assert
    let (_, reference) = &logged[0];
    assert_eq!(reference.len(), 2, "{reference:#?}");
    assert!(reference[0].contains("FROM share_links WHERE token_hash = $1"));
    assert!(reference[1].contains("WHERE n.id = $1 AND n.account_id = $2"));
    for (answer, statements) in &logged {
        assert!(
            matches!(answer, Err(PublicShareError::NotFound)),
            "{answer:?}"
        );
        assert_eq!(statements, reference, "no audit write for a refused call");
    }
    drop(cases);
    harness.finish().await;
}

#[tokio::test]
async fn the_not_found_cases_of_authorize_derived_run_the_statements_of_authorize_content() {
    // Arrange
    let harness = Harness::new().await;
    let cases = cases(&harness).await;
    let log = StatementLog::install();
    let (unknown, [empty, long, non_ascii]) = (unknown_token(), malformed_tokens());
    let dead = [
        &unknown,
        &cases.expired,
        &cases.revoked,
        &cases.tombstoned,
        &cases.purged,
        &cases.expired_password,
        &empty,
        &long,
        &non_ascii,
    ];
    log.take();
    let content = cases
        .shares
        .authorize_content(&unknown, None, VISITOR, true)
        .await;
    let content_statements = log.take_data_statements();

    // Act
    let mut logged = Vec::new();
    for token in dead {
        log.take();
        let answer = cases.shares.authorize_derived(token, None, VISITOR).await;
        logged.push((answer, log.take_data_statements()));
    }

    // Assert
    assert!(matches!(content, Err(PublicShareError::NotFound)));
    assert_eq!(content_statements.len(), 2, "{content_statements:#?}");
    for (answer, statements) in &logged {
        assert!(
            matches!(answer, Err(PublicShareError::NotFound)),
            "{answer:?}"
        );
        assert_eq!(
            statements, &content_statements,
            "no audit write, no other read"
        );
    }
    drop(cases);
    harness.finish().await;
}
