-- Drops only the last reports: each data server reports again within a minute.
ALTER TABLE data_servers
    DROP CONSTRAINT data_servers_status_shape_check,
    DROP COLUMN status_alarm_counts,
    DROP COLUMN status_alarm_since,
    DROP COLUMN status_alarm_codes,
    DROP COLUMN status_release_differs_since,
    DROP COLUMN status_release,
    DROP COLUMN status_space_limit,
    DROP COLUMN status_space_used,
    DROP COLUMN status_lag_seconds,
    DROP COLUMN status_waiting_for_key,
    DROP COLUMN status_bytes_missing,
    DROP COLUMN status_files_missing,
    DROP COLUMN status_as_of,
    DROP COLUMN status_reported_at;
