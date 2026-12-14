PRAGMA application_id = 0x4341534b;
PRAGMA user_version = 1;
CREATE TABLE distillery (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0)
) STRICT;
INSERT INTO distillery(id, name, revision)
VALUES (X'6dd87f8373ec408f90b72bb572482a51', 'Fixture', 6);
