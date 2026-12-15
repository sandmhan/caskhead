//! Per-purchase inventory totals for the owner dashboard.

use std::collections::BTreeMap;

use sqlx::Row;

const BATCH_SIZE: u16 = 256;

// Project no private labels, notes or locations. The currency GLOB constraint
// alone accepts a valid prefix followed by NUL; do not load that suffix into Rust.
const PAGE: &str = "SELECT b.id, b.status, b.cost_minor,
       CASE WHEN length(b.currency) = 3 AND instr(b.currency, char(0)) = 0 THEN b.currency
            WHEN b.currency IS NOT NULL THEN '' END AS currency,
       r.abv_bp
FROM bottle b JOIN release r ON r.id = b.release_id
WHERE b.archive_at IS NULL AND b.id > ?
ORDER BY b.id
LIMIT ?";

/// Exact totals for current, nonarchived bottles, including finished bottles
/// and bottles of retired releases. Every bottle contributes at most one cost
/// and one proof sample, including when multiple bottles share a release.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Number of sealed bottles.
    pub sealed: u64,
    /// Number of opened bottles.
    pub opened: u64,
    /// Number of finished bottles.
    pub finished: u64,
    /// Number of bottles without an acquisition cost (a known zero is separate).
    pub unknown_cost: u64,
    /// Known acquisition costs in ascending currency-code order. No conversion.
    pub costs: Vec<CurrencyTotal>,
    /// Number of bottles with a known ABV, including a known zero.
    pub known_abv: u64,
    /// Number of bottles whose current release has no ABV.
    pub unknown_abv: u64,
    /// Exact sum of US proof hundredths (`2 * abv_bp` per known bottle).
    /// The mean in proof hundredths is this sum divided by `known_abv`;
    /// there is no mean if `known_abv` is zero.
    pub total_proof_hundredths: u128,
}

/// Known acquisition costs for one stored currency code.
#[derive(Debug, PartialEq, Eq)]
pub struct CurrencyTotal {
    /// Stored uppercase three-letter currency code.
    pub currency: String,
    /// Number of purchases with a known cost in this currency, including zero.
    pub known_purchases: u64,
    /// Exact sum in this currency's minor units.
    pub total_minor: u128,
}

/// Read totals without consulting history or wishes. Pass the connection of an
/// already-open read transaction so every batch and other dashboard reads share
/// the same SQLite snapshot. The caller owns the transaction and authorization.
///
/// # Errors
/// Returns a storage error if a query fails or a stored value is invalid.
pub async fn read(db: &mut sqlx::SqliteConnection) -> Result<Summary, sqlx::Error> {
    let mut totals = Totals::default();
    let mut after: Option<[u8; 16]> = None;
    loop {
        // An empty BLOB sorts before every valid 16-byte ID, even the all-zero ID.
        let rows = sqlx::query(PAGE)
            .bind(after.as_ref().map_or(&[][..], |id| id.as_slice()))
            .bind(i64::from(BATCH_SIZE))
            .fetch_all(&mut *db)
            .await?;
        for row in &rows {
            totals
                .record(
                    row.try_get("status")?,
                    row.try_get("cost_minor")?,
                    row.try_get("currency")?,
                    row.try_get("abv_bp")?,
                )
                .map_err(|message| sqlx::Error::Protocol(message.into()))?;
        }
        match rows.last() {
            Some(row) if rows.len() == usize::from(BATCH_SIZE) => after = Some(row.try_get("id")?),
            _ => return Ok(totals.finish()),
        }
    }
}

/// One of the latest nonarchived entries. Purchases of the same release stay distinct.
#[derive(Debug, PartialEq, Eq)]
pub struct RecentEntry {
    /// Stable identifier of the physical bottle.
    pub bottle_id: crate::domain::BottleId,
    /// Current release name, even if the release has been retired.
    pub name: String,
}

pub(crate) async fn recent(db: &mut sqlx::SqliteConnection) -> sqlx::Result<Vec<RecentEntry>> {
    // Timestamps can tie at second precision. Break ties by immutable bottle ID.
    sqlx::query_as::<_, ([u8; 16], Option<String>)>(
        "SELECT b.id, CASE WHEN octet_length(r.name) <= 512 THEN r.name END
         FROM bottle b JOIN release r ON r.id = b.release_id
         WHERE b.archive_at IS NULL ORDER BY b.created_at DESC, b.id DESC LIMIT 5",
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|(id, name)| {
        let name = name
            .filter(|s| crate::domain::valid_text(s, 512))
            .ok_or_else(|| sqlx::Error::Protocol("invalid stored release name".into()))?;
        Ok(RecentEntry {
            bottle_id: crate::domain::BottleId(id),
            name,
        })
    })
    .collect()
}

#[derive(Default)]
struct Totals {
    summary: Summary,
    // Only uppercase three-letter codes enter this map, so its size is bounded
    // independently of the number of purchases. Retain stored historical codes.
    costs: BTreeMap<String, (u64, u128)>,
}

impl Totals {
    fn record(
        &mut self,
        status: &str,
        minor: Option<i64>,
        currency: Option<&str>,
        abv_bp: Option<i64>,
    ) -> Result<(), &'static str> {
        let count = match status {
            "sealed" => &mut self.summary.sealed,
            "opened" => &mut self.summary.opened,
            "finished" => &mut self.summary.finished,
            _ => return Err("invalid stored bottle status"),
        };
        let cost = match (minor, currency) {
            (None, None) => None,
            (Some(minor @ 0..), Some(currency))
                if currency.len() == 3
                    && currency.as_bytes().iter().all(u8::is_ascii_uppercase) =>
            {
                Some((minor as u128, currency))
            }
            _ => return Err("invalid stored acquisition cost"),
        };
        let proof = match abv_bp {
            None => None,
            Some(bp @ 0..=10_000) => Some(2 * bp as u128),
            _ => return Err("invalid stored release ABV"),
        };

        // Even at SQLite's maximum database size (< 2^48 bytes), each bottle
        // fits in the u64 counts and summing i64 prices fits in u128.
        *count += 1;
        if let Some((minor, currency)) = cost {
            let (purchases, total_minor) = self.costs.entry(currency.to_owned()).or_default();
            *purchases += 1;
            *total_minor += minor;
        } else {
            self.summary.unknown_cost += 1;
        }
        if let Some(proof) = proof {
            self.summary.known_abv += 1;
            self.summary.total_proof_hundredths += proof;
        } else {
            self.summary.unknown_abv += 1;
        }
        Ok(())
    }

    fn finish(mut self) -> Summary {
        self.summary.costs = self
            .costs
            .into_iter()
            .map(|(currency, (known_purchases, total_minor))| CurrencyTotal {
                currency,
                known_purchases,
                total_minor,
            })
            .collect();
        self.summary
    }
}

#[cfg(test)]
mod arithmetic_tests {
    use super::{CurrencyTotal, Totals};

    #[test]
    fn exact_cost_and_proof_preserve_zero_and_unknown() {
        let mut totals = Totals::default();
        totals
            .record("sealed", Some(i64::MAX), Some("USD"), Some(10_000))
            .unwrap();
        totals
            .record("opened", Some(i64::MAX), Some("USD"), Some(4_125))
            .unwrap();
        totals
            .record("finished", Some(0), Some("EUR"), Some(0))
            .unwrap();
        totals.record("finished", None, None, None).unwrap();

        let summary = totals.finish();
        assert_eq!(
            (summary.sealed, summary.opened, summary.finished),
            (1, 1, 2)
        );
        assert_eq!(summary.unknown_cost, 1);
        assert_eq!(
            summary.costs,
            [
                CurrencyTotal {
                    currency: "EUR".into(),
                    known_purchases: 1,
                    total_minor: 0,
                },
                CurrencyTotal {
                    currency: "USD".into(),
                    known_purchases: 2,
                    total_minor: 18_446_744_073_709_551_614,
                },
            ]
        );
        assert_eq!((summary.known_abv, summary.unknown_abv), (3, 1));
        assert_eq!(summary.total_proof_hundredths, 28_250);
    }

    #[test]
    fn malformed_values_produce_field_only_errors() {
        let mut totals = Totals::default();
        assert_eq!(
            totals.record("private status", None, None, None),
            Err("invalid stored bottle status")
        );
        assert_eq!(
            totals.record("sealed", Some(1), Some("USD\0private text"), None),
            Err("invalid stored acquisition cost")
        );
        assert_eq!(
            totals.record("sealed", None, Some("USD"), None),
            Err("invalid stored acquisition cost")
        );
        assert_eq!(
            totals.record("sealed", None, None, Some(10_001)),
            Err("invalid stored release ABV")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{BATCH_SIZE, CurrencyTotal, Summary, read};
    use sqlx::{Connection, SqliteConnection};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for &migration in super::super::MIGRATIONS {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        db
    }

    #[tokio::test]
    async fn empty_inventory_has_no_samples() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        assert_eq!(read(&mut tx).await.unwrap(), Summary::default());
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    async fn counts_current_bottles_not_archives_history_or_wishes() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO release (id, name, abv_bp, archive_at) VALUES
               (unhex(printf('%032x', 1)), 'Shared', 5000, NULL),
               (unhex(printf('%032x', 2)), 'Retired', 4500, '2024-01-01'),
               (unhex(printf('%032x', 3)), 'Unspecified', NULL, NULL);
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, cost_minor, currency)
             VALUES
               (unhex(printf('%032x', 1)), unhex(printf('%032x', 1)), 750, 750, 'sealed', 1, 'USD'),
               (unhex(printf('%032x', 2)), unhex(printf('%032x', 1)), 750, 550, 'opened', 9223372036854775807, 'USD'),
               (unhex(printf('%032x', 3)), unhex(printf('%032x', 2)), 750, 0, 'finished', 0, 'CAD'),
               (unhex(printf('%032x', 4)), unhex(printf('%032x', 3)), 750, 750, 'sealed', NULL, NULL),
               (unhex(printf('%032x', 5)), unhex(printf('%032x', 1)), 750, 750, 'sealed', 42, 'EUR');
             UPDATE bottle SET cost_minor=9223372036854775807, revision=revision+1
               WHERE id=unhex(printf('%032x', 1));
             UPDATE bottle SET archive_at='2024-01-02', revision=revision+1
               WHERE id=unhex(printf('%032x', 5));
             INSERT INTO wishlist (id, release_id, priority, target_minor, currency)
               VALUES (zeroblob(16), unhex(printf('%032x', 1)), 'normal', 99, 'GBP');",
        )
        .execute(&mut db)
        .await
        .unwrap();

        let mut tx = db.begin().await.unwrap();
        let summary = read(&mut tx).await.unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(
            summary,
            Summary {
                sealed: 2,
                opened: 1,
                finished: 1,
                unknown_cost: 1,
                costs: vec![
                    CurrencyTotal {
                        currency: "CAD".into(),
                        known_purchases: 1,
                        total_minor: 0,
                    },
                    CurrencyTotal {
                        currency: "USD".into(),
                        known_purchases: 2,
                        total_minor: 18_446_744_073_709_551_614,
                    },
                ],
                known_abv: 3,
                unknown_abv: 1,
                total_proof_hundredths: 29_000,
            }
        );
    }

    #[tokio::test]
    async fn pages_by_blob_id_without_losing_the_first_or_last_purchase() {
        let mut db = database().await;
        sqlx::query("INSERT INTO release (id, name, abv_bp) VALUES (zeroblob(16), 'Zero', 0)")
            .execute(&mut db)
            .await
            .unwrap();
        let purchases = 3 * i64::from(BATCH_SIZE) + 3;
        sqlx::query(
            "WITH RECURSIVE ids(i) AS (VALUES (?1 - 1) UNION ALL SELECT i - 1 FROM ids WHERE i > 0)
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, cost_minor, currency, archive_at)
             SELECT unhex(printf('%032x', i)), zeroblob(16), 750, 750, 'sealed', i, 'USD',
                    CASE WHEN i % 5 = 4 THEN '2024-01-01' END FROM ids",
        )
        .bind(purchases)
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::query("PRAGMA query_only=ON")
            .execute(&mut db)
            .await
            .unwrap();

        let mut tx = db.begin().await.unwrap();
        let summary = read(&mut tx).await.unwrap();
        tx.rollback().await.unwrap();

        let included = (0..purchases).filter(|i| i % 5 != 4);
        let count = included.clone().count() as u64;
        assert_eq!(summary.sealed, count);
        assert_eq!((summary.known_abv, summary.unknown_abv), (count, 0));
        assert_eq!(summary.total_proof_hundredths, 0);
        assert_eq!(summary.unknown_cost, 0);
        assert_eq!(
            summary.costs,
            [CurrencyTotal {
                currency: "USD".into(),
                known_purchases: count,
                total_minor: included.map(|i| i as u128).sum(),
            }]
        );
    }
}
