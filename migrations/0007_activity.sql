CREATE TABLE audit_logs (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL DEFAULT (unixepoch()),
    actor_id INTEGER,
    actor TEXT,
    action TEXT NOT NULL,
    resource TEXT,
    server TEXT,
    ip TEXT,
    metadata TEXT NOT NULL
);
CREATE INDEX audit_server ON audit_logs(server, id);
CREATE INDEX audit_actor ON audit_logs(actor, id);

-- Bound storage even when the panel receives a sustained stream of writes.
CREATE TRIGGER trim_audit_logs AFTER INSERT ON audit_logs
WHEN NEW.id % 100 = 0
BEGIN
    DELETE FROM audit_logs WHERE id <= NEW.id - 100000;
END;

CREATE TABLE log_presets (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    server_key TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('filter','shortcut')),
    name TEXT NOT NULL,
    value TEXT NOT NULL,
    level TEXT NOT NULL,
    PRIMARY KEY(user_id, server_key, kind, name)
);
