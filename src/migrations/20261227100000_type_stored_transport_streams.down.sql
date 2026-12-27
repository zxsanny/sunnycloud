-- The previous release knows no such type and stored these files without one. Finished jobs and their results stay.
DELETE FROM jobs j USING revisions r
WHERE r.id = j.revision_id AND r.media_type = 'video/mp2t' AND j.status = 'queued';
UPDATE revisions SET media_type = NULL WHERE media_type = 'video/mp2t';
