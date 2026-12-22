DROP TABLE storage_erase_stops;
DROP TABLE storage_questions;
DROP TABLE storage_copies;
ALTER TABLE storage_machines
    DROP CONSTRAINT storage_machines_space_check,
    DROP COLUMN limit_bytes,
    DROP COLUMN used_bytes,
    DROP COLUMN free_bytes;
