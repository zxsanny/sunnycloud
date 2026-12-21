-- Owner: components/04_blobstore. The most the files of one server may take together, set by an administrator
-- (AZ-4735). data_server_id NULL is the main server; a server without a row has no limit but its disk. A data server
-- reads its own row from its replica of this database. Installation-level: row-level security is ENABLE, no FORCE,
-- with a system-scope-only policy, so a request in an account's scope sees no row.
CREATE TABLE server_space_limits (
    data_server_id uuid,
    limit_bytes bigint NOT NULL,
    CONSTRAINT server_space_limits_server_key UNIQUE NULLS NOT DISTINCT (data_server_id),
    CONSTRAINT server_space_limits_data_server_id_fkey FOREIGN KEY (data_server_id)
        REFERENCES data_servers (id) ON DELETE CASCADE,
    CONSTRAINT server_space_limits_bytes_check CHECK (limit_bytes >= 0)
);

ALTER TABLE server_space_limits ENABLE ROW LEVEL SECURITY;

CREATE POLICY server_space_limits_system ON server_space_limits USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON server_space_limits TO sunnycloud;
