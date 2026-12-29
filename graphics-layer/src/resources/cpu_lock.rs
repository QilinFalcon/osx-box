//! A lock of a resource for the CPU, as the game hands one to its function that opens it and
//! to the one that ends it: a small record the caller fills with the resource, and that the
//! opening fills with where the bytes lie. Only the resource is read here.
//!
//! Read in the code of the one build: every opening of a lock goes through one function (24
//! places call it), which for a texture asks the texture's object for the bytes and has no
//! other way. A texture without an object cannot be locked.
use super::places::{Fields, PlacesError, read_at};
use crate::pass::bound::ResourceObject;

/// Where a lock keeps its resource. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuLockPlaces {
    resource: usize,
}

impl CpuLockPlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        Ok(Self {
            resource: Fields(value_of).place("cpu_lock_resource")?,
        })
    }
}

/// The resource `lock` is of; nothing where the caller put none.
///
/// # Safety
/// `lock` must be the record the game passes to the opening or the ending of a lock, alive.
pub unsafe fn resource_of_the_lock(places: &CpuLockPlaces, lock: usize) -> Option<ResourceObject> {
    // SAFETY: a word of the caller's live record.
    let resource = unsafe { read_at::<usize>(lock, places.resource) };
    (resource != 0).then_some(ResourceObject(resource))
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of};
    use super::*;

    #[test]
    fn the_resource_of_a_lock_is_read_where_discovery_says() {
        let places = CpuLockPlaces::from_fields(value_of(&[("cpu_lock_resource", 0x30)])).unwrap();
        let lock = Object::new(0x40).put(0x30, 0x7000usize);
        // SAFETY: the record lives in this test.
        assert_eq!(
            unsafe { resource_of_the_lock(&places, lock.address()) },
            Some(ResourceObject(0x7000))
        );
        let empty = Object::new(0x40);
        // SAFETY: as above.
        assert_eq!(unsafe { resource_of_the_lock(&places, empty.address()) }, None);
    }
}
