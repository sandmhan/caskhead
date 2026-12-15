-- A wish is fulfilled by one physical purchase; a purchase fulfills at most one wish.
CREATE TABLE wishlist_conversion (
    wish_id BLOB PRIMARY KEY REFERENCES wishlist(id) CHECK(length(wish_id) = 16),
    bottle_id BLOB NOT NULL UNIQUE REFERENCES bottle(id) CHECK(length(bottle_id) = 16)
) STRICT;
PRAGMA user_version = 9;
