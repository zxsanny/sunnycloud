DROP TABLE storage_machine_hours;
DROP TABLE storage_moves;
DROP TABLE storage_returns;
ALTER TABLE storage_questions DROP COLUMN move_id;
ALTER TABLE storage_copies DROP COLUMN leaving, DROP COLUMN proven_for;
