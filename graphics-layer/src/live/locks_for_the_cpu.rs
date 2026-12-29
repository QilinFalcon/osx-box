//! The game's locks of a resource for the CPU, heard where they are opened and where they
//! end. This is the one way sga gives the CPU into the memory of a texture that has an
//! object, so the end of a lock is where a change of a texture's bytes is taken: a texture
//! of the layer's gets the levels it holds brought again
//! (`streamed_textures_of_the_layer::the_cpu_may_have_written`). No memory is watched.
//!
//! Two functions of the game, found by their shapes, each with a seam of its own name:
//! `resource_lock_open` and `resource_lock_end`. Both run the game's own code with what the
//! game passed.
//!
//! A lock of a texture the GPU writes is the sign that the game reads what programs wrote
//! into it (`textures_the_cpu_reads`).
//!
//! What a lock is for (reading or writing) is not read: every lock of a texture of the
//! layer's counts as a write, which costs a bringing and never a wrong picture.
//!
//! Every lock of a texture is counted by whose the texture is. A texture with bytes of the
//! CPU's that is nobody's has its row in capitals: its change is not taken by anyone.
//! Opened and ended are counted apart for the layer's textures: an end the game makes
//! without its function would show as more opened than ended.
//!
//! Read in the code of the one build; nothing of it ran.
//!
//! WHAT GOES WHEN: the rows go with the reports of the layer; the row in capitals becomes
//! an end of the game then. The seams stay.
use super::answering::LocatedGame;
use super::streamed_textures_of_the_layer;
use crate::pass::bound::ResourceObject;
use crate::platform::resource_object::said_of;
use crate::report::StageReport;
use crate::resources::cpu_lock::{CpuLockPlaces, resource_of_the_lock};
use crate::resources::places::PlacesError;
use crate::resources::resource::{ResourceKind, ResourcePlaces, read_resource};
use crate::resources::texture_memory::{TextureMemory, TextureMemoryPlaces, read_texture_memory};
use crate::resources::texture_origin::{TextureOriginPlaces, WorkOfTheGpu, read_work_of_the_gpu};
use crate::takeover::Seam;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};

pub const RESOURCE_LOCK_OPEN: &str = "resource_lock_open";
pub const RESOURCE_LOCK_END: &str = "resource_lock_end";

struct Places {
    locks: CpuLockPlaces,
    resources: ResourcePlaces,
    memories: TextureMemoryPlaces,
    origins: TextureOriginPlaces,
}

impl Places {
    fn of(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        Ok(Self {
            locks: CpuLockPlaces::from_fields(|field| game.field(field))?,
            resources: ResourcePlaces::from_fields(|field| game.field(field))?,
            memories: TextureMemoryPlaces::from_fields(|field| game.field(field))?,
            origins: TextureOriginPlaces::from_fields(|field| game.field(field))?,
        })
    }
}

/// Whose the resource of a lock is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Locked {
    NoResource,
    ABuffer,
    /// Plain memory for the CPU: the game copies from it or to it, and the copy is heard.
    ATextureOfPlainMemory,
    ATextureOfTheLayers,
    ATextureTheGpuWrites,
    /// A texture as the GPU keeps one, that nothing on the GPU writes and the layer has not.
    ATextureThatIsNobodys,
}

/// What is known of a locked resource before the layer is asked whose a texture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Read {
    NoResource,
    ABuffer,
    ATexture { memory: TextureMemory, work: WorkOfTheGpu },
}

fn whose(read: Read, is_the_layers: impl FnOnce() -> bool) -> Locked {
    match read {
        Read::NoResource => Locked::NoResource,
        Read::ABuffer => Locked::ABuffer,
        Read::ATexture {
            memory: TextureMemory::PlainForTheCpu(_),
            ..
        } => Locked::ATextureOfPlainMemory,
        Read::ATexture { work, .. } if work != WorkOfTheGpu::default() => Locked::ATextureTheGpuWrites,
        Read::ATexture { .. } if is_the_layers() => Locked::ATextureOfTheLayers,
        Read::ATexture { .. } => Locked::ATextureThatIsNobodys,
    }
}

fn row_of_an_opening(locked: Locked) -> &'static str {
    match locked {
        Locked::NoResource => "opened: without a resource",
        Locked::ABuffer => "opened: of a buffer",
        Locked::ATextureOfPlainMemory => "opened: of a texture that is plain memory for the CPU",
        Locked::ATextureOfTheLayers => "opened: of a texture of the layer's",
        Locked::ATextureTheGpuWrites => "opened: of a texture the GPU writes",
        Locked::ATextureThatIsNobodys => "opened: of a texture with bytes of the CPU's that is nobody's",
    }
}

fn row_of_an_end(locked: Locked) -> &'static str {
    match locked {
        Locked::NoResource => "ended: without a resource",
        Locked::ABuffer => "ended: of a buffer",
        Locked::ATextureOfPlainMemory => "ended: of a texture that is plain memory for the CPU",
        Locked::ATextureOfTheLayers => "ended: of a texture of the layer's, the levels it holds brought again",
        Locked::ATextureTheGpuWrites => "ended: of a texture the GPU writes",
        Locked::ATextureThatIsNobodys => "ENDED: OF A TEXTURE WITH BYTES OF THE CPU'S THAT IS NOBODY'S, its change is not taken",
    }
}

type FourWordFunction = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

struct Hearing {
    places: Places,
    the_games_opening: OnceLock<FourWordFunction>,
    the_games_end: OnceLock<FourWordFunction>,
    counts: Mutex<BTreeMap<&'static str, u64>>,
}

impl Hearing {
    /// # Safety
    /// `lock` must be the record the game passes to the opening or the ending of a lock.
    unsafe fn read(&self, lock: usize) -> (Read, Option<ResourceObject>) {
        let places = &self.places;
        // SAFETY: passed on from the caller.
        let Some(resource) = (unsafe { resource_of_the_lock(&places.locks, lock) }) else {
            return (Read::NoResource, None);
        };
        // SAFETY: the resource the game locks is alive while it does.
        let read = unsafe {
            match read_resource(&places.resources, resource).kind {
                ResourceKind::Buffer => Read::ABuffer,
                ResourceKind::Texture => Read::ATexture {
                    memory: read_texture_memory(&places.memories, resource),
                    work: read_work_of_the_gpu(&places.origins, resource),
                },
            }
        };
        (read, Some(resource))
    }

    fn count(&self, row: &'static str) {
        *self.counts.lock().unwrap_or_else(PoisonError::into_inner).entry(row).or_default() += 1;
    }
}

static HEARING: OnceLock<Hearing> = OnceLock::new();

fn hearing() -> &'static Hearing {
    HEARING.get().expect("a seam is routed here only after this was set")
}

extern "system" fn lock_open(lock: usize, second: usize, third: usize, fourth: usize) -> usize {
    let hearing = hearing();
    // SAFETY: the record the game opens a lock with (read in the one build).
    let (read, resource) = unsafe { hearing.read(lock) };
    let locked = whose(read, || {
        resource.is_some_and(streamed_textures_of_the_layer::is_a_texture_of_the_layers)
    });
    hearing.count(row_of_an_opening(locked));
    match (locked, resource) {
        // What the GPU copied into it is in its rows before the game reads them.
        (Locked::ATextureOfPlainMemory, Some(texture)) => super::rows_read_back::a_texture_is_locked(texture),
        // SAFETY: a texture without an object of the device cannot be locked: the game's own
        // function is about to ask that object for the bytes.
        (Locked::ATextureTheGpuWrites, Some(texture)) => super::textures_the_cpu_reads::a_texture_is_locked(texture, || unsafe {
            said_of(ResourceObject(read_resource(&hearing.places.resources, texture).object_of_the_host))
        }),
        _ => {}
    }
    let the_games = hearing.the_games_opening.get().expect("set before the seam was routed");
    // SAFETY: the game's own code with the game's own words.
    unsafe { the_games(lock, second, third, fourth) }
}

extern "system" fn lock_end(lock: usize, second: usize, third: usize, fourth: usize) -> usize {
    let hearing = hearing();
    let the_games = hearing.the_games_end.get().expect("set before the seam was routed");
    // SAFETY: the game's own code with the game's own words.
    let result = unsafe { the_games(lock, second, third, fourth) };
    // SAFETY: the record the game ends a lock with, still the caller's (read in the one build).
    let (read, resource) = unsafe { hearing.read(lock) };
    // Told after the game's own end of the lock: the bytes are as the CPU left them.
    let locked = whose(read, || {
        resource.is_some_and(streamed_textures_of_the_layer::the_cpu_may_have_written)
    });
    hearing.count(row_of_an_end(locked));
    result
}

/// Hears one of the two functions from now on.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of `name` in it, which is `RESOURCE_LOCK_OPEN` or `RESOURCE_LOCK_END`.
pub unsafe fn route(name: &'static str, game: &LocatedGame<'_>, seam: &Seam) -> Result<(), String> {
    if game.discovery.is_look_alike(name) {
        return Err(format!("{name} is one of several functions of the same shape"));
    }
    game.code_address(name).map_err(|_| format!("{name} is not located"))?;
    if HEARING.get().is_none() {
        let places = Places::of(game).map_err(|error| format!("{error:?}"))?;
        let _ = HEARING.set(Hearing {
            places,
            the_games_opening: OnceLock::new(),
            the_games_end: OnceLock::new(),
            counts: Mutex::default(),
        });
    }
    let hearing = hearing();
    let (kept, heard_by): (_, FourWordFunction) = match name {
        RESOURCE_LOCK_OPEN => (&hearing.the_games_opening, lock_open),
        RESOURCE_LOCK_END => (&hearing.the_games_end, lock_end),
        _ => return Err(format!("{name} is no lock of a resource")),
    };
    // SAFETY: the seam keeps the way into the game's own function, which takes the lock in
    // its first register (read in the one build).
    let the_games_own = unsafe { std::mem::transmute::<usize, FourWordFunction>(seam.original()) };
    kept.set(the_games_own).map_err(|_| "routed before".to_string())?;
    seam.route_to(heard_by as *const () as usize);
    Ok(())
}

pub fn report() -> Option<StageReport> {
    let hearing = HEARING.get()?;
    let counts = hearing.counts.lock().unwrap_or_else(PoisonError::into_inner);
    Some(StageReport {
        name: "locks_for_the_cpu".to_string(),
        counts: counts.iter().map(|(name, count)| (*name, *count)).collect(),
        first_difference: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::texture_memory::CpuUse;

    const UNWRITTEN: WorkOfTheGpu = WorkOfTheGpu {
        render_target: false,
        depth_target: false,
        written_by_programs: false,
    };

    #[test]
    fn a_texture_is_asked_of_the_layer_only_where_it_can_be_the_layers() {
        let never = || -> bool { panic!("the layer is not asked") };
        assert_eq!(whose(Read::NoResource, never), Locked::NoResource);
        assert_eq!(whose(Read::ABuffer, never), Locked::ABuffer);
        let plain = Read::ATexture {
            memory: TextureMemory::PlainForTheCpu(CpuUse::Writes),
            work: UNWRITTEN,
        };
        assert_eq!(whose(plain, never), Locked::ATextureOfPlainMemory);
        let target = Read::ATexture {
            memory: TextureMemory::OfTheGpu,
            work: WorkOfTheGpu {
                render_target: true,
                ..UNWRITTEN
            },
        };
        assert_eq!(whose(target, never), Locked::ATextureTheGpuWrites);
    }

    #[test]
    fn a_texture_nothing_on_the_gpu_writes_is_the_layers_or_nobodys() {
        let read = Read::ATexture {
            memory: TextureMemory::OfTheGpu,
            work: UNWRITTEN,
        };
        assert_eq!(whose(read, || true), Locked::ATextureOfTheLayers);
        assert_eq!(whose(read, || false), Locked::ATextureThatIsNobodys);
        assert!(row_of_an_end(Locked::ATextureThatIsNobodys).starts_with("ENDED"));
    }
}
