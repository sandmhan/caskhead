-- A wish refers to an existing release or a private draft name, never both.
CREATE TABLE wishlist (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    release_id BLOB REFERENCES release(id) CHECK(length(release_id) = 16),
    draft_name TEXT CHECK(length(trim(draft_name)) > 0 AND instr(draft_name, char(0)) = 0
                          AND octet_length(draft_name) <= 512),
    priority TEXT NOT NULL CHECK(priority IN ('low', 'normal', 'high')),
    target_minor INTEGER CHECK(target_minor >= 0),
    currency TEXT CHECK(octet_length(currency) = 3 AND currency GLOB '[A-Z][A-Z][A-Z]'),
    rarity TEXT CHECK(length(trim(rarity)) > 0 AND instr(rarity, char(0)) = 0
                      AND octet_length(rarity) <= 512),
    date TEXT CHECK(date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
                    AND substr(date, 1, 4) != '0000' AND date(date, '+0 days') IS date),
    notes TEXT CHECK(length(trim(notes)) > 0 AND instr(notes, char(0)) = 0
                     AND octet_length(notes) <= 16384),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
    CHECK((release_id IS NULL) <> (draft_name IS NULL)),
    CHECK((target_minor IS NULL) = (currency IS NULL))
) STRICT;
CREATE INDEX wishlist_release ON wishlist(release_id);

-- Positions, not reference text, identify rows; repeated text is allowed.
CREATE TABLE wishlist_link (
    wish_id BLOB NOT NULL REFERENCES wishlist(id),
    position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 15),
    link TEXT NOT NULL CHECK(octet_length(link) BETWEEN 1 AND 2048 AND instr(link, char(0)) = 0),
    PRIMARY KEY (wish_id, position)
) STRICT;
PRAGMA user_version = 8;
