-- A tasting records an observation, not a bottle revision or a pour.
CREATE TABLE tasting (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    bottle_id BLOB NOT NULL REFERENCES bottle(id),
    date TEXT NOT NULL CHECK(date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
                             AND substr(date, 1, 4) != '0000' AND date(date, '+0 days') IS date),
    rating INTEGER CHECK(rating BETWEEN 0 AND 100),
    nose TEXT CHECK(length(trim(nose)) > 0 AND instr(nose, char(0)) = 0
                    AND length(CAST(nose AS BLOB)) <= 16384),
    palate TEXT CHECK(length(trim(palate)) > 0 AND instr(palate, char(0)) = 0
                      AND length(CAST(palate AS BLOB)) <= 16384),
    finish TEXT CHECK(length(trim(finish)) > 0 AND instr(finish, char(0)) = 0
                      AND length(CAST(finish AS BLOB)) <= 16384),
    notes TEXT CHECK(length(trim(notes)) > 0 AND instr(notes, char(0)) = 0
                     AND length(CAST(notes AS BLOB)) <= 16384),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0)
) STRICT;
CREATE INDEX tasting_bottle ON tasting(bottle_id);

CREATE TABLE tasting_tag (
    tasting_id BLOB NOT NULL REFERENCES tasting(id),
    tag TEXT NOT NULL CHECK(tag = lower(trim(tag)) AND instr(tag, char(0)) = 0
                            AND length(CAST(tag AS BLOB)) BETWEEN 1 AND 64),
    PRIMARY KEY (tasting_id, tag)
) STRICT;
PRAGMA user_version = 7;
