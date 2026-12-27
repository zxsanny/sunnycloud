//! The harness's own check, run in the `sharing` binary only (the harness file is also included by the abuse and
//! security binaries, which would otherwise run it again): each harness has its own limiter and manual clock.

use sc_ratelimit::{LimitId, Subject, Verdict};
use uuid::Uuid;

use crate::sharing::harness::Harness;

#[tokio::test]
async fn each_harness_has_its_own_limiter_driven_by_its_own_manual_clock() {
    // Arrange
    let first = Harness::new().await;
    let second = Harness::new().await;
    let link_id = Subject::Link(Uuid::new_v4());
    let limit = first.config.wrong_password_limit;

    // Act
    let verdicts: Vec<Verdict> = (0..limit)
        .map(|_| {
            first
                .limiter
                .record_failure(LimitId::SharePasswordLink, &link_id)
        })
        .collect();
    let limited = first.limiter.check(LimitId::SharePasswordLink, &link_id);
    let other = second.limiter.check(LimitId::SharePasswordLink, &link_id);
    first.clock.tick(first.config.wrong_password_window);
    let refilled = first.limiter.check(LimitId::SharePasswordLink, &link_id);

    // Assert
    assert!(matches!(verdicts.last(), Some(Verdict::Tripped { .. })));
    assert!(matches!(limited, Verdict::Limited { .. }));
    assert_eq!(other, Verdict::Allowed);
    assert_eq!(refilled, Verdict::Allowed);
    first.finish().await;
    second.finish().await;
}
