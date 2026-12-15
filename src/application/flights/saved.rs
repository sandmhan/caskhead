use super::{FlightError, HostFlight, draw, validate};
use crate::{
    domain::{BlindSheet, BottleId, CollectionQuery, FlightId, Rating},
    storage::{
        flight_insert, flight_read,
        flight_update::{self, Change},
    },
};
use sqlx::{SqliteConnection, SqlitePool};

/// A host-only snapshot, not a participant response. A saved flight can only
/// be changed via revision-checked commands; it cannot be mutated in memory.
///
/// ```compile_fail,E0277
/// fn participant(flight: &caskhead::application::flights::SavedFlight) {
///     let _ = serde_json::to_value(flight);
/// }
/// ```
pub struct SavedFlight {
    flight: HostFlight,
    revision: i64,
    revealed: bool,
}

impl SavedFlight {
    /// Private pouring order, including before reveal. Index zero is slot one.
    pub fn assignments(&self) -> &[BottleId] {
        self.flight.assignments()
    }

    /// Only this projection is suitable for participant display before reveal.
    pub fn blind_sheet(&self) -> &BlindSheet {
        self.flight.blind_sheet()
    }

    /// Revision to supply with the next score change or reveal.
    pub fn revision(&self) -> i64 {
        self.revision
    }

    /// True once the host has closed scoring and chosen to reveal the order.
    pub fn revealed(&self) -> bool {
        self.revealed
    }
}

/// Host only: draw as in [`super::draw_flight`] and save in one transaction.
/// Supply a fresh UUID. Reuse never overwrites an earlier draw. This does not
/// reserve bottles, deduct liquid, or change their eligibility for later flights.
pub async fn create_flight(
    pool: &SqlitePool,
    id: FlightId,
    filters: &CollectionQuery,
    count: usize,
) -> Result<SavedFlight, FlightError> {
    let sheet = validate(filters, count)?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(storage_error)?;
    let flight = draw(&mut tx, filters, sheet).await?;
    flight_insert::insert(&mut tx, id.0, flight.assignments())
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|e| e.is_unique_violation())
            {
                FlightError::Conflict
            } else {
                FlightError::Storage
            }
        })?;
    tx.commit().await.map_err(storage_error)?;
    Ok(SavedFlight {
        flight,
        revision: 1,
        revealed: false,
    })
}

fn storage_error(_: sqlx::Error) -> FlightError {
    FlightError::Storage
}

async fn read(
    db: &mut SqliteConnection,
    id: FlightId,
) -> Result<flight_read::StoredFlight, FlightError> {
    flight_read::read(db, id.0)
        .await
        .map_err(storage_error)?
        .ok_or(FlightError::Missing)
}

/// Host only: reload the original draw, even for subsequently archived bottles.
pub async fn load_flight(pool: &SqlitePool, id: FlightId) -> Result<SavedFlight, FlightError> {
    let mut db = pool.acquire().await.map_err(storage_error)?;
    load_flight_in(&mut db, id).await
}

/// Load within a host read transaction that also resolves current bottle labels.
pub(crate) async fn load_flight_in(
    db: &mut SqliteConnection,
    id: FlightId,
) -> Result<SavedFlight, FlightError> {
    let stored = read(db, id).await?;
    let mut sheet = BlindSheet::new(stored.items.len()).ok_or(FlightError::Storage)?;
    let mut assignments = Vec::with_capacity(stored.items.len());
    for (index, (id, rating)) in stored.items.into_iter().enumerate() {
        assignments.push(id);
        if !sheet.set_score(index + 1, rating) {
            return Err(FlightError::Storage);
        }
    }
    Ok(SavedFlight {
        flight: HostFlight { assignments, sheet },
        revision: stored.revision,
        revealed: stored.revealed,
    })
}

/// Host only: set or clear one slot on the reviewed revision before reveal.
pub async fn score_flight(
    pool: &SqlitePool,
    id: FlightId,
    revision: i64,
    slot: usize,
    rating: Option<Rating>,
) -> Result<(), FlightError> {
    change(pool, id, revision, Change::Score(slot, rating)).await
}

/// Host only: permanently close scoring on this revision. Unrated slots stay
/// unrated. Reload the flight to display confirmed assignments and scores.
pub async fn reveal_flight(
    pool: &SqlitePool,
    id: FlightId,
    revision: i64,
) -> Result<(), FlightError> {
    change(pool, id, revision, Change::Reveal).await
}

async fn change(
    pool: &SqlitePool,
    id: FlightId,
    revision: i64,
    change: Change,
) -> Result<(), FlightError> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(storage_error)?;
    let stored = read(&mut tx, id).await?;
    if stored.revision != revision || stored.revealed {
        return Err(FlightError::Conflict);
    }
    if matches!(change, Change::Score(slot, _) if !(1..=stored.items.len()).contains(&slot)) {
        return Err(FlightError::InvalidSlot);
    }
    flight_update::apply(&mut tx, id.0, revision, change)
        .await
        .map_err(storage_error)?;
    tx.commit().await.map_err(storage_error)
}
