use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Tick(pub u64);

/// Only made by `checked`, so it is always a valid index into the simulation's locations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LocationIndex(usize);

impl LocationIndex {
    pub fn checked(index: usize, locations: usize) -> Option<Self> {
        (index < locations).then_some(Self(index))
    }

    pub fn get(self) -> usize {
        self.0
    }

    #[cfg(test)]
    pub fn unchecked(index: usize) -> Self {
        Self(index)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn checked_rejects_index_past_last_location() {
        assert_eq!(
            LocationIndex::checked(2, 3).map(LocationIndex::get),
            Some(2)
        );
        assert_eq!(LocationIndex::checked(3, 3), None);
    }
}
