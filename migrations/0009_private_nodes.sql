ALTER TABLE nodes ADD COLUMN limits TEXT NOT NULL DEFAULT '{"memory":8192,"players":100,"cpus":2}';
ALTER TABLE nodes ADD COLUMN local_limits TEXT;

CREATE TABLE node_members (
    owner INTEGER NOT NULL REFERENCES nodes(owner) ON DELETE CASCADE,
    member INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    invitation TEXT UNIQUE NOT NULL,
    expires INTEGER,
    operate INTEGER NOT NULL,
    tune INTEGER NOT NULL,
    PRIMARY KEY(owner,member),
    CHECK(owner <> member)
);
CREATE INDEX node_inbox ON node_members(member);
