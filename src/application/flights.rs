use crate::{
    domain::{BlindSheet, BottleId, CollectionQuery, Rating, flight_draw},
    storage::flight_eligibility,
};
use sqlx::{SqliteConnection, SqlitePool};

mod saved;
pub(crate) use saved::load_flight_in;
pub use saved::{SavedFlight, create_flight, load_flight, reveal_flight, score_flight};

/// In-memory host assignments and their anonymous scoring sheet. The host value
/// is not serializable; pass only [`Self::blind_sheet`] to a participant renderer.
///
/// ```compile_fail,E0277
/// fn participant_json(flight: &caskhead::application::flights::HostFlight) {
///     let _ = serde_json::to_value(flight);
/// }
/// ```
pub struct HostFlight {
    assignments: Vec<BottleId>,
    sheet: BlindSheet,
}

impl HostFlight {
    /// Private physical bottle IDs, in slot order (index zero is slot one).
    pub fn assignments(&self) -> &[BottleId] {
        &self.assignments
    }

    /// Anonymous participant sheet with current scores in slot order.
    pub fn blind_sheet(&self) -> &BlindSheet {
        &self.sheet
    }

    /// Set or clear one score. An invalid one-based slot returns false without mutation.
    pub fn set_score(&mut self, slot: usize, score: Option<Rating>) -> bool {
        self.sheet.set_score(slot, score)
    }

    /// End scoring and reveal each physical bottle and its score in slot order.
    pub fn reveal(self) -> Vec<(BottleId, Option<Rating>)> {
        self.assignments
            .into_iter()
            .zip(self.sheet.scores().iter().copied())
            .collect()
    }
}

/// A flight operation failed without exposing private data.
#[derive(Debug, thiserror::Error)]
pub enum FlightError {
    /// Flights must have 2–24 slots.
    #[error("choose between 2 and 24 flight slots")]
    InvalidCount,
    /// A filter failed validation. Only the field name is included.
    #[error("invalid flight filter: {0}")]
    InvalidFilter(&'static str),
    /// Fewer eligible bottles than requested slots.
    #[error("not enough eligible bottles for this flight")]
    NotEnough,
    /// More than 10,000 eligible bottles matched. No truncated draw is made.
    #[error("more than 10000 eligible bottles; narrow the flight filters")]
    TooMany,
    /// The random source failed or did not produce a sample within its retry budget.
    #[error("could not randomize the flight")]
    Entropy,
    /// No saved flight with this ID.
    #[error("flight not found")]
    Missing,
    /// Reused ID, stale revision or scoring already closed by reveal.
    #[error("flight changed; reload before continuing")]
    Conflict,
    /// Not a one-based slot on this flight.
    #[error("invalid flight slot")]
    InvalidSlot,
    /// Storage failed or stored data was invalid.
    #[error("could not access flight data")]
    Storage,
}

/// Draw 2–24 distinct physical bottles into randomized slots using OS entropy.
/// Applies the collection's search, type, location and current tag filters in
/// one SQLite read. Includes only unarchived, opened bottles with liquid;
/// retirement of a release does not disqualify its bottles. Ignores
/// `status`, `include_archived`, `page` and `page_size` in the collection query.
///
/// The caller must authorize the host. The draw does not write or reserve any
/// bottle and is only a snapshot of eligibility, not a saved flight.
pub async fn draw_flight(
    pool: &SqlitePool,
    filters: &CollectionQuery,
    count: usize,
) -> Result<HostFlight, FlightError> {
    let sheet = validate(filters, count)?;
    let mut db = pool.acquire().await.map_err(|_| FlightError::Storage)?;
    draw(&mut db, filters, sheet).await
}

fn validate(filters: &CollectionQuery, count: usize) -> Result<BlindSheet, FlightError> {
    let sheet = BlindSheet::new(count).ok_or(FlightError::InvalidCount)?;
    filters
        .validate_filters()
        .map_err(FlightError::InvalidFilter)?;
    Ok(sheet)
}

async fn draw(
    db: &mut SqliteConnection,
    filters: &CollectionQuery,
    sheet: BlindSheet,
) -> Result<HostFlight, FlightError> {
    let count = sheet.scores().len();
    let candidates = flight_eligibility::candidates(db, filters)
        .await
        .map_err(|_| FlightError::Storage)?
        .ok_or(FlightError::TooMany)?;
    let assignments = flight_draw::draw(candidates, count, || getrandom::u64().ok()).map_err(
        |error| match error {
            flight_draw::DrawError::InvalidCount => FlightError::InvalidCount,
            flight_draw::DrawError::NotEnough => FlightError::NotEnough,
            flight_draw::DrawError::Duplicate => FlightError::Storage,
            flight_draw::DrawError::Entropy => FlightError::Entropy,
        },
    )?;
    Ok(HostFlight { assignments, sheet })
}
