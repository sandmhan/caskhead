-- A marker without children explicitly clears a previous set. Other bottle
-- changes keep referring to the most recent marker at or before their revision.
CREATE TABLE bottle_metadata (
    bottle_id BLOB NOT NULL REFERENCES bottle(id),
    revision INTEGER NOT NULL CHECK(revision > 0),
    PRIMARY KEY (bottle_id, revision)
) STRICT;
CREATE TRIGGER metadata_current BEFORE INSERT ON bottle_metadata
WHEN NOT EXISTS (SELECT 1 FROM bottle WHERE id = NEW.bottle_id
                 AND revision = NEW.revision AND archive_at IS NULL)
BEGIN
    SELECT RAISE(ABORT, 'invalid metadata revision');
END;

CREATE TABLE bottle_tag (
    bottle_id BLOB NOT NULL,
    revision INTEGER NOT NULL,
    tag TEXT NOT NULL CHECK(tag = lower(trim(tag)) AND instr(tag, char(0)) = 0
                            AND length(CAST(tag AS BLOB)) BETWEEN 1 AND 64),
    PRIMARY KEY (bottle_id, revision, tag),
    FOREIGN KEY (bottle_id, revision) REFERENCES bottle_metadata(bottle_id, revision)
) STRICT;

CREATE TABLE bottle_field (
    bottle_id BLOB NOT NULL,
    revision INTEGER NOT NULL,
    name TEXT NOT NULL CHECK(name = trim(name) AND instr(name, char(0)) = 0
                             AND length(CAST(name AS BLOB)) BETWEEN 1 AND 64),
    text_value TEXT CHECK(length(trim(text_value)) > 0 AND instr(text_value, char(0)) = 0
                          AND length(CAST(text_value AS BLOB)) <= 1024),
    integer_value INTEGER,
    flag_value INTEGER CHECK(flag_value IN (0, 1)),
    CHECK((text_value IS NOT NULL) + (integer_value IS NOT NULL) + (flag_value IS NOT NULL) = 1),
    PRIMARY KEY (bottle_id, revision, name),
    FOREIGN KEY (bottle_id, revision) REFERENCES bottle_metadata(bottle_id, revision)
) STRICT;
PRAGMA user_version = 4;
