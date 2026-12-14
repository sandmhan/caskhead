-- Immutable PNG versions. Never use an uploaded name or a user-supplied path.
CREATE TABLE photo (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    bottle_id BLOB NOT NULL REFERENCES bottle(id),
    revision INTEGER NOT NULL CHECK(revision > 1),
    relative_path TEXT GENERATED ALWAYS AS ('photos/' || lower(hex(id)) || '.png') VIRTUAL,
    mime TEXT NOT NULL DEFAULT 'image/png' CHECK(mime = 'image/png'),
    sha256 BLOB NOT NULL CHECK(length(sha256) = 32),
    width INTEGER NOT NULL CHECK(width BETWEEN 1 AND 131072),
    height INTEGER NOT NULL CHECK(height BETWEEN 1 AND 20000000),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK(width * height <= 20000000),
    UNIQUE (bottle_id, revision)
) STRICT;
CREATE TRIGGER photo_current BEFORE INSERT ON photo
WHEN NOT EXISTS (SELECT 1 FROM bottle WHERE id = NEW.bottle_id
                 AND revision = NEW.revision AND archive_at IS NULL)
BEGIN
    SELECT RAISE(ABORT, 'invalid photo revision');
END;
PRAGMA user_version = 5;
