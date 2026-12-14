-- CASK in the SQLite header. UUIDs use their 16-byte representation.
PRAGMA application_id = 0x4341534b;
CREATE TABLE distillery (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0)
) STRICT;
PRAGMA user_version = 1;
