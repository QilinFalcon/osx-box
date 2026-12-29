//! Where discovery says a thing is kept, taken by the name of its field, and the one way this
//! module reads memory of the game.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

/// The fields of discovery by name: nothing for a field it could not read for sure.
pub(crate) struct Fields<ValueOf: Fn(&'static str) -> Option<i64>>(pub ValueOf);

impl<ValueOf: Fn(&'static str) -> Option<i64>> Fields<ValueOf> {
    pub fn value(&self, field: &'static str) -> Result<i64, PlacesError> {
        (self.0)(field).ok_or(PlacesError::FieldNotKnown { field })
    }

    /// A value that has to fit the kind of number the game keeps it in.
    pub fn number<Number: TryFrom<i64>>(&self, field: &'static str) -> Result<Number, PlacesError> {
        let value = self.value(field)?;
        Number::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
    }

    /// How far into its object a thing is kept.
    pub fn place(&self, field: &'static str) -> Result<usize, PlacesError> {
        self.number(field)
    }

    /// A pattern of all 64 bits, however the game's code spells it.
    pub fn bits64(&self, field: &'static str) -> Result<u64, PlacesError> {
        Ok(self.value(field)? as u64)
    }

    /// A pattern of bits in a word of `u32`; the game's code may spell it sign-extended.
    pub fn bits32(&self, field: &'static str) -> Result<u32, PlacesError> {
        let value = self.value(field)?;
        let fits = i32::try_from(value).is_ok() || u32::try_from(value).is_ok();
        fits.then_some(value as u32).ok_or(PlacesError::FieldOutOfRange { field, value })
    }

    /// A mask or pattern of bits in a word of `u16`; the game's code may spell it sign-extended.
    pub fn bits16(&self, field: &'static str) -> Result<u16, PlacesError> {
        let value = self.value(field)?;
        let fits = i16::try_from(value).is_ok() || u16::try_from(value).is_ok();
        fits.then_some(value as u16).ok_or(PlacesError::FieldOutOfRange { field, value })
    }
}

/// Reads what is kept `place` bytes into `object`.
///
/// # Safety
/// `object` must be a live object of the game that is at least `place` plus the size of
/// `Kept` long.
pub(crate) unsafe fn read_at<Kept: Copy>(object: usize, place: usize) -> Kept {
    // SAFETY: the caller's object is live and long enough; nothing is assumed of its alignment.
    unsafe { ((object + place) as *const Kept).read_unaligned() }
}

#[cfg(test)]
pub(crate) mod synthetic {
    //! Objects made up for the tests, laid out at places of the tests' own choosing.

    /// Memory of an object, zero where nothing was put.
    pub struct Object(Vec<u8>);

    impl Object {
        pub fn new(byte_count: usize) -> Self {
            Self(vec![0; byte_count])
        }

        pub fn put<Kept: Copy>(mut self, place: usize, value: Kept) -> Self {
            assert!(place + size_of::<Kept>() <= self.0.len());
            // SAFETY: the bytes written are inside the vector, checked above.
            unsafe { (self.0.as_mut_ptr().add(place) as *mut Kept).write_unaligned(value) };
            self
        }

        pub fn address(&self) -> usize {
            self.0.as_ptr() as usize
        }
    }

    /// Fields as discovery would give them, from a list of the test's.
    pub fn value_of(fields: &'static [(&'static str, i64)]) -> impl Fn(&'static str) -> Option<i64> {
        move |name| fields.iter().find(|(field, _)| *field == name).map(|(_, value)| *value)
    }

    /// The same fields with one of them not read by discovery.
    pub fn value_of_without(fields: &'static [(&'static str, i64)], missing: &'static str) -> impl Fn(&'static str) -> Option<i64> {
        move |name| (name != missing).then(|| value_of(fields)(name)).flatten()
    }
}
