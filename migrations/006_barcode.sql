-- Save only the lookup key. Original digits and symbology belong to the scan.
CREATE TABLE barcode (
    gtin14 TEXT NOT NULL CHECK(length(gtin14) = 14 AND gtin14 NOT GLOB '*[^0-9]*'
                               AND instr(gtin14, char(0)) = 0),
    release_id BLOB NOT NULL REFERENCES release(id),
    package_ml INTEGER NOT NULL CHECK(package_ml BETWEEN 1 AND 4294967295),
    PRIMARY KEY (gtin14, release_id, package_ml)
) STRICT;
PRAGMA user_version = 6;
