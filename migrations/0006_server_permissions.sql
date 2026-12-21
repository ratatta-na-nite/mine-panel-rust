ALTER TABLE users ADD COLUMN server_permissions TEXT NOT NULL DEFAULT '{}'
    CHECK (json_type(server_permissions) = 'object');
ALTER TABLE users ADD COLUMN access_revision INTEGER NOT NULL DEFAULT 0;
