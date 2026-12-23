-- Local PostgreSQL schema for persistent sync bindings, outbox, and receipts (SY03).

CREATE TABLE IF NOT EXISTS bindings (
    workspace       TEXT NOT NULL,
    connection      TEXT NOT NULL,
    local_id        TEXT NOT NULL,
    remote_drive    TEXT NOT NULL,
    remote_id       TEXT NOT NULL,
    remote_revision TEXT,
    local_base      BIGINT NOT NULL DEFAULT 0,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace, connection, local_id),
    UNIQUE (connection, remote_drive, remote_id)
);

CREATE TABLE IF NOT EXISTS outbox (
    workspace            TEXT NOT NULL,
    connection           TEXT NOT NULL,
    operation_id         TEXT NOT NULL,
    resource             TEXT NOT NULL,
    depends_on           TEXT,
    base_remote_revision TEXT,
    payload_ref          TEXT NOT NULL,
    digest               TEXT NOT NULL,
    state                TEXT NOT NULL CHECK (state IN (
        'queued',
        'leased',
        'sending',
        'acknowledged',
        'uncertain',
        'retry',
        'needs_decision',
        'locked'
    )),
    attempt              BIGINT NOT NULL DEFAULT 0,
    lease_generation     BIGINT NOT NULL DEFAULT 0,
    lease_until          TIMESTAMPTZ,
    next_try_at          TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace, connection, operation_id)
);

CREATE INDEX IF NOT EXISTS outbox_connection_state_idx
    ON outbox (workspace, connection, state, next_try_at);

CREATE INDEX IF NOT EXISTS outbox_resource_active_idx
    ON outbox (workspace, connection, resource, state);

CREATE TABLE IF NOT EXISTS receipts (
    operation_id   TEXT NOT NULL,
    connection     TEXT NOT NULL,
    outcome        TEXT NOT NULL CHECK (outcome IN (
        'applied',
        'duplicate',
        'conflict',
        'in_progress',
        'unknown',
        'rejected'
    )),
    owner_revision TEXT,
    confirmed_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (operation_id, connection)
);
