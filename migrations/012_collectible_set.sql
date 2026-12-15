-- A private set retains its slot labels and physical bottle links in order.
CREATE TABLE collectible_set (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND instr(name, char(0)) = 0
                             AND octet_length(name) <= 512),
    slot_count INTEGER NOT NULL CHECK(slot_count BETWEEN 1 AND 128),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;

CREATE INDEX set_creation ON collectible_set (created_at DESC, id DESC);

CREATE TABLE slot (
    set_id BLOB NOT NULL REFERENCES collectible_set(id) CHECK(length(set_id) = 16),
    position INTEGER NOT NULL CHECK(position BETWEEN 1 AND 128),
    label TEXT NOT NULL CHECK(length(trim(label)) > 0 AND instr(label, char(0)) = 0
                              AND octet_length(label) <= 512),
    bottle_id BLOB REFERENCES bottle(id) CHECK(length(bottle_id) = 16),
    PRIMARY KEY (set_id, position),
    UNIQUE (set_id, bottle_id)
) STRICT;
CREATE INDEX slot_bottle ON slot(bottle_id) WHERE bottle_id IS NOT NULL;
PRAGMA user_version = 12;
