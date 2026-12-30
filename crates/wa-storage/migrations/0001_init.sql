-- Weavow Mate 初始元数据 Schema（0001_init.sql）
-- 严禁在本库任何表中存储明文密码、私钥口令或 Token；敏感信息一律走 macOS Keychain。

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workspace_state (
    id TEXT PRIMARY KEY NOT NULL,
    active_module TEXT NOT NULL,
    layout_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS connection_groups (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL,
    parent_id TEXT NULL REFERENCES connection_groups(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_connection_groups_kind_sort
    ON connection_groups(kind, sort_order, name);

CREATE TABLE IF NOT EXISTS connections (
    id TEXT PRIMARY KEY NOT NULL,
    group_id TEXT NULL REFERENCES connection_groups(id) ON DELETE SET NULL,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    environment_tag TEXT NOT NULL DEFAULT 'DEV',
    read_only INTEGER NOT NULL DEFAULT 0,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    username TEXT NULL,
    ssh_tunnel_connection_id TEXT NULL REFERENCES connections(id) ON DELETE SET NULL,
    options_json TEXT NOT NULL,
    secret_refs_json TEXT NOT NULL DEFAULT '{}',
    last_connected_at_ms INTEGER NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_connections_kind_group
    ON connections(kind, group_id, name);

CREATE TABLE IF NOT EXISTS known_hosts (
    id TEXT PRIMARY KEY NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    algorithm TEXT NOT NULL,
    fingerprint_sha256 TEXT NOT NULL,
    first_seen_at_ms INTEGER NOT NULL,
    last_verified_at_ms INTEGER NOT NULL,
    UNIQUE(host, port, algorithm)
);

CREATE TABLE IF NOT EXISTS saved_snippets (
    id TEXT PRIMARY KEY NOT NULL,
    module TEXT NOT NULL,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_saved_snippets_module
    ON saved_snippets(module, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS query_history (
    id TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT NULL,
    module TEXT NOT NULL,
    database_name TEXT NULL,
    statement TEXT NOT NULL,
    status TEXT NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    row_count INTEGER NOT NULL DEFAULT 0,
    executed_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_query_history_conn_time
    ON query_history(connection_id, executed_at_ms DESC);

CREATE TABLE IF NOT EXISTS transfer_tasks (
    id TEXT PRIMARY KEY NOT NULL,
    connection_id TEXT NOT NULL,
    direction TEXT NOT NULL,
    local_path TEXT NOT NULL,
    remote_path TEXT NOT NULL,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    transferred_bytes INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL,
    error_code TEXT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_transfer_tasks_state_time
    ON transfer_tasks(state, updated_at_ms DESC);
