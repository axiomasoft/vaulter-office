-- DT02 local profile schema (executed by vaulter_migrator, never vaulter_app)
CREATE TABLE IF NOT EXISTS office_profile (
    profile_id      TEXT PRIMARY KEY,
    cluster_id      TEXT NOT NULL,
    pg_major        INTEGER NOT NULL,
    schema_version  INTEGER NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS office_workspaces (
    workspace_id    TEXT PRIMARY KEY,
    profile_id      TEXT NOT NULL REFERENCES office_profile(profile_id),
    display_name    TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS office_operations (
    operation_id    TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES office_workspaces(workspace_id),
    epoch           BIGINT NOT NULL,
    status          TEXT NOT NULL,
    receipt_hash    TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    committed_at    TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS office_draft_checkpoints (
    draft_id        TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES office_workspaces(workspace_id),
    epoch           BIGINT NOT NULL,
    content_hash    TEXT NOT NULL,
    saved_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS office_jobs (
    job_id          TEXT PRIMARY KEY,
    workspace_id    TEXT NOT NULL REFERENCES office_workspaces(workspace_id),
    kind            TEXT NOT NULL,
    status          TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at     TIMESTAMPTZ
);
