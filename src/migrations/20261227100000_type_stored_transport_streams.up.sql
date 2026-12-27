-- Owner: components/02_tree (revisions) with components/08_media_jobs (jobs). Camcorder clips (AVCHD, .mts and .m2ts)
-- uploaded before the server knew MPEG transport streams have no media type, so nothing converted them (AZ-4931).
-- The type of an upload comes from its bytes, which SQL cannot read; here the name chooses, and that is safe: the type is
-- never served inline, and the decoder looks at the bytes itself and refuses anything else, which ends the job.
-- The jobs are bulk (priority 1) and wait an hour, so a worker of the previous release, whose decoder refuses these
-- clips, does not take them during the update. The hour counts from the last report of a worker, which the API stamps with
-- its own clock (data_model.md, Time); where none has reported, there is none to wait for, and the time of the upload serves.
-- params_version 1 is CURRENT_PARAMS_VERSION of media-shared.
WITH typed AS (
    UPDATE revisions r SET media_type = 'video/mp2t'
    FROM nodes n
    WHERE n.id = r.node_id
        AND n.vault_id IS NULL
        AND r.media_type IS NULL
        AND r.size > 0
        AND n.name ~* '\.(mts|m2ts)$'
    RETURNING r.id, r.account_id, r.content_hash, r.created_at
), clips AS (
    SELECT DISTINCT ON (account_id, content_hash) id, account_id, content_hash, created_at
    FROM typed
    ORDER BY account_id, content_hash, id DESC
), last_report AS (
    SELECT max(seen_at) AS at FROM worker_status
)
INSERT INTO jobs (id, account_id, revision_id, kind, content_hash, params_version, priority, status, available_at, created_at)
SELECT gen_random_uuid(), c.account_id, c.id, k.kind, c.content_hash, 1, 1, 'queued',
    coalesce(w.at + interval '1 hour', c.created_at), coalesce(w.at, c.created_at)
FROM clips c
CROSS JOIN last_report w
CROSS JOIN (VALUES ('poster'), ('transcode')) AS k (kind)
ON CONFLICT ON CONSTRAINT jobs_key DO NOTHING;
