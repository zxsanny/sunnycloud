//! IT-08-2 (AZ-3841 AC-2): enqueue through the effect is idempotent and skips a job whose outputs all exist.

use crate::media::effect_support::{
    Content, JPEG, Job, MP4, add_derived, current, effect, entry, jobs, run,
};
use crate::media::queue_support::Queue;

/// The same entry twice and a second revision of the content leave one job; a stills job is enqueued when only the
/// thumb exists; nothing is enqueued when every output exists; a video whose poster thumb exists gets only the
/// transcode job; a new params version enqueues a new job for the same content. One content per case; at most 4
/// jobs are ever queued, so no case turns bulk by count (threshold 5).
#[tokio::test]
async fn enqueue_is_idempotent_and_skips_the_outputs_that_exist_and_a_new_params_version_is_a_new_job()
 {
    // Arrange
    let q = Queue::new().await;
    let version_1 = current(&q);
    let once = Content::new(1, JPEG);
    let first = entry(&q, &once).await;
    let second_revision = entry(&q, &once).await;
    let thumb_only = Content::new(2, JPEG);
    add_derived(&q, &thumb_only.hash, "thumb").await;
    let thumb_only_entry = entry(&q, &thumb_only).await;
    let all_outputs = Content::new(3, JPEG);
    add_derived(&q, &all_outputs.hash, "thumb").await;
    add_derived(&q, &all_outputs.hash, "preview").await;
    let all_outputs_entry = entry(&q, &all_outputs).await;
    let poster_exists = Content::new(4, MP4);
    add_derived(&q, &poster_exists.hash, "thumb").await;
    let poster_exists_entry = entry(&q, &poster_exists).await;
    let new_version = Content::new(5, JPEG);
    add_derived(&q, &new_version.hash, "thumb").await;
    add_derived(&q, &new_version.hash, "preview").await;
    let new_version_entry = entry(&q, &new_version).await;

    // Act
    for published in [&first, &first, &second_revision] {
        run(&q, &version_1, published)
            .await
            .expect("the effect runs");
    }
    let jobs_after_the_same_entry_twice = q.count("SELECT count(*) FROM jobs").await;
    for published in [&thumb_only_entry, &all_outputs_entry, &poster_exists_entry] {
        run(&q, &version_1, published)
            .await
            .expect("the effect runs");
    }
    run(&q, &version_1, &new_version_entry)
        .await
        .expect("the effect runs at version 1");
    run(&q, &effect(&q, 2), &new_version_entry)
        .await
        .expect("the effect runs at version 2");

    // Assert
    assert_eq!(
        jobs(&q, &once.hash).await,
        [Job::new("stills", "image", 0)],
        "the same entry twice and a second revision"
    );
    assert_eq!(
        jobs_after_the_same_entry_twice, 1,
        "the same entry twice and a second revision: one job in total"
    );
    assert_eq!(
        jobs(&q, &thumb_only.hash).await,
        [Job::new("stills", "image", 0)],
        "only the thumb exists"
    );
    assert_eq!(jobs(&q, &all_outputs.hash).await, [], "every output exists");
    assert_eq!(
        jobs(&q, &poster_exists.hash).await,
        [Job::new("transcode", "video", 0)],
        "the poster thumb of a video exists"
    );
    assert_eq!(
        jobs(&q, &new_version.hash).await,
        [Job {
            params_version: 2,
            ..Job::new("stills", "image", 0)
        }],
        "a new params version"
    );
    drop(version_1);
    q.finish().await;
}
