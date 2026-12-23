-- DT05 local search index, extraction queue, scan generations, and purge queue
-- Executed by vaulter_migrator, never vaulter_app.

CREATE TABLE IF NOT EXISTS search_scan_generations (
    workspace    TEXT NOT NULL REFERENCES workspaces(id),
    root_path    TEXT NOT NULL,
    generation   BIGINT NOT NULL,
    completed    BOOLEAN NOT NULL DEFAULT FALSE,
    started_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at  TIMESTAMPTZ,
    PRIMARY KEY (workspace, root_path, generation)
);

CREATE TABLE IF NOT EXISTS search_extraction_queue (
    workspace         TEXT NOT NULL REFERENCES workspaces(id),
    resource          TEXT NOT NULL,
    revision          BIGINT NOT NULL,
    extractor_version TEXT NOT NULL,
    status            TEXT NOT NULL DEFAULT 'pending' CHECK (status IN (
        'pending', 'running', 'completed', 'name_only', 'failed'
    )),
    last_error_code   TEXT,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, resource, revision, extractor_version),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id)
);

CREATE TABLE IF NOT EXISTS search_documents (
    workspace     TEXT NOT NULL REFERENCES workspaces(id),
    resource      TEXT NOT NULL,
    root_path     TEXT NOT NULL,
    title         TEXT NOT NULL,
    normalized_title TEXT NOT NULL,
    doc_kind      TEXT NOT NULL,
    revision      BIGINT NOT NULL,
    name_only     BOOLEAN NOT NULL DEFAULT FALSE,
    revoked       BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (workspace, resource),
    FOREIGN KEY (workspace, resource) REFERENCES resources(workspace, id)
);

CREATE TABLE IF NOT EXISTS search_fragments (
    id              BIGSERIAL PRIMARY KEY,
    workspace       TEXT NOT NULL,
    resource        TEXT NOT NULL,
    revision        BIGINT NOT NULL,
    coord_kind      TEXT NOT NULL CHECK (coord_kind IN ('page', 'block', 'range')),
    coord_locator   TEXT NOT NULL,
    snippet_text    TEXT NOT NULL,
    normalized_text TEXT NOT NULL,
    FOREIGN KEY (workspace, resource) REFERENCES search_documents(workspace, resource) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_search_documents_ws_title
    ON search_documents (workspace, normalized_title)
    WHERE NOT revoked;

CREATE TABLE IF NOT EXISTS search_purge_queue (
    id          BIGSERIAL PRIMARY KEY,
    workspace   TEXT NOT NULL REFERENCES workspaces(id),
    resource    TEXT NOT NULL,
    queued_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    purged_at   TIMESTAMPTZ
);
