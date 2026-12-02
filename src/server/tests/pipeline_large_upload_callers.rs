//! AZ-3655 (E-22/p03), flow F4, AC-6: every F4 operation has a production caller and both janitors are scheduled.
//! A source-text check of the files that call or register the operations. The ports bound in the composition root
//! (`server/src/root/domain.rs`) are not matched by text: a binding there is proven by the request path that needs
//! it, over the real binary, in `pipeline_large_upload.rs` (the transfer-side quota reserve, the feed stamp and
//! notifier, the tree commit, the blob writer), `pipeline_large_upload_account.rs` (the account guard, the commit
//! effects) and the tree-side quota ledger in `pipeline_support/tree.rs` (`assert_quota_settled`, used by the
//! small-batch tests).

mod pipeline_support;
mod root_support;
mod serve_support;

use pipeline_support::wiring::{Caller, missing_callers};

/// The F4 joins: each operation, the non-test file that calls or registers it, and what that file must contain.
const CALLERS: &[Caller] = &[
    (
        "UploadService::{start_upload, put_block, get_upload, abort_upload} from the upload routes",
        "components/11_http_api/src/registry/transfer/uploads.rs",
        &[
            ".start_upload(user.account, request)",
            ".put_block(user.account, upload, index, hash, byte_stream(body), length)",
            ".get_upload(user.account, upload)",
            ".abort_upload(user.account, upload)",
        ],
    ),
    (
        "CommitService::commit_upload from the commit route",
        "components/11_http_api/src/registry/transfer/commits.rs",
        &[".commit_upload(actor(&user), request)"],
    ),
    (
        "TreeCommit::publish with the blob effect and the injected effects",
        "components/03_transfer/src/commit.rs",
        &[
            "let effect = BlobCommitEffect {",
            "vec![Arc::new(effect)]",
            "effects.extend(self.commit_effects.iter().cloned())",
            ".publish(actor, vec![entry], effects, now)",
        ],
    ),
    (
        "QuotaLedger::reserve and BlobWriter::create (`create_file`) at the start",
        "components/03_transfer/src/upload.rs",
        &[
            ".reserve(tx, account, request.declared_size)",
            "self.writer.create_file(plan, size, true)",
        ],
    ),
    (
        "BlobWriter::write_block for a block",
        "components/03_transfer/src/put_block.rs",
        &[".write_block(handle, index, block.into())"],
    ),
    (
        "BlobWriter::write_complete (the one-request path of 03)",
        "components/03_transfer/src/stage.rs",
        &[".write_complete(account, size, one_chunk(bytes))"],
    ),
    (
        "AccountGuard::ensure_active first, FeedStamp::stamp last, FeedNotifier::notify after COMMIT",
        "components/02_tree/src/publish.rs",
        &[
            ".ensure_active(tx, account)",
            "self.stamp.stamp(tx, account, touched)",
            "self.notifier.notify(account, seq)",
        ],
    ),
    (
        "QuotaLedger::{adjust_used, release_reservation} in the commit",
        "components/02_tree/src/publish_usage.rs",
        &[
            ".adjust_used(tx, account, usage.delta)",
            ".release_reservation(tx, account, entry.revision.reserved_bytes)",
        ],
    ),
    (
        "the media effect and the scheduler registrations of SessionReaper and OrphanSweeper",
        "server/src/root/lists.rs",
        &[
            "MediaEnqueueEffect::new(",
            "Arc::new(SessionReaper::new(transfer.service.clone()))",
            "OrphanSweeper::new(&blobs.config",
            "every(Arc::new(orphans), blobs.config.orphan_sweep_interval)",
        ],
    ),
    (
        "the routes bound to the upload service",
        "server/src/root/api.rs",
        &[
            "uploads: transfer.service.clone()",
            "commits: transfer.service.clone()",
        ],
    ),
];

#[test]
fn ac6_every_f4_operation_has_a_production_caller_and_both_janitors_are_scheduled() {
    // Arrange
    let callers = CALLERS;

    // Act
    let missing = missing_callers(callers);

    // Assert
    assert!(missing.is_empty(), "{missing:#?}");
}
