-- DT04 tabs, persisted open markers, window layouts, and opt-in crash telemetry
-- Executed by vaulter_migrator, never vaulter_app.

CREATE TABLE IF NOT EXISTS tabs (
    workspace         TEXT NOT NULL REFERENCES workspaces(id),
    tab_id            TEXT NOT NULL,
    resource          TEXT NOT NULL,
    title             TEXT NOT NULL,
    state             TEXT NOT NULL CHECK (state IN (
        'loading', 'clean', 'dirty', 'saving',
        'conflict', 'recovering', 'sleeping', 'failed'
    )),
    pinned            BOOLEAN NOT NULL DEFAULT FALSE,
    active            BOOLEAN NOT NULL DEFAULT FALSE,
    in_collab         BOOLEAN NOT NULL DEFAULT FALSE,
    pending_ack       BOOLEAN NOT NULL DEFAULT FALSE,
    view_generation   BIGINT NOT NULL DEFAULT 0,
    revision_id       BIGINT NOT NULL DEFAULT 0,
    scroll_x          DOUBLE PRECISION NOT NULL DEFAULT 0,
    scroll_y          DOUBLE PRECISION NOT NULL DEFAULT 0,
    zoom              DOUBLE PRECISION NOT NULL DEFAULT 1.0,
    focus_target      TEXT,
    selection_json    TEXT,
    last_confirmed_at TIMESTAMPTZ,
    crash_count       INTEGER NOT NULL DEFAULT 0,
    isolated          BOOLEAN NOT NULL DEFAULT FALSE,
    favorite          BOOLEAN NOT NULL DEFAULT FALSE,
    recent_order      BIGINT NOT NULL DEFAULT 0,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, tab_id),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id)
);

CREATE TABLE IF NOT EXISTS tab_open_markers (
    workspace        TEXT NOT NULL REFERENCES workspaces(id),
    tab_id           TEXT NOT NULL,
    resource         TEXT NOT NULL,
    crash_count      INTEGER NOT NULL DEFAULT 0,
    isolated         BOOLEAN NOT NULL DEFAULT FALSE,
    safe_frame_ready BOOLEAN NOT NULL DEFAULT FALSE,
    checkpoint_ready BOOLEAN NOT NULL DEFAULT FALSE,
    phase            TEXT NOT NULL DEFAULT 'opening',
    last_error_code  TEXT,
    opened_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    cleared_at       TIMESTAMPTZ,
    PRIMARY KEY (workspace, tab_id),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id)
);

CREATE TABLE IF NOT EXISTS window_layouts (
    workspace   TEXT NOT NULL REFERENCES workspaces(id),
    window_id   TEXT NOT NULL,
    x           INTEGER NOT NULL,
    y           INTEGER NOT NULL,
    width       INTEGER NOT NULL,
    height      INTEGER NOT NULL,
    monitor_key TEXT NOT NULL,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, window_id)
);

-- Opt-in only: codes, phase, versions, sizes, duration. No document content or full paths.
CREATE TABLE IF NOT EXISTS crash_telemetry (
    id             BIGSERIAL PRIMARY KEY,
    workspace      TEXT NOT NULL REFERENCES workspaces(id),
    error_code     TEXT NOT NULL,
    phase          TEXT NOT NULL,
    app_version    TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    size_bytes     BIGINT,
    duration_ms    BIGINT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
