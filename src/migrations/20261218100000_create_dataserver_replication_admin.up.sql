-- Owner: components/21_data_server (domain word dataserver, ADR-019, additive). Decision D16 (2026-12-05, "New narrow
-- role"): a NOLOGIN role sunnycloud_replication_admin with only CREATEROLE REPLICATION owns SECURITY DEFINER functions
-- that create, re-password, remove and sweep replication logins and slots. The API role (sunnycloud) calls these
-- functions and can neither CREATE ROLE nor REPLICATION itself (ADR-014). Each function builds the login and slot
-- names from the data server id and takes the password only as a SCRAM verifier made in Rust; it refuses while
-- max_slot_wal_keep_size is unbounded. The PostgreSQL 16+ rule that a CREATEROLE role alters or drops only roles it
-- has ADMIN OPTION on protects every other role.

-- The role; on an empty volume 10-roles.sh creates it, so this is idempotent for new installs and additive for
-- existing ones.
DO $$ BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'sunnycloud_replication_admin') THEN
        CREATE ROLE sunnycloud_replication_admin NOLOGIN NOSUPERUSER NOBYPASSRLS NOCREATEDB CREATEROLE REPLICATION;
    END IF;
END $$;

-- The login name and slot name from a data server's UUID (lowercase, no hyphens, prefixed).
CREATE OR REPLACE FUNCTION ds_repl_login_name(ds_id uuid) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$ SELECT 'ds_repl_' || replace(ds_id::text, '-', '') $$;

CREATE OR REPLACE FUNCTION ds_repl_slot_name(ds_id uuid) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$ SELECT 'ds_slot_' || replace(ds_id::text, '-', '') $$;

-- Create one replication login (without a usable password) and its slot. Idempotent. Refuses while
-- max_slot_wal_keep_size is unbounded (the calling code checks before, but the function enforces it too).
CREATE OR REPLACE FUNCTION ds_repl_create(ds_id uuid)
    RETURNS TABLE(login_name text, slot_name text)
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    v_login text := ds_repl_login_name(ds_id);
    v_slot  text := ds_repl_slot_name(ds_id);
    v_cap   text;
BEGIN
    -- Refuse while unbounded.
    SHOW max_slot_wal_keep_size INTO v_cap;
    IF v_cap = '-1' THEN
        RAISE EXCEPTION 'max_slot_wal_keep_size is unbounded; set it before creating replication slots';
    END IF;

    -- Login (NOLOGIN until set_verifier gives it a password; REPLICATION to use the slot).
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = v_login) THEN
        EXECUTE format('CREATE ROLE %I LOGIN REPLICATION NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE PASSWORD NULL', v_login);
        -- The replication admin has ADMIN OPTION by virtue of being the creator (PG 16+).
    END IF;

    -- Slot.
    IF NOT EXISTS (SELECT FROM pg_replication_slots WHERE slot_name = v_slot) THEN
        PERFORM pg_create_physical_replication_slot(v_slot);
    END IF;

    RETURN QUERY SELECT v_login, v_slot;
END;
$$;

-- Re-password an existing login from a SCRAM verifier. An absent login (never created, or removed at revoke) raises
-- an exception so the caller returns LoginAbsent. Running replication connections stay up; the next login needs the
-- new password.
CREATE OR REPLACE FUNCTION ds_repl_set_verifier(ds_id uuid, verifier text)
    RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    v_login text := ds_repl_login_name(ds_id);
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = v_login) THEN
        RAISE EXCEPTION 'login absent: %', v_login;
    END IF;
    -- The verifier is already a SCRAM-SHA-256 string made in Rust; ALTER ROLE stores it verbatim.
    EXECUTE format('ALTER ROLE %I PASSWORD %L', v_login, verifier);
END;
$$;

-- Remove one login and its slot. A removed one is not an error. Terminates running replication connections first.
CREATE OR REPLACE FUNCTION ds_repl_remove(ds_id uuid)
    RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    v_login text := ds_repl_login_name(ds_id);
    v_slot  text := ds_repl_slot_name(ds_id);
    r       record;
BEGIN
    -- Terminate replication connections of this login.
    FOR r IN SELECT pid FROM pg_stat_activity WHERE usename = v_login AND backend_type = 'walsender' LOOP
        PERFORM pg_terminate_backend(r.pid);
    END LOOP;

    -- Drop the slot (it must be inactive; the connection was just terminated).
    IF EXISTS (SELECT FROM pg_replication_slots WHERE slot_name = v_slot) THEN
        PERFORM pg_drop_replication_slot(v_slot);
    END IF;

    -- Drop the login.
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = v_login) THEN
        EXECUTE format('DROP ROLE %I', v_login);
    END IF;
END;
$$;

-- Sweep: remove every prefixed login and slot that has no enrolled row. Run at API start and after each revoke.
CREATE OR REPLACE FUNCTION ds_repl_sweep()
    RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    r record;
BEGIN
    FOR r IN
        SELECT rolname AS login_name
        FROM pg_roles
        WHERE rolname LIKE 'ds\_repl\_%' ESCAPE '\'
          AND rolname NOT IN (SELECT replication_login FROM data_servers WHERE replication_login IS NOT NULL)
    LOOP
        -- Terminate any connections.
        PERFORM pg_terminate_backend(pid)
        FROM pg_stat_activity
        WHERE usename = r.login_name AND backend_type = 'walsender';

        -- Drop matching slot.
        DECLARE
            v_slot text := 'ds_slot_' || substring(r.login_name FROM 9);
        BEGIN
            IF EXISTS (SELECT FROM pg_replication_slots WHERE slot_name = v_slot) THEN
                PERFORM pg_drop_replication_slot(v_slot);
            END IF;
        END;

        EXECUTE format('DROP ROLE %I', r.login_name);
    END LOOP;
END;
$$;

-- Ownership and grants.
ALTER FUNCTION ds_repl_create(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION ds_repl_set_verifier(uuid, text) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION ds_repl_remove(uuid) OWNER TO sunnycloud_replication_admin;
ALTER FUNCTION ds_repl_sweep() OWNER TO sunnycloud_replication_admin;

REVOKE ALL ON FUNCTION ds_repl_create(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION ds_repl_set_verifier(uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION ds_repl_remove(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION ds_repl_sweep() FROM PUBLIC;

GRANT EXECUTE ON FUNCTION ds_repl_create(uuid) TO sunnycloud;
GRANT EXECUTE ON FUNCTION ds_repl_set_verifier(uuid, text) TO sunnycloud;
GRANT EXECUTE ON FUNCTION ds_repl_remove(uuid) TO sunnycloud;
GRANT EXECUTE ON FUNCTION ds_repl_sweep() TO sunnycloud;

-- The name helpers are immutable and harmless.
GRANT EXECUTE ON FUNCTION ds_repl_login_name(uuid) TO sunnycloud;
GRANT EXECUTE ON FUNCTION ds_repl_slot_name(uuid) TO sunnycloud;
