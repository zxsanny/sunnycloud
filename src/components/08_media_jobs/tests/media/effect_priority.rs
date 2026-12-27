//! IT-08-3 (AZ-3841 AC-3): bulk priority from the import hint and from the account's queued jobs (threshold 5).
//! The limit of the counting probe (threshold + 1) is pinned by the planner's unit test.

use contracts::PublishedEntry;
use media_api::Priority;
use media_shared::types::JobKind;

use crate::media::effect_support::{
    Content, JPEG, Job, MP4, current, effect, entry, entry_of, jobs, jobs_of, run,
};
use crate::media::queue_support::Queue;

/// Entries with the import hint are bulk; the entry planned with more than the threshold queued is bulk and other
/// accounts are not. The threshold scenario runs first, on an account with exactly 5 queued jobs; the import-hint
/// entries use their own content hashes, so no case sees the jobs of another.
#[tokio::test]
async fn bulk_priority_follows_the_import_hint_and_the_queued_count_of_the_account_only() {
    // Arrange
    let q = Queue::new().await;
    let (other_account, _) = q.second_account().await;
    q.add_many(JobKind::Stills, 100, 5, Priority::Interactive)
        .await;
    let sixth = entry(&q, &Content::new(1, JPEG)).await;
    let seventh = entry(&q, &Content::new(2, JPEG)).await;
    let other_queued = entry_of(&q, other_account, &Content::new(200, JPEG)).await;
    let other = entry_of(&q, other_account, &Content::new(3, JPEG)).await;
    let other_effect = effect(&q, 1);
    run(&q, &other_effect, &other_queued)
        .await
        .expect("the other account's first job");
    let hinted_effect = current(&q);
    let photo = PublishedEntry {
        import_hint: true,
        ..entry(&q, &Content::new(11, JPEG)).await
    };
    let video = PublishedEntry {
        import_hint: true,
        ..entry(&q, &Content::new(12, MP4)).await
    };

    // Act
    let effect = current(&q);
    run(&q, &effect, &sixth).await.expect("sixth entry");
    run(&q, &effect, &seventh).await.expect("seventh entry");
    run(&q, &other_effect, &other)
        .await
        .expect("other account's entry");
    for published in [&photo, &video] {
        run(&q, &hinted_effect, published)
            .await
            .expect("the effect runs");
    }

    // Assert
    assert_eq!(
        jobs(&q, &sixth.content_hash).await,
        [Job::new("stills", "image", 0)],
        "the sixth entry is interactive"
    );
    assert_eq!(
        jobs(&q, &seventh.content_hash).await,
        [Job::new("stills", "image", 1)],
        "the seventh entry is bulk"
    );
    assert_eq!(
        jobs_of(&q, other_account, &other.content_hash).await,
        [Job::new("stills", "image", 0)],
        "the other account is not bulk"
    );
    assert_eq!(
        jobs(&q, &photo.content_hash).await,
        [Job::new("stills", "image", 1)],
        "an import-hint photo is bulk"
    );
    assert_eq!(
        jobs(&q, &video.content_hash).await,
        [
            Job::new("poster", "video", 1),
            Job::new("transcode", "video", 1)
        ],
        "an import-hint video is bulk"
    );
    drop((effect, hinted_effect, other_effect));
    q.finish().await;
}
