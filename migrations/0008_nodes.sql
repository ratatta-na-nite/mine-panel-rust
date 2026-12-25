CREATE TABLE nodes (
    owner INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    secret BLOB NOT NULL UNIQUE,
    expires INTEGER,
    last_seen INTEGER,
    status TEXT NOT NULL DEFAULT 'waiting',
    config TEXT NOT NULL DEFAULT '{"running":false,"memory":2048,"players":10,"version":"LATEST"}'
);
