-- The container revision starts at 1 and is also the next ledger position.
CREATE TABLE infinity (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND instr(name, char(0)) = 0
                             AND octet_length(name) <= 512),
    capacity_ml INTEGER NOT NULL CHECK(capacity_ml BETWEEN 1 AND 4294967295),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;

-- A withdrawal has no source. An addition retains the label and strength at transfer time.
CREATE TABLE infinity_entry (
    infinity_id BLOB NOT NULL REFERENCES infinity(id) CHECK(length(infinity_id) = 16),
    position INTEGER NOT NULL CHECK(position > 0),
    volume_ml INTEGER NOT NULL CHECK(volume_ml BETWEEN 1 AND 4294967295),
    bottle_id BLOB REFERENCES bottle(id) CHECK(length(bottle_id) = 16),
    source_name TEXT CHECK(length(trim(source_name)) > 0 AND instr(source_name, char(0)) = 0
                           AND octet_length(source_name) <= 512),
    abv_bp INTEGER CHECK(abv_bp BETWEEN 0 AND 10000),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (infinity_id, position),
    CHECK((bottle_id IS NULL) = (source_name IS NULL) AND (bottle_id IS NULL) = (abv_bp IS NULL))
) STRICT;
CREATE INDEX infinity_entry_bottle ON infinity_entry(bottle_id);
PRAGMA user_version = 11;
