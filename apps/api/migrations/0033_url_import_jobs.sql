CREATE TABLE url_import_jobs (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    raw_asset_id UUID REFERENCES raw_assets(id) ON DELETE SET NULL,
    execution_url TEXT,
    source_host TEXT NOT NULL,
    display_name TEXT NOT NULL,
    description TEXT,
    file_name TEXT,
    status TEXT NOT NULL DEFAULT 'QUEUED'
        CHECK (status IN ('QUEUED', 'RUNNING', 'COMPLETED', 'FAILED', 'CANCELLED')),
    bytes_downloaded BIGINT NOT NULL DEFAULT 0 CHECK (bytes_downloaded >= 0),
    max_bytes BIGINT NOT NULL CHECK (max_bytes > 0),
    total_bytes BIGINT CHECK (total_bytes >= 0),
    error_code TEXT,
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    CHECK (
        (status IN ('QUEUED', 'RUNNING') AND execution_url IS NOT NULL AND completed_at IS NULL)
        OR (status IN ('COMPLETED', 'FAILED', 'CANCELLED') AND execution_url IS NULL AND completed_at IS NOT NULL)
    ),
    CHECK (raw_asset_id IS NULL OR status = 'COMPLETED')
);

CREATE INDEX idx_url_import_jobs_workspace_created
    ON url_import_jobs (workspace_id, created_at DESC);

ALTER TABLE url_import_jobs
    ADD COLUMN active_attempt_id UUID,
    ADD COLUMN last_reconciled_at TIMESTAMPTZ,
    ADD COLUMN attempt_number INTEGER NOT NULL DEFAULT 0 CHECK (attempt_number >= 0);

-- Candidate storage survives a workspace deletion until the worker can clean it.
CREATE TABLE url_import_candidates (
    id UUID PRIMARY KEY,
    job_id UUID NOT NULL,
    reclaim_after TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_url_import_candidates_reclaim ON url_import_candidates (reclaim_after);
