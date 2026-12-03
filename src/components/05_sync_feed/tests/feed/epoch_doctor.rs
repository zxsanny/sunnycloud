//! AC-6 (IT-05-14): the levels of the epoch doctor check, from a marker status and the blob input.
//! Whether the volume holds blobs is an input of the judgement; its source is not specified (flagged concern).

use contracts::{Finding, FindingLevel, Marker, MarkerStatus};
use sunnycloud_sync_feed::epoch_findings;

fn levels(findings: &[Finding]) -> Vec<FindingLevel> {
    findings.iter().map(|finding| finding.level).collect()
}

#[test]
fn the_level_table_is_fail_fail_ok_ok() {
    // Arrange
    let cases = [
        (Marker::Absent, 9, true, FindingLevel::Fail),
        (Marker::Present(5), 9, true, FindingLevel::Fail),
        (Marker::Present(9), 9, true, FindingLevel::Ok),
        (Marker::Absent, 0, false, FindingLevel::Ok),
    ];

    // Act
    let judged: Vec<_> = cases
        .iter()
        .map(|(marker, db_epoch, holds_blobs, _)| {
            epoch_findings(
                MarkerStatus {
                    db_epoch: *db_epoch,
                    marker: *marker,
                },
                *holds_blobs,
            )
        })
        .collect();

    // Assert
    for (findings, (.., expected)) in judged.iter().zip(cases) {
        assert_eq!(levels(findings), vec![expected]);
    }
}

#[test]
fn only_the_failures_name_the_epoch_bump_remedy() {
    // Arrange
    let failing = MarkerStatus {
        db_epoch: 9,
        marker: Marker::Present(5),
    };
    let matching = MarkerStatus {
        db_epoch: 9,
        marker: Marker::Present(9),
    };

    // Act
    let failed = epoch_findings(failing, false);
    let passed = epoch_findings(matching, false);

    // Assert
    assert!(failed[0].remedy.contains("admin epoch-bump"));
    assert!(passed[0].remedy.is_empty());
}
