-- A flight refers to physical bottles in draw order. Saving it does not record a pour.
CREATE TABLE flight (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    slot_count INTEGER NOT NULL CHECK(slot_count BETWEEN 2 AND 24),
    revealed INTEGER NOT NULL DEFAULT 0 CHECK(revealed IN (0, 1)),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;

CREATE TABLE flight_item (
    flight_id BLOB NOT NULL REFERENCES flight(id),
    slot INTEGER NOT NULL CHECK(slot BETWEEN 1 AND 24),
    bottle_id BLOB NOT NULL REFERENCES bottle(id),
    rating INTEGER CHECK(rating BETWEEN 0 AND 100),
    PRIMARY KEY (flight_id, slot),
    UNIQUE (flight_id, bottle_id)
) STRICT;
CREATE INDEX flight_item_bottle ON flight_item(bottle_id);
PRAGMA user_version = 10;
