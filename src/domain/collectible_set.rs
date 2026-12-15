use super::BottleId;

pub(crate) const MAX_SLOTS: usize = 128;
pub(crate) const TEXT_BYTES: usize = 512;

/// Stable UUID of a private collectible set, in network byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetId(pub [u8; 16]);

/// One private set and its completion as seen in a single read snapshot.
#[derive(Debug, PartialEq, Eq)]
pub struct CollectibleSet {
    /// Stable set ID.
    pub id: SetId,
    /// Exact name supplied on creation.
    pub name: String,
    /// Version to supply when changing a link.
    pub revision: i64,
    /// Number of configured slots.
    pub slot_count: usize,
    /// SQLite UTC creation timestamp.
    pub created_at: String,
    /// Slots in one-based position order, including empty and archived links.
    pub slots: Vec<SetSlot>,
    /// Number of slots linked to unarchived physical bottles. Bottle archive
    /// and restore can change this count without advancing the set revision.
    pub active_count: usize,
}

/// One private position; a bottle link remains visible after archive.
#[derive(Debug, PartialEq, Eq)]
pub struct SetSlot {
    /// One-based position in the set.
    pub position: usize,
    /// Exact slot label; other positions may use the same text.
    pub label: String,
    /// Physical bottle ID, not the shared release ID.
    pub bottle_id: Option<BottleId>,
    /// True for a linked, archived bottle; false for an empty slot.
    pub archived: bool,
}
