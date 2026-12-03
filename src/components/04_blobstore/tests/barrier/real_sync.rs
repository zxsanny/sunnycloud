use std::time::Duration;

use contracts::{BlobError, DurableToken};
use sunnycloud_blobstore::SyncBarrier;

use super::support::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_or_already_awaited_token_is_io_never_ok() {
    let scratch = Scratch::new();
    let barrier = SyncBarrier::new(Duration::ZERO);
    let (id, file) = scratch.file();
    let token = barrier.register(id, file);
    barrier.await_durable(token).await.expect("first await");

    let again = barrier.await_durable(token).await;
    let unknown = barrier.await_durable(DurableToken(u64::MAX)).await;

    assert!(matches!(again, Err(BlobError::Io(_))));
    assert!(matches!(unknown, Err(BlobError::Io(_))));
}
