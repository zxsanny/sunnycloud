-- Restores the earlier event check. Rows already written as `blob_repaired` stay (the audit log is append only), so
-- the restored check does not validate existing rows; it holds for every new row.
ALTER TABLE audit_log
    DROP CONSTRAINT audit_log_event_check,
    ADD CONSTRAINT audit_log_event_check CHECK (event IN (
        'sign_in', 'device_approved', 'device_revoked', 'session_revoked', 'refresh_reuse',
        'share_created', 'share_revoked', 'share_accessed', 'admin_action', 'account_deleted',
        'abuse_trip', 'vault_failure', 'scrub_mismatch', 'scrub_summary'
    )) NOT VALID;
