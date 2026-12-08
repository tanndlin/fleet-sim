use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Tick(pub u64);

/// Typestate for a location index known to be valid for the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checked;

/// Typestate for a location index as received, not yet checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unchecked;

/// Only `check` makes a `Checked` index, so one is always a valid index into the simulation's locations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocationIndex<State = Checked> {
    index: usize,
    state: PhantomData<State>,
}

impl<State> LocationIndex<State> {
    pub fn get(self) -> usize {
        self.index
    }
}

impl LocationIndex<Unchecked> {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            state: PhantomData,
        }
    }

    pub fn check(self, locations: usize) -> Option<LocationIndex<Checked>> {
        (self.index < locations).then_some(LocationIndex {
            index: self.index,
            state: PhantomData,
        })
    }
}

impl LocationIndex<Checked> {
    #[cfg(test)]
    pub fn assume_checked(index: usize) -> Self {
        Self {
            index,
            state: PhantomData,
        }
    }
}

impl<'de> Deserialize<'de> for LocationIndex<Unchecked> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        usize::deserialize(deserializer).map(Self::new)
    }
}

impl Serialize for LocationIndex<Checked> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.index.serialize(serializer)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn check_rejects_index_past_last_location() {
        assert_eq!(
            LocationIndex::new(2).check(3).map(LocationIndex::get),
            Some(2)
        );
        assert_eq!(LocationIndex::new(3).check(3), None);
    }

    #[test]
    fn unchecked_deserializes_from_a_number() {
        let index: LocationIndex<Unchecked> = serde_json::from_str("4").unwrap();
        assert_eq!(index.get(), 4);
    }

    #[test]
    fn checked_serializes_as_a_number() {
        assert_eq!(
            serde_json::to_string(&LocationIndex::assume_checked(4)).unwrap(),
            "4"
        );
    }
}
