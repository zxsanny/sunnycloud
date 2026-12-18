-- Owner: components/21_data_server (domain word dataserver, ADR-019, additive). AZ-4520: the last status each data
-- server reported, so the admin sees whole-site status on the main server (S1-4). Ids and counts only, never a file
-- name. A NULL figure could not be read on the data server; status_reported_at is NULL until its first report. The
-- alarms in force travel as three arrays of the same length: code, start time and count. status_release_differs_since
-- is when the data server's reported release first differed from the main server's, cleared when they match.
ALTER TABLE data_servers
    ADD COLUMN status_reported_at timestamptz,
    ADD COLUMN status_as_of timestamptz,
    ADD COLUMN status_files_missing bigint,
    ADD COLUMN status_bytes_missing bigint,
    ADD COLUMN status_waiting_for_key bigint,
    ADD COLUMN status_lag_seconds bigint,
    ADD COLUMN status_space_used bigint,
    ADD COLUMN status_space_limit bigint,
    ADD COLUMN status_release text,
    ADD COLUMN status_release_differs_since timestamptz,
    ADD COLUMN status_alarm_codes text[] NOT NULL DEFAULT '{}',
    ADD COLUMN status_alarm_since timestamptz[] NOT NULL DEFAULT '{}',
    ADD COLUMN status_alarm_counts bigint[] NOT NULL DEFAULT '{}',
    ADD CONSTRAINT data_servers_status_shape_check CHECK (
        cardinality(status_alarm_codes) = cardinality(status_alarm_since)
        AND cardinality(status_alarm_codes) = cardinality(status_alarm_counts)
        AND cardinality(status_alarm_codes) <= 32
        AND 0 <= ALL (status_alarm_counts)
        AND coalesce(status_files_missing, 0) >= 0 AND coalesce(status_bytes_missing, 0) >= 0
        AND coalesce(status_waiting_for_key, 0) >= 0 AND coalesce(status_lag_seconds, 0) >= 0
        AND coalesce(status_space_used, 0) >= 0 AND coalesce(status_space_limit, 0) >= 0
        AND (status_release IS NULL OR length(status_release) BETWEEN 1 AND 64)
    );
