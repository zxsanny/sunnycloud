-- The replication admin role and its functions (AZ-4518; ADR-019 row 014, decisions D16 and D24).
--
-- One replication login and one physical slot per enrolled data server. Only the NOLOGIN role
-- `sunnycloud_replication_admin` (CREATEROLE REPLICATION and nothing else) may make them, through the SECURITY DEFINER
-- functions below, which it owns. The API role `sunnycloud` may only execute them; neither it nor the migrator gains
-- CREATEROLE, REPLICATION or a membership (the API's start check refuses one, `src/shared/db/src/roles.rs`).
--
-- Run as the database superuser, idempotent, on every deploy: by the postgres image on an empty volume (this folder is
-- its initdb folder, so this file runs after 10-roles.sh), by the one-shot `db-roles` service before `migrate` on an
-- existing volume, by scripts/ci/ensure-db-roles.sh in CI and by the test cluster on each template
-- (src/shared/testdb/src/cluster.rs). No migration names the role: the migrator cannot hand a function to it.
-- Plain SQL only (no psql meta-commands): psql -f and sqlx's raw_sql both run it.
--
-- Names are built here from the data server id, never taken from the caller. They carry a tag of the database name, so
-- the logins and slots of one database (cluster-wide objects) are never swept by another one (the test cluster holds
-- many). Every function refuses to make or re-password a login while max_slot_wal_keep_size is unbounded, so an absent
-- data server can never fill the main server's disk (AZ-4518 AC-4, AC-7).
--
-- SQLSTATEs the API maps (src/components/21_data_server/src/replication/repo.rs): SCR01 the history cap is not set,
-- SCR02 the login is absent. Every other error is unexpected.
--
-- create_login, remove_login and sweep take one transaction-level advisory lock first, so they never interleave: two
-- revokes at once, or a revoke beside a sweep, would otherwise both see a login or slot and the second DROP would fail.

DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_catalog.pg_roles WHERE rolname = 'sunnycloud_replication_admin') THEN
        CREATE ROLE sunnycloud_replication_admin NOLOGIN NOSUPERUSER NOBYPASSRLS NOCREATEDB CREATEROLE REPLICATION;
    END IF;
END
$$;
ALTER ROLE sunnycloud_replication_admin NOLOGIN NOSUPERUSER NOBYPASSRLS NOCREATEDB CREATEROLE REPLICATION;

CREATE SCHEMA IF NOT EXISTS sc_replication AUTHORIZATION sunnycloud_replication_admin;
ALTER SCHEMA sc_replication OWNER TO sunnycloud_replication_admin;
REVOKE ALL ON SCHEMA sc_replication FROM PUBLIC;
GRANT USAGE ON SCHEMA sc_replication TO sunnycloud;

-- The tag of this database: six hex digits of the hash of its name.
CREATE OR REPLACE FUNCTION sc_replication.database_tag() RETURNS text
    LANGUAGE sql STABLE
    SET search_path = pg_catalog, pg_temp
    AS $$ SELECT pg_catalog.substr(pg_catalog.md5(pg_catalog.current_database()::text), 1, 6) $$;

-- `ds_repl_<tag>_<id without hyphens>` and `ds_slot_<tag>_<id>`: 47 characters, under the 63 of a name.
CREATE OR REPLACE FUNCTION sc_replication.login_name(ds uuid) RETURNS text
    LANGUAGE sql STABLE
    SET search_path = pg_catalog, pg_temp
    AS $$ SELECT 'ds_repl_' || sc_replication.database_tag() || '_' || pg_catalog.replace(ds::text, '-', '') $$;

CREATE OR REPLACE FUNCTION sc_replication.slot_name(ds uuid) RETURNS text
    LANGUAGE sql STABLE
    SET search_path = pg_catalog, pg_temp
    AS $$ SELECT 'ds_slot_' || sc_replication.database_tag() || '_' || pg_catalog.replace(ds::text, '-', '') $$;

-- The advisory lock of the functions that make or drop logins and slots.
CREATE OR REPLACE FUNCTION sc_replication.lock_key() RETURNS bigint
    LANGUAGE sql IMMUTABLE
    SET search_path = pg_catalog, pg_temp
    AS $$ SELECT 7310586453712748::bigint $$;

CREATE OR REPLACE FUNCTION sc_replication.require_cap() RETURNS void
    LANGUAGE plpgsql STABLE
    SET search_path = pg_catalog, pg_temp
AS $$
BEGIN
    IF pg_catalog.current_setting('max_slot_wal_keep_size') = '-1' THEN
        RAISE EXCEPTION 'max_slot_wal_keep_size is unbounded' USING ERRCODE = 'SCR01';
    END IF;
END
$$;

-- Ends the replication connections of one login, waiting up to 5 s for each to exit, so its slot is free to drop.
-- The role holds its logins' privileges (createrole_self_grant below), which pg_terminate_backend needs.
CREATE OR REPLACE FUNCTION sc_replication.end_connections(target text) RETURNS void
    LANGUAGE plpgsql
    SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    backend int;
BEGIN
    FOR backend IN SELECT a.pid FROM pg_catalog.pg_stat_activity a WHERE a.usename = target LOOP
        PERFORM pg_catalog.pg_terminate_backend(backend, 5000);
    END LOOP;
END
$$;

-- Creates the login (no usable password until set_verifier) and its slot, reserving history from now on. Idempotent.
-- At most 4 connections per login: a base copy takes 2, the standby 1; a data server cannot exhaust max_connections
-- through its tunnel.
CREATE OR REPLACE FUNCTION sc_replication.create_login(ds uuid) RETURNS TABLE (login text, slot text)
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp
    SET createrole_self_grant = 'inherit'
AS $$
DECLARE
    v_login text := sc_replication.login_name(ds);
    v_slot text := sc_replication.slot_name(ds);
BEGIN
    PERFORM pg_catalog.pg_advisory_xact_lock(sc_replication.lock_key());
    PERFORM sc_replication.require_cap();
    IF NOT EXISTS (SELECT FROM pg_catalog.pg_roles r WHERE r.rolname = v_login) THEN
        EXECUTE pg_catalog.format(
            'CREATE ROLE %I LOGIN REPLICATION NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE NOINHERIT CONNECTION LIMIT 4 PASSWORD NULL',
            v_login);
    END IF;
    IF NOT EXISTS (SELECT FROM pg_catalog.pg_replication_slots s WHERE s.slot_name = v_slot) THEN
        PERFORM pg_catalog.pg_create_physical_replication_slot(v_slot, true);
    END IF;
    login := v_login;
    slot := v_slot;
    RETURN NEXT;
END
$$;

-- Re-passwords an existing login from a SCRAM-SHA-256 verifier made in Rust (D21). An absent login is SCR02 and is
-- never created, so a revoked data server is never revived. Running connections stay up.
CREATE OR REPLACE FUNCTION sc_replication.set_verifier(ds uuid, verifier text) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    v_login text := sc_replication.login_name(ds);
BEGIN
    PERFORM sc_replication.require_cap();
    IF verifier IS NULL OR pg_catalog.left(verifier, 14) <> 'SCRAM-SHA-256$' THEN
        RAISE EXCEPTION 'not a SCRAM-SHA-256 verifier' USING ERRCODE = '22023';
    END IF;
    IF NOT EXISTS (SELECT FROM pg_catalog.pg_roles r WHERE r.rolname = v_login) THEN
        RAISE EXCEPTION 'replication login absent' USING ERRCODE = 'SCR02';
    END IF;
    EXECUTE pg_catalog.format('ALTER ROLE %I PASSWORD %L', v_login, verifier);
END
$$;

-- Ends the login's connections, then drops its slot and the login. A removed one is not an error.
CREATE OR REPLACE FUNCTION sc_replication.remove_login(ds uuid) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    v_login text := sc_replication.login_name(ds);
    v_slot text := sc_replication.slot_name(ds);
BEGIN
    PERFORM pg_catalog.pg_advisory_xact_lock(sc_replication.lock_key());
    PERFORM sc_replication.end_connections(v_login);
    IF EXISTS (SELECT FROM pg_catalog.pg_replication_slots s WHERE s.slot_name = v_slot) THEN
        PERFORM pg_catalog.pg_drop_replication_slot(v_slot);
    END IF;
    IF EXISTS (SELECT FROM pg_catalog.pg_roles r WHERE r.rolname = v_login) THEN
        EXECUTE pg_catalog.format('DROP ROLE %I', v_login);
    END IF;
END
$$;

-- Removes every login and slot of this database whose data server is not in `keep` (the enrolled ones, read by the API).
-- Returns how many logins and slots it removed. A NULL list removes nothing and raises: only an empty list means
-- "no data server is enrolled".
CREATE OR REPLACE FUNCTION sc_replication.sweep(keep uuid[]) RETURNS integer
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    tag text := sc_replication.database_tag();
    kept_logins text[];
    kept_slots text[];
    obj text;
    removed integer := 0;
BEGIN
    PERFORM pg_catalog.pg_advisory_xact_lock(sc_replication.lock_key());
    IF keep IS NULL THEN
        RAISE EXCEPTION 'sweep needs the list of enrolled data servers' USING ERRCODE = '22004';
    END IF;
    SELECT coalesce(pg_catalog.array_agg(sc_replication.login_name(k)), '{}'),
           coalesce(pg_catalog.array_agg(sc_replication.slot_name(k)), '{}')
      INTO kept_logins, kept_slots
      FROM pg_catalog.unnest(keep) AS k;
    FOR obj IN
        SELECT r.rolname::text FROM pg_catalog.pg_roles r
         WHERE pg_catalog.starts_with(r.rolname::text, 'ds_repl_' || tag || '_')
           AND NOT (r.rolname::text = ANY (kept_logins))
    LOOP
        PERFORM sc_replication.end_connections(obj);
        EXECUTE pg_catalog.format('DROP ROLE %I', obj);
        removed := removed + 1;
    END LOOP;
    FOR obj IN
        SELECT s.slot_name::text FROM pg_catalog.pg_replication_slots s
         WHERE s.slot_type = 'physical'
           AND pg_catalog.starts_with(s.slot_name::text, 'ds_slot_' || tag || '_')
           AND NOT (s.slot_name::text = ANY (kept_slots))
           AND NOT s.active
    LOOP
        PERFORM pg_catalog.pg_drop_replication_slot(obj);
        removed := removed + 1;
    END LOOP;
    RETURN removed;
END
$$;

ALTER FUNCTION sc_replication.database_tag() OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.login_name(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.slot_name(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.lock_key() OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.require_cap() OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.end_connections(text) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.create_login(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.set_verifier(uuid, text) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.remove_login(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION sc_replication.sweep(uuid[]) OWNER TO sunnycloud_replication_admin;

REVOKE ALL ON ALL FUNCTIONS IN SCHEMA sc_replication FROM PUBLIC;
GRANT EXECUTE ON FUNCTION sc_replication.create_login(uuid) TO sunnycloud;
GRANT EXECUTE ON FUNCTION sc_replication.set_verifier(uuid, text) TO sunnycloud;
GRANT EXECUTE ON FUNCTION sc_replication.remove_login(uuid) TO sunnycloud;
GRANT EXECUTE ON FUNCTION sc_replication.sweep(uuid[]) TO sunnycloud;
