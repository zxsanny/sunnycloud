-- Owner: components/06_sharing (AZ-4787, ADR-027). An upload link is a share_links row with a total size limit: its node is a
-- folder and a visitor may only add files to it. A row without a limit stays a download link of a file. What came in
-- through the link is counted for good: deleting a received file gives nothing back (D78).
ALTER TABLE share_links
    ADD COLUMN upload_limit_bytes bigint,
    ADD COLUMN received_bytes bigint NOT NULL DEFAULT 0,
    ADD COLUMN received_files integer NOT NULL DEFAULT 0,
    ADD CONSTRAINT share_links_upload_limit_bytes_check CHECK (upload_limit_bytes > 0),
    ADD CONSTRAINT share_links_received_check CHECK (
        received_bytes >= 0 AND received_files >= 0
        AND (upload_limit_bytes IS NOT NULL OR (received_bytes = 0 AND received_files = 0))
    );
