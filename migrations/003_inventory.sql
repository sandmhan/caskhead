CREATE TABLE release (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    distillery_id BLOB REFERENCES distillery(id),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    brand TEXT,
    type TEXT,
    age_years INTEGER CHECK(age_years >= 0),
    abv_bp INTEGER CHECK(abv_bp BETWEEN 0 AND 10000),
    batch TEXT,
    release_year INTEGER CHECK(release_year BETWEEN 1 AND 9999),
    mash_bill TEXT,
    cask TEXT,
    notes TEXT,
    archive_at TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0)
) STRICT;
CREATE INDEX release_distillery ON release(distillery_id);

CREATE TABLE bottle (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    release_id BLOB NOT NULL REFERENCES release(id),
    purchase_date TEXT CHECK(length(purchase_date) = 10 AND date(purchase_date, '+0 days') IS purchase_date),
    cost_minor INTEGER CHECK(cost_minor >= 0),
    currency TEXT CHECK(currency GLOB '[A-Z][A-Z][A-Z]'),
    capacity_ml INTEGER NOT NULL CHECK(capacity_ml BETWEEN 1 AND 4294967295),
    remaining_ml INTEGER NOT NULL,
    status TEXT NOT NULL,
    location TEXT,
    archive_at TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
    CHECK((cost_minor IS NULL) = (currency IS NULL)),
    CHECK((status = 'sealed' AND remaining_ml = capacity_ml)
       OR (status = 'opened' AND remaining_ml BETWEEN 1 AND capacity_ml)
       OR (status = 'finished' AND remaining_ml = 0))
) STRICT;
CREATE INDEX bottle_release ON bottle(release_id);

-- The live row holds the latest revision. Retain the previous values atomically
-- for every edit, including archive and restore, without copying release metadata.
CREATE TABLE bottle_history (
    bottle_id BLOB NOT NULL REFERENCES bottle(id),
    revision INTEGER NOT NULL CHECK(revision > 0),
    release_id BLOB NOT NULL REFERENCES release(id),
    purchase_date TEXT,
    cost_minor INTEGER,
    currency TEXT,
    capacity_ml INTEGER NOT NULL,
    remaining_ml INTEGER NOT NULL,
    status TEXT NOT NULL,
    location TEXT,
    archive_at TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY(bottle_id, revision)
) STRICT;
CREATE INDEX history_release ON bottle_history(release_id);

CREATE TRIGGER bottle_revision BEFORE UPDATE ON bottle
WHEN NEW.id != OLD.id OR NEW.revision != OLD.revision + 1
BEGIN
    SELECT RAISE(ABORT, 'invalid bottle revision');
END;
CREATE TRIGGER release_revision BEFORE UPDATE ON release
WHEN NEW.id != OLD.id OR NEW.revision != OLD.revision + 1
BEGIN
    SELECT RAISE(ABORT, 'invalid release revision');
END;
CREATE TRIGGER remember_bottle AFTER UPDATE ON bottle
BEGIN
    INSERT INTO bottle_history(bottle_id, revision, release_id, purchase_date, cost_minor,
        currency, capacity_ml, remaining_ml, status, location, archive_at, updated_at)
    VALUES (OLD.id, OLD.revision, OLD.release_id, OLD.purchase_date, OLD.cost_minor,
        OLD.currency, OLD.capacity_ml, OLD.remaining_ml, OLD.status, OLD.location, OLD.archive_at, OLD.updated_at);
END;
PRAGMA user_version = 3;
