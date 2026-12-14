/// Physical state of a bottle, independent of whether it is archived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottleStatus {
    /// Unopened and full.
    Sealed,
    /// Opened, with at least one milliliter left.
    Opened,
    /// Empty.
    Finished,
}

/// Why a contents change was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ContentsError {
    /// The capacity must be positive, even for an empty bottle.
    #[error("capacity must be at least 1 mL")]
    ZeroCapacity,
    /// The volume must agree with both capacity and physical state.
    #[error("remaining volume is inconsistent with bottle capacity or status")]
    InvalidRemaining,
    /// Only a sealed bottle may be opened.
    #[error("bottle is not sealed")]
    NotSealed,
    /// Only an opened bottle may be poured from.
    #[error("bottle is not open")]
    NotOpened,
    /// A pour must be positive and cannot exceed the remaining volume.
    #[error("pour must be between 1 mL and the remaining volume")]
    InvalidPour,
}

/// One bottle's capacity, remaining whole milliliters and physical state.
///
/// Opening does not consume any liquid. Only a correction can reverse a
/// transition. Rejected changes leave the contents untouched.
///
/// ```
/// use caskhead::domain::{BottleContents, BottleStatus};
/// let mut bottle = BottleContents::new(50, 50, BottleStatus::Sealed)?;
/// bottle.open()?;
/// bottle.pour(20)?;
/// assert_eq!((bottle.capacity_ml(), bottle.remaining_ml()), (50, 30));
/// bottle.pour(30)?;
/// assert_eq!(bottle.status(), BottleStatus::Finished);
/// # Ok::<(), caskhead::domain::ContentsError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottleContents {
    capacity_ml: u32,
    remaining_ml: u32,
    status: BottleStatus,
}

impl BottleContents {
    /// Validate an initial or stored state without inferring whether a full bottle is sealed.
    pub fn new(
        capacity_ml: u32,
        remaining_ml: u32,
        status: BottleStatus,
    ) -> Result<Self, ContentsError> {
        if capacity_ml == 0 {
            return Err(ContentsError::ZeroCapacity);
        }
        let valid = match status {
            BottleStatus::Sealed => remaining_ml == capacity_ml,
            BottleStatus::Opened => (1..=capacity_ml).contains(&remaining_ml),
            BottleStatus::Finished => remaining_ml == 0,
        };
        if !valid {
            return Err(ContentsError::InvalidRemaining);
        }
        Ok(Self {
            capacity_ml,
            remaining_ml,
            status,
        })
    }

    /// Original package volume in milliliters.
    pub fn capacity_ml(&self) -> u32 {
        self.capacity_ml
    }

    /// Current volume in milliliters.
    pub fn remaining_ml(&self) -> u32 {
        self.remaining_ml
    }

    /// Current physical state.
    pub fn status(&self) -> BottleStatus {
        self.status
    }

    /// Break the seal of a sealed bottle, leaving it full.
    pub fn open(&mut self) -> Result<(), ContentsError> {
        if self.status != BottleStatus::Sealed {
            return Err(ContentsError::NotSealed);
        }
        self.status = BottleStatus::Opened;
        Ok(())
    }

    /// Pour a positive amount from an opened bottle. The last pour finishes it.
    pub fn pour(&mut self, amount_ml: u32) -> Result<(), ContentsError> {
        if self.status != BottleStatus::Opened {
            return Err(ContentsError::NotOpened);
        }
        if !(1..=self.remaining_ml).contains(&amount_ml) {
            return Err(ContentsError::InvalidPour);
        }
        self.remaining_ml -= amount_ml;
        if self.remaining_ml == 0 {
            self.status = BottleStatus::Finished;
        }
        Ok(())
    }

    /// Fix an incorrectly recorded volume and status together, keeping the package size.
    pub fn correct(
        &mut self,
        remaining_ml: u32,
        status: BottleStatus,
    ) -> Result<(), ContentsError> {
        *self = Self::new(self.capacity_ml, remaining_ml, status)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{BottleContents, BottleStatus::*, ContentsError::*};

    #[test]
    fn validates_volume_for_each_status() {
        for status in [Sealed, Opened, Finished] {
            assert_eq!(BottleContents::new(0, 0, status), Err(ZeroCapacity));
            assert_eq!(BottleContents::new(750, 751, status), Err(InvalidRemaining));
        }
        for (ml, status) in [(0, Sealed), (749, Sealed), (0, Opened), (1, Finished)] {
            assert_eq!(BottleContents::new(750, ml, status), Err(InvalidRemaining));
        }
        for (ml, status) in [(750, Sealed), (750, Opened), (1, Opened), (0, Finished)] {
            assert!(BottleContents::new(750, ml, status).is_ok());
        }
    }

    #[test]
    fn opening_and_pouring_are_one_way() {
        let mut contents = BottleContents::new(750, 750, Sealed).unwrap();
        assert_eq!(contents.pour(1), Err(NotOpened));
        contents.open().unwrap();
        assert_eq!(contents, BottleContents::new(750, 750, Opened).unwrap());
        assert_eq!(contents.open(), Err(NotSealed));
        contents.pour(749).unwrap();
        for amount in [0, 2, u32::MAX] {
            assert_eq!(contents.pour(amount), Err(InvalidPour));
            assert_eq!(contents, BottleContents::new(750, 1, Opened).unwrap());
        }
        contents.pour(1).unwrap();
        assert_eq!(contents.open(), Err(NotSealed));
        assert_eq!(contents.pour(1), Err(NotOpened));
        assert_eq!(contents, BottleContents::new(750, 0, Finished).unwrap());
    }

    #[test]
    fn correction_is_explicit_and_atomic() {
        let mut contents = BottleContents::new(1, 0, Finished).unwrap();
        let before = contents;
        assert_eq!(contents.correct(2, Opened), Err(InvalidRemaining));
        assert_eq!(contents.correct(0, Sealed), Err(InvalidRemaining));
        assert_eq!(contents, before);
        contents.correct(1, Opened).unwrap();
        contents.pour(1).unwrap();
        assert_eq!(contents, before);
        contents.correct(1, Sealed).unwrap();
        assert_eq!(contents, BottleContents::new(1, 1, Sealed).unwrap());
    }
}
