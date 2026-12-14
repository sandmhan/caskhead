-- Apply to storage-v1.sql to reproduce an existing v2 database.
ALTER TABLE distillery ADD COLUMN country TEXT;
ALTER TABLE distillery ADD COLUMN region TEXT;
PRAGMA user_version = 2;
UPDATE distillery SET region='Synthetic', revision=7;
