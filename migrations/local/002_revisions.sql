-- DT03 local revisions, objects, drafts, save intents, and schema history (schema v1)
-- Executed by vaulter_migrator, never vaulter_app.

CREATE TABLE IF NOT EXISTS schema_history (
    version          INTEGER PRIMARY KEY,
    migration_digest TEXT NOT NULL,
    applied_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS workspaces (
    id              TEXT PRIMARY KEY,
    mode            TEXT NOT NULL CHECK (mode IN ('local', 'connected')),
    account_binding TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    policy_version  INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS resources (
    workspace       TEXT NOT NULL REFERENCES workspaces(id),
    id              TEXT NOT NULL,
    kind            TEXT NOT NULL,
    parent_id       TEXT,
    title           TEXT NOT NULL,
    storage_kind    TEXT NOT NULL CHECK (storage_kind IN ('external', 'managed')),
    file_ref        TEXT,
    head_revision   BIGINT NOT NULL DEFAULT 0,
    deleted_at      TIMESTAMPTZ,
    PRIMARY KEY (workspace, id)
);

CREATE TABLE IF NOT EXISTS objects (
    workspace       TEXT NOT NULL REFERENCES workspaces(id),
    object_ref      TEXT NOT NULL,
    digest          TEXT NOT NULL,
    size            BIGINT NOT NULL,
    state           TEXT NOT NULL CHECK (state IN ('staged', 'ready')),
    key_ref         TEXT,
    PRIMARY KEY (workspace, object_ref)
);

CREATE TABLE IF NOT EXISTS revisions (
    workspace       TEXT NOT NULL REFERENCES workspaces(id),
    resource        TEXT NOT NULL,
    revision        BIGINT NOT NULL,
    parent_revision BIGINT,
    object_ref      TEXT NOT NULL,
    size            BIGINT NOT NULL,
    checksum        TEXT NOT NULL,
    schema_version  INTEGER NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, resource, revision),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id),
    FOREIGN KEY (workspace, object_ref) REFERENCES objects(workspace, object_ref)
);

CREATE TABLE IF NOT EXISTS drafts (
    workspace       TEXT NOT NULL REFERENCES workspaces(id),
    resource        TEXT NOT NULL,
    editor_session  TEXT NOT NULL,
    base_revision   BIGINT NOT NULL,
    local_version   BIGINT NOT NULL,
    object_ref      TEXT NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, resource, editor_session),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id),
    FOREIGN KEY (workspace, object_ref) REFERENCES objects(workspace, object_ref)
);

CREATE TABLE IF NOT EXISTS save_intents (
    workspace              TEXT NOT NULL REFERENCES workspaces(id),
    operation_id           TEXT NOT NULL,
    resource               TEXT NOT NULL,
    base_revision          BIGINT NOT NULL,
    expected_file_identity TEXT NOT NULL,
    stage_ref              TEXT,
    result_digest          TEXT,
    state                  TEXT NOT NULL CHECK (state IN ('preparing', 'prepared', 'committed', 'conflict', 'failed')),
    receipt                TEXT,
    PRIMARY KEY (workspace, operation_id),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id)
);
