DROP FUNCTION IF EXISTS ds_repl_sweep();
DROP FUNCTION IF EXISTS ds_repl_remove(uuid);
DROP FUNCTION IF EXISTS ds_repl_set_verifier(uuid, text);
DROP FUNCTION IF EXISTS ds_repl_create(uuid);
DROP FUNCTION IF EXISTS ds_repl_slot_name(uuid);
DROP FUNCTION IF EXISTS ds_repl_login_name(uuid);
-- The role is not dropped: it may own objects created between up and down.
