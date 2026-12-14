ALTER TABLE distillery ADD COLUMN country TEXT;
ALTER TABLE distillery ADD COLUMN region TEXT;
PRAGMA user_version = 2;
