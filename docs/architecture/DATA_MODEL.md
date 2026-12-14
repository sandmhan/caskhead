# Data model
Use stable UUIDs, UTC timestamps, revision integer, foreign keys and explicit constraints. Store money as integer minor units plus ISO currency; no mixed-currency totals without grouping. Volume integer mL (or fixed precision finer unit if ADR); ABV basis points 0–10000; ratings fixed tenths 0–100. Missing metadata NULL, not zero. Display proof as 2 × ABV for US proof. No automatic currency conversion.

[Acquisition validation](../../src/domain/acquisition.rs) accepts nonnegative signed 64-bit minor-unit amounts and the 165 uppercase identifiers with numeric minor units in [SIX ISO 4217 List One](https://www.six-group.com/dam/download/financial-information/data-center/iso-currrency/lists/list-one.xml) dated 2026-09-17. Only code identifiers are embedded, not the source file. There is no runtime lookup. Test, no-currency and metal codes have no numeric minor unit and are not prices. Historical codes outside this set are not supported for new entries. On updates preserve stored amounts and codes; never silently convert. Dates are Gregorian `YYYY-MM-DD` with years 0001–9999. Unknown date, cost or location is absent.

| Entity | Fields / relations |
|---|---|
| distillery | id, name, country, region; optional on release |
| release | id, distillery_id, brand, name, type, age_years, abv_bp, batch, release_year, mash_bill, cask, notes, archive_at, revision |
| barcode | `gtin14`, `release_id`, `package_ml` composite key ([schema 6](decisions/0002-sqlite-upgrades.md#schema-6-barcode-mappings)); different releases or package sizes remain separate choices |
| bottle | id, release_id, purchase_date, cost_minor, currency, capacity_ml, remaining_ml, status, location, archive_at, revision |
| bottle_history | bottle_id and previous revision, release_id, prior purchase, contents, location, archive state and update time ([ADR 0005](decisions/0005-bottle-history.md)) |
| photo | id, bottle_id, revision, generated relative path, MIME, SHA-256, width, height, created_at ([ADR 0008](decisions/0008-bottle-photos.md)) |
| tasting | id, bottle_id, date, rating, nose, palate, finish, notes |
| bottle_metadata | bottle_id, revision; a replacement set, including explicit clears ([ADR 0006](decisions/0006-bottle-metadata.md)) |
| bottle_tag | bottle_id, revision, normalized tag; other entities use separate links |
| bottle_field | bottle_id, revision, trimmed name, one of text, signed integer or boolean |
| wishlist | release_id or draft name, target cost/currency, priority, rarity, date, links, notes |
| flight / flight_item | session, opaque slot, bottle_id, score, revealed state |
| infinity / ledger | container, capacity, ordered additions/withdrawals, source snapshot, volume, ABV |
| collectible_set / slot | set, ordered slot label, optional bottle link |
| pairing/session | hashed token, expiry, scope, revoked_at; ephemeral preferred |

[BottleContents](../../src/domain.rs) validates initial and corrected states. Capacity is positive; sealed implies full, finished implies zero, opened permits 0 < remaining <= capacity. Opening preserves volume. Only an opened bottle permits a positive pour, at most the remaining volume. `BottleContents::correct` preserves capacity. To correct a mistaken package size, `BottleChange::Correct` accepts a complete validated replacement. Adapters must reject negative or out-of-range input before converting to whole `u32` milliliters. [Inventory operations](../../src/application/bottles.rs) check revisions on changes and duplication. `bottle_revision` reads the requested version from either current state or history in one SQLite snapshot; a missing version never returns another revision.

[BottleMetadata](../../src/domain/metadata.rs) accepts at most 32 submitted tags and 32 fields. Names are nonblank and NUL-free, at most 64 UTF-8 bytes before trimming. Tag identity uses trimmed text with ASCII letters lowercased; duplicates collapse. Field names retain case and must be unique after trimming. Values are nonblank NUL-free text up to 1024 UTF-8 bytes, signed 64-bit integers or flags. Absence is distinct from zero or false. `bottle_metadata` reads the matching set separately from `bottle_revision`.

[`TastingDraft::for_bottle`](../../src/domain/tasting.rs) validates one dated note in memory. Multiple notes can refer to the same physical bottle and calendar day. The date follows the purchase date rules and is required. Nose, palate, finish and general notes are individually optional; each supplied text is nonblank, NUL-free and at most 16 KiB. Flavor tags follow the bottle tag limits and normalization but belong to the tasting alone. An absent score differs from zero. [`Rating`](../../src/domain/rating.rs) accepts 0 through 10 as unsigned ASCII digits with at most one decimal place, rejecting rather than rounding excess precision. It displays one decimal place. Storage and bottle existence checks are pending.

Archive instead of destructive deletion by default. Prevent deleting referenced releases; user-confirmed purge with documented cascading behavior. Infinity additions and source volume updates atomic when linked; withdrawals reduce all component fractions proportionally under perfect-mixing assumption. Store ledger snapshots, calculate using decimal/rational precision, round only display; reject overflow and overdraw. Example 100mL at 40% + 100mL at 60% = 200mL at 50%; withdrawal 50mL leaves 150mL at 50%.

[InfinityBottle](../../src/domain/infinity.rs) replays ordered entries in memory. Each addition retains its own source snapshot and strength, even when the same source is used again. An empty blend has no ABV, distinct from 0%. Partial pours change the total volume, not the proportions or strength. The library derives composition in addition order from the volume at each addition and the current total. Component volumes and ABV use exact reduced fractions with decimal numerator and denominator accessors; neither replay nor composition rounds them. Each refill adds at most one 32-bit volume factor to the denominator bound, and the 4,096 active-contribution limit bounds precision and storage. Invalid entries, including integer volume overflow, leave state unchanged. Draining clears the composition, not the caller’s ledger. This is not a persistence format or a source inventory transaction.
