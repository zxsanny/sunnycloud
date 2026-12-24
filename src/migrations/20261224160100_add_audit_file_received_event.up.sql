-- Owner: shared/audit, for components/06_sharing (ADR-027, additive). A file received through an upload link is audited
-- as `file_received`: subject the link, the sender's address, detail the account, file and revision ids.
ALTER TABLE audit_log
    DROP CONSTRAINT audit_log_event_check,
    ADD CONSTRAINT audit_log_event_check CHECK (event IN (
        'sign_in', 'device_approved', 'device_revoked', 'session_revoked', 'refresh_reuse',
        'share_created', 'share_revoked', 'share_accessed', 'admin_action', 'account_deleted',
        'abuse_trip', 'vault_failure', 'scrub_mismatch', 'scrub_summary', 'blob_repaired', 'file_received'
    ));
