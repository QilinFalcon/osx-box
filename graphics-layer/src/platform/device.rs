//! The game's device, whole: the object (`device_object.rs`) with the methods of every kind
//! in its table, and what they need from outside the layer. Stands once, at the start of the
//! layer, before the game creates its device.
//!
//! From the host come three things and no more: the game's allocator, the two calls that
//! make a pipeline from the game's description (the translation of the programs is the
//! host's; the object they answer is its own and the device only hands it on), and the two
//! imports of the game that the host binds to `device_object::create` and
//! `virtual_memory::configure_virtual_memory`.
use graphics_layer_metal::present::PipelinesBeingMade;
use std::ffi::c_void;

use super::device_methods::{self, BehindTheDevice};
use super::device_object::{DeviceObject, InterfaceName, NotStanding};
use super::resource_object::{self, AllocatorOfTheGame};
use super::{held_objects, record_heap_object, resource_methods, target_view_records, view_records};

pub mod place {
    pub const COMPUTE_PIPELINE: usize = 0x1f0;
    pub const PIPELINE_FROM_A_STREAM: usize = 0x2b0;
}

/// The host's two makers of a pipeline, each called as the game calls the device's method.
#[derive(Clone, Copy, Debug)]
pub struct PipelinesOfTheHost {
    /// +0x1f0: `(device, description, flags, a word not read, interface name, out)`.
    pub compute: unsafe extern "system" fn(usize, *const c_void, u32, *const u8, *const InterfaceName, *mut *mut c_void) -> i32,
    /// +0x2b0: `(device, description, interface name, out)`.
    pub from_a_stream: unsafe extern "system" fn(usize, *const c_void, *const InterfaceName, *mut *mut c_void) -> i32,
    /// How far those asked for are made.
    pub being_made: fn() -> PipelinesBeingMade,
}

#[derive(Clone, Copy)]
pub struct GivenToTheDevice {
    pub behind: BehindTheDevice,
    pub allocator: AllocatorOfTheGame,
    pub pipelines: PipelinesOfTheHost,
}

fn methods(pipelines: PipelinesOfTheHost) -> Vec<(usize, *const c_void)> {
    let mut methods = vec![
        (place::COMPUTE_PIPELINE, pipelines.compute as *const c_void),
        (place::PIPELINE_FROM_A_STREAM, pipelines.from_a_stream as *const c_void),
    ];
    methods.extend(device_methods::methods());
    methods.extend(record_heap_object::methods_of_the_device());
    methods.extend(view_records::methods_of_the_device());
    methods.extend(target_view_records::methods_of_the_device());
    methods.extend(resource_methods::methods_of_the_device());
    methods.extend(held_objects::methods_of_the_device());
    methods
}

/// The device stands from now on. An error where it stood before.
pub fn stand(given: GivenToTheDevice) -> Result<&'static DeviceObject, NotStanding> {
    let device = DeviceObject::standing(&methods(given.pipelines))?;
    if !device_methods::stand_behind(given.behind) || !resource_object::take_memory_from(given.allocator) {
        return Err(NotStanding::AlreadyStanding);
    }
    Ok(device)
}

#[cfg(test)]
mod tests {
    use super::super::device_object::{SLOT_COUNT, place as places_of_the_object, table_with};
    use super::*;

    unsafe extern "system" fn compute(
        _: usize,
        _: *const c_void,
        _: u32,
        _: *const u8,
        _: *const InterfaceName,
        _: *mut *mut c_void,
    ) -> i32 {
        0
    }
    unsafe extern "system" fn from_a_stream(_: usize, _: *const c_void, _: *const InterfaceName, _: *mut *mut c_void) -> i32 {
        0
    }

    /// The census of `device_object.rs`: every method the game calls, and no other.
    const CALLED_BY_THE_GAME: [usize; 44] = [
        0x0, 0x10, 0x40, 0x48, 0x70, 0x78, 0x80, 0x88, 0x90, 0x98, 0xa0, 0xa8, 0xc0, 0xc8, 0xd0, 0xd8, 0x120, 0x138, 0x148, 0x180, 0x188,
        0x190, 0x1b8, 0x1c8, 0x1e8, 0x1f0, 0x218, 0x230, 0x238, 0x248, 0x250, 0x270, 0x278, 0x280, 0x288, 0x2b0, 0x328, 0x360, 0x3b8,
        0x3f8, 0x420, 0x428,
        // Not at a place read in the image: a reference more, and the list of another shape
        // (`device_methods.rs`).
        0x08, 0x60,
    ];

    #[test]
    fn every_kind_gives_its_methods_and_the_table_has_exactly_those_the_game_calls() {
        let given = methods(PipelinesOfTheHost {
            compute,
            from_a_stream,
            being_made: PipelinesBeingMade::default,
        });
        let table = table_with(&given).expect("no place given twice");
        let unknown = table_with(&[]).expect("a table");
        let mut answered: Vec<usize> = (0..SLOT_COUNT)
            .filter(|slot| table[*slot] != unknown[*slot])
            .map(|slot| slot * 8)
            .collect();
        answered.extend([
            places_of_the_object::ANOTHER_INTERFACE,
            places_of_the_object::ADD_REFERENCE,
            places_of_the_object::RELEASE,
        ]);
        answered.extend(places_of_the_object::NOT_OFFERED);
        answered.sort_unstable();
        let mut called: Vec<usize> = CALLED_BY_THE_GAME.to_vec();
        called.sort_unstable();
        assert_eq!(answered, called);
    }
}
