-- Local PostgreSQL schema for offline sync branches holding base revision B
-- and local edit chains L -> L2 -> M with linked outbox operation IDs (MG01).

CREATE TABLE IF NOT EXISTS sync_branches (
    branch_id          TEXT NOT NULL PRIMARY KEY,
    reader_id          TEXT NOT NULL,
    drive_id           TEXT NOT NULL,
    node_id            TEXT NOT NULL,
    external_name      TEXT,
    base_revision_id   TEXT NOT NULL,
    base_digest        TEXT NOT NULL,
    local_revision_id  TEXT,
    local_operation_id TEXT,
    remote_revision_id TEXT,
    merged_revision_id TEXT,
    state              TEXT NOT NULL CHECK (state IN (
        'issuing',
        'pinned',
        'active',
        'expired',
        'released',
        'aborted'
    )),
    backup_epoch       TEXT,
    pin_reference_key  TEXT,
    expires_at         TIMESTAMPTZ NOT NULL,
    committed_at       TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS sync_branches_node_state_idx
    ON sync_branches (reader_id, drive_id, node_id, state);

CREATE INDEX IF NOT EXISTS sync_branches_base_rev_idx
    ON sync_branches (base_revision_id);

CREATE TABLE IF NOT EXISTS sync_branch_edits (
    branch_id       TEXT NOT NULL REFERENCES sync_branches (branch_id),
    sequence_no     BIGINT NOT NULL,
    revision_id     TEXT NOT NULL,
    parent_revision TEXT NOT NULL,
    operation_id    TEXT NOT NULL UNIQUE,
    digest          TEXT NOT NULL,
    receipt_acked   BOOLEAN NOT NULL DEFAULT FALSE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (branch_id, sequence_no)
);
