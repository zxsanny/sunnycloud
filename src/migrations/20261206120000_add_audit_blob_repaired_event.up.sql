-- Owner: shared/audit, for components/21_data_server (AZ-4515, additive). A damaged or missing file of the main
-- server replaced by a data server's verified copy is audited as `blob_repaired` (subject the blob, detail the data
-- server id; ids only). The event check is swapped in one statement, as the audit_log table migration asks.
ALTER TABLE audit_log
    DROP CONSTRAINT audit_log_event_check,
    ADD CONSTRAINT audit_log_event_check CHECK (event IN (
        'sign_in', 'device_approved', 'device_revoked', 'session_revoked', 'refresh_reuse',
        'share_created', 'share_revoked', 'share_accessed', 'admin_action', 'account_deleted',
        'abuse_trip', 'vault_failure', 'scrub_mismatch', 'scrub_summary', 'blob_repaired'
    ));
