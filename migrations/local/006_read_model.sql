-- Local PostgreSQL schema for separated server read model, sync checkpoints,
-- subtree reconciliation, and conflict decisions (SY04).

CREATE TABLE IF NOT EXISTS sync_checkpoints (
    reader_id            TEXT NOT NULL,
    drive_id             TEXT NOT NULL,
    cursor               TEXT,
    pending_cursor       TEXT,
    reconcile_state      TEXT NOT NULL CHECK (reconcile_state IN (
        'idle',
        'bootstrapping',
        'subtree_pending',
        'revalidating'
    )),
    revalidate           BOOLEAN NOT NULL DEFAULT FALSE,
    key_generation       BIGINT NOT NULL DEFAULT 0,
    last_successful_pull TIMESTAMPTZ,
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reader_id, drive_id)
);

CREATE TABLE IF NOT EXISTS server_projection (
    reader_id   TEXT NOT NULL,
    drive_id    TEXT NOT NULL,
    node_id     TEXT NOT NULL,
    parent_id   TEXT,
    name        TEXT NOT NULL,
    revision    TEXT NOT NULL,
    deleted     BOOLEAN NOT NULL DEFAULT FALSE,
    pinned      BOOLEAN NOT NULL DEFAULT FALSE,
    stale       BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reader_id, drive_id, node_id)
);

CREATE INDEX IF NOT EXISTS server_projection_parent_idx
    ON server_projection (reader_id, drive_id, parent_id);

CREATE TABLE IF NOT EXISTS local_overlays (
    reader_id      TEXT NOT NULL,
    drive_id       TEXT NOT NULL,
    node_id        TEXT NOT NULL,
    base_revision  TEXT NOT NULL,
    local_revision TEXT NOT NULL,
    digest         TEXT NOT NULL,
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reader_id, drive_id, node_id)
);

CREATE TABLE IF NOT EXISTS conflict_decisions (
    reader_id       TEXT NOT NULL,
    drive_id        TEXT NOT NULL,
    node_id         TEXT NOT NULL,
    base_revision   TEXT NOT NULL,
    local_revision  TEXT NOT NULL,
    remote_revision TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN (
        'needs_decision',
        'resolved'
    )),
    reason          TEXT NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reader_id, drive_id, node_id)
);

CREATE TABLE IF NOT EXISTS sync_applied_feeds (
    reader_id  TEXT NOT NULL,
    drive_id   TEXT NOT NULL,
    feed_id    TEXT NOT NULL,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (reader_id, drive_id, feed_id)
);
