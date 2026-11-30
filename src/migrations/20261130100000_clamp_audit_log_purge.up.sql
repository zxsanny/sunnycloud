-- Owner: shared/audit. audit_log_purge deleted every row older than any cutoff its caller passed, so the API role
-- could empty the log with a future cutoff and erase the trail of an intrusion (security audit 2026-11-30, S4).
-- The function now also keeps every row younger than 90 days by the database's own clock. This is the one place
-- SQL reads the time (data_model.md, Time: exception): the caller is the role this floor guards against, so
-- neither its cutoff nor the `at` values it inserts can be the reference. The application's retention
-- (audit_retention, default 365 days) still decides above the floor; a shorter retention keeps 90 days.
-- A NULL cutoff deletes nothing, as before. CREATE OR REPLACE keeps the owner and the grants.
CREATE OR REPLACE FUNCTION audit_log_purge(cutoff timestamptz) RETURNS bigint
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    removed bigint;
BEGIN
    DELETE FROM public.audit_log
    WHERE at < cutoff
      AND at < now() - interval '90 days'; -- sql-now: trusted db time
    GET DIAGNOSTICS removed = ROW_COUNT;
    RETURN removed;
END
$$;
