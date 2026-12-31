//! The Windows side of the layer's native library (`native/library.h`): its entries by number,
//! and their words, which both sides read and write in the same memory.
use crate::GpuAddress;
use crate::list::BufferHandle;
use crate::present::{PresentResultWords, SaidOfAFrame};
use crate::ray_structures::{MadeStructure, StructureHandle, StructureMaker, StructureShape, StructureSizes};
use crate::render_pass::TextureHandle;
use crate::upscale::{Upscale, UpscaleResultWords};
use crate::words::RecordedList;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

const VERSION: u64 = 29;
const MESSAGE_BYTE_COUNT: usize = 256;

#[repr(u32)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum Entry {
    Open = 0,
    UseWindow = 1,
    Commit = 2,
    Show = 3,
    Progress = 4,
    Wait = 5,
    MakeResident = 6,
    GiveBack = 7,
    RayStructureSizes = 8,
    MakeRayStructure = 9,
    MakeSharedBuffer = 10,
    SampleCounts = 11,
    StepCounts = 12,
    ShowPanel = 13,
    KeptRayStructures = 14,
    ShowMenu = 15,
    // `library_memory`.
    BufferOverPages = 16,
    TextureBuffer = 17,
    TextureOfNothing = 18,
    Sampler = 19,
    Section = 20,
    // `library_target_textures`.
    TargetTexture = 21,
    ViewOfATargetTexture = 22,
    DepthStencilState = 23,
    RangeOfAddresses = 26,
    MapTiles = 27,
    // Pipelines (`pipelines`).
    MakeComputePipeline = 24,
    MakeRenderPipeline = 25,
    KeepArchives = 28,
    WriteArchives = 29,
    // The streamed textures (`streamed_textures`).
    TileMeasures = 48,
    StreamedTexture = 49,
    TileHeap = 50,
    ChangeTiles = 51,
    StreamedView = 52,
    Staging = 53,
    DeviceMemory = 54,
    LetAViewGo = 55,
    TextureProgramsWrite = 56,
    TimesOfACommit = 57,
    SlowestCommit = 58,
    AThreadBegins = 59,
    TextureOverPages = 60,
    MapPages = 61,
}

/// Why the library cannot be used, or has no window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// The library is of another build than this code.
    OtherVersion,
    NoMetal4Queue,
    /// Wine's Mac driver does not offer its window functions.
    NoWindowFunctions,
    NoWindow,
    NoView,
    NoMetalLayer,
    /// Wine did not find the library, or not its native half.
    NoLibrary,
    UnknownStatus(u64),
}

fn well(status: u64) -> Result<(), NotOpened> {
    Err(match status {
        0 => return Ok(()),
        1 => NotOpened::OtherVersion,
        2 => NotOpened::NoMetal4Queue,
        3 => NotOpened::NoWindowFunctions,
        4 => NotOpened::NoWindow,
        5 => NotOpened::NoView,
        6 => NotOpened::NoMetalLayer,
        other => NotOpened::UnknownStatus(other),
    })
}

const THREAD_NAME_BYTE_COUNT: usize = 64;

/// One piece of a commit.
#[derive(Debug)]
pub enum Work {
    /// Dispatches and copies.
    Compute(RecordedList),
    /// A whole render pass.
    Pass(RecordedList),
    Upscale(Upscale, &'static UpscaleResultWords),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Committed {
    pub commit: u64,
    /// Commands left out because their memory had no address for the GPU.
    pub skipped_command_count: u64,
}

/// What the library says of the times of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimesOfACommit {
    Given { ticks: Vec<u64>, ticks_a_second: u64 },
    /// The GPU has not run the commit yet: ask again.
    NotRunYet,
    /// Not timed, given before, or the device has no such clock.
    None,
}

/// A list was refused, and nothing was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The place of the list in what was to be committed.
    pub work: u64,
    /// The status as `native/metal4_list_words.h` numbers it.
    pub status: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub finished_commit: u64,
    /// A commit with a greater number is handed to the GPU after this was asked.
    pub last_commit: u64,
    /// What the GPU said of the first commit that failed.
    pub error: Option<String>,
    /// The number of that commit; 0 without one.
    pub failed_commit: u64,
}

#[repr(C)]
struct OpenWords {
    version: u64,
    with_frames_between: u64,
    with_the_panel: u64,
    in_the_wide_range: u64,
    status: u64,
    gpu_tests_depth_bounds: u64,
}

#[repr(C)]
struct WindowWords {
    window: u64,
    status: u64,
}

#[repr(C)]
struct WorkWords {
    kind: u64,
    words: *const u64,
    word_count: usize,
    upload_bytes: *const u8,
    upload_byte_count: usize,
    results: u64,
    place: u64,
    waits_for_ray_structures: u64,
}

#[repr(C)]
struct CommitWords {
    works: *const WorkWords,
    work_count: u64,
    status: u64,
    refused_work: u64,
    commit: u64,
    skipped_command_count: u64,
    timed: u64,
    handed_in_microseconds_ago: u64,
    way_of_the_trial: u64,
    at: commits_said::WhereACommitIs,
}

/// How the GPU spent its time.
#[derive(Clone, Copy, Debug)]
pub struct WhatTheGpuDid {
    /// The commit it worked on longest since this was last asked, and for how long.
    pub slowest_since_asked: Option<(u64, Duration)>,
    /// How long it was busy in the whole run.
    pub busy: Duration,
    /// How long it stood still in the whole run, by what it waited for: nothing was handed in,
    /// what was handed in was not begun, it was being encoded, it was committed and not started.
    pub idle: [Duration; 4],
}

#[repr(C)]
struct TimesWords {
    commit: u64,
    times: *mut u64,
    capacity: u64,
    status: u64,
    count: u64,
    ticks_a_second: u64,
}

#[repr(C)]
struct ShowWords {
    picture: u64,
    interface: u64,
    picture_is_pq: u64,
    words: *const u64,
    word_count: u64,
    results: u64,
    said: SaidOfAFrame,
    commit: u64,
}

#[repr(C)]
struct ProgressWords {
    finished_commit: u64,
    last_commit: u64,
    has_failed: u64,
    failed_commit: u64,
    message: [u8; MESSAGE_BYTE_COUNT],
}

#[repr(C)]
struct WaitWords {
    commit: u64,
    milliseconds: u64,
    has_run: u64,
}

#[repr(C)]
struct RayStructureSizesWords {
    words: *const u64,
    word_count: u64,
    is_answered: u64,
    structure_byte_count: u64,
    build_scratch_byte_count: u64,
    refit_scratch_byte_count: u64,
}

#[repr(C)]
struct RayStructureWords {
    byte_count: u64,
    structure: u64,
    resource_id: u64,
}

#[repr(C)]
struct KeptRayStructuresWords {
    first_bytes: u64,
    keeps: u64,
    takes_the_bytes: u64,
}

#[repr(C)]
struct SampleCountsWords {
    counts: u64,
    place_count: u64,
}

#[repr(C)]
struct SharedBufferWords {
    byte_count: u64,
    buffer: u64,
    gpu_address: u64,
    bytes: u64,
}

/// Memory the processor and the GPU both read and write: zeroed when made, resident from then
/// on, and its maker's to give back (`NativeLibrary::give_back`, by the handle's number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedBuffer {
    pub handle: BufferHandle,
    pub address: GpuAddress,
    /// The same bytes for the processor, until the buffer is given back.
    pub bytes: NonNull<u8>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub frames_between: bool,
    /// The counter of frames a second in the corner of the picture is shown from the start.
    pub panel: bool,
    /// The window shows light above the desktop's white: pictures for BT.2100 PQ as they
    /// are, those for sRGB with their white at the desktop's.
    pub wide_range: bool,
}

mod calls_inside;
mod commits_said;
pub mod step_counts;
mod pipelines;
mod streamed_textures;
mod textures_programs_write;
pub use calls_inside::{CallsInside, calls_inside_now};
pub use commits_said::{PieceOfACommit, said_of_the_pieces};
pub use textures_programs_write::TextureProgramsWrite;

type CallIntoTheLibrary = unsafe extern "system" fn(library: u64, entry: u32, words: *mut c_void) -> i32;

/// The library, open. It is never closed: what it made stands as long as the process.
#[derive(Clone, Copy, Debug)]
pub struct NativeLibrary {
    call: CallIntoTheLibrary,
    library: u64,
    gpu_tests_depth_bounds: bool,
}

impl NativeLibrary {
    /// # Safety
    /// `call` runs the entry of that number of `library`, the library of `native/library.h`.
    #[cfg_attr(not(any(windows, feature = "gpu-tests")), expect(dead_code, reason = "no library in the unit tests"))]
    unsafe fn open(call: CallIntoTheLibrary, library: u64, options: Options) -> Result<Self, NotOpened> {
        let mut this = Self { call, library, gpu_tests_depth_bounds: false };
        let mut words = OpenWords {
            version: VERSION,
            with_frames_between: options.frames_between.into(),
            with_the_panel: options.panel.into(),
            in_the_wide_range: options.wide_range.into(),
            status: 0,
            gpu_tests_depth_bounds: 0,
        };
        this.enter(Entry::Open, &mut words);
        this.gpu_tests_depth_bounds = words.gpu_tests_depth_bounds != 0;
        well(words.status).map(|()| this)
    }

    /// `T` is the words of `entry`: each entry is called in one place of this file.
    pub(crate) fn enter<T>(&self, entry: Entry, words: &mut T) {
        let status = self.enter_or_status(entry, words);
        assert!(status == 0, "{}", commits_said::said_of_a_status(entry, status));
    }

    /// As `enter`, for a caller that says more of a call that did not come back: the status
    /// Wine gave, 0 where the entry ran to its end. After any other status the native side
    /// may hold locks for good: nothing more is asked of it.
    fn enter_or_status<T>(&self, entry: Entry, words: &mut T) -> i32 {
        let _inside = calls_inside::entered(entry);
        // SAFETY: as `open` was promised; the words are the entry's and live over the call.
        unsafe { (self.call)(self.library, entry as u32, std::ptr::from_mut(words).cast()) }
    }

    /// Whether the GPU the lists are encoded for has the depth bounds test, as the device
    /// itself said when the library was opened: a list that sets bounds is refused whole
    /// where it has not.
    pub fn gpu_tests_depth_bounds(&self) -> bool {
        self.gpu_tests_depth_bounds
    }

    /// The game's window, by the handle Windows has for it: frames are shown there from now on.
    pub fn use_window(&self, window: u64) -> Result<(), NotOpened> {
        let mut words = WindowWords { window, status: 0 };
        self.enter(Entry::UseWindow, &mut words);
        well(words.status)
    }

    /// Commits the works in their order, behind everything committed before.
    ///
    /// # Safety
    /// Every handle in the lists is the address of a live Metal object of the kind it names,
    /// and every address in them is of resident memory until the commit has run.
    pub unsafe fn commit(&self, works: &[Work]) -> Result<Committed, Refused> {
        // SAFETY: the caller's promise.
        unsafe { self.commit_timed_or_not(works, false, Duration::ZERO, 0) }
    }

    /// The GPU's clock in front of and behind each piece of the commit `commit`, which was
    /// committed `timed`: two words a piece in the order of the pieces. Given once.
    pub fn times_of_a_commit(&self, commit: u64, piece_count: usize) -> TimesOfACommit {
        let mut times = vec![0u64; 2 * piece_count];
        let mut words = TimesWords {
            commit,
            times: times.as_mut_ptr(),
            capacity: times.len() as u64,
            status: 2,
            count: 0,
            ticks_a_second: 0,
        };
        self.enter(Entry::TimesOfACommit, &mut words);
        match words.status {
            0 if words.ticks_a_second != 0 => {
                times.truncate(words.count as usize);
                TimesOfACommit::Given {
                    ticks: times,
                    ticks_a_second: words.ticks_a_second,
                }
            }
            1 => TimesOfACommit::NotRunYet,
            _ => TimesOfACommit::None,
        }
    }

    /// As `commit`; `timed` asks the GPU to note its clock around each piece
    /// (`times_of_a_commit`). Not timed, nothing is made or written for it. `handed_in_ago`:
    /// how long the game's work has waited for this commit (`WhatTheGpuDid::idle`).
    /// `way_of_the_trial`: for what is tried on the native side (`seamsWayOfTheTrial`), 0 without a trial.
    ///
    /// # Safety
    /// As `commit`.
    pub unsafe fn commit_timed_or_not(&self, works: &[Work], timed: bool, handed_in_ago: Duration, way_of_the_trial: u64) -> Result<Committed, Refused> {
        let words_of_the_upscales: Vec<_> = works
            .iter()
            .map(|work| if let Work::Upscale(upscale, _) = work { upscale.words() } else { Default::default() })
            .collect();
        let of_a_list = |kind: u64, list: &RecordedList| WorkWords {
            kind,
            words: list.words().as_ptr(),
            word_count: list.words().len(),
            upload_bytes: list.upload_bytes().as_ptr(),
            upload_byte_count: list.upload_bytes().len(),
            results: 0,
            place: list.place(),
            waits_for_ray_structures: u64::from(list.waits_for_ray_structures()),
        };
        let pieces = || works.iter().map(PieceOfACommit::of).collect::<Vec<_>>();
        let works: Vec<WorkWords> = works
            .iter()
            .zip(&words_of_the_upscales)
            .map(|(work, upscale)| match work {
                Work::Compute(list) => of_a_list(0, list),
                Work::Pass(list) => of_a_list(1, list),
                Work::Upscale(_, results) => WorkWords {
                    kind: 2,
                    words: upscale.as_ptr(),
                    word_count: upscale.len(),
                    upload_bytes: std::ptr::null(),
                    upload_byte_count: 0,
                    results: results.address(),
                    place: 0,
                    waits_for_ray_structures: 1,
                },
            })
            .collect();
        let mut words = CommitWords {
            works: works.as_ptr(),
            work_count: works.len() as u64,
            status: 0,
            refused_work: 0,
            commit: 0,
            skipped_command_count: 0,
            timed: u64::from(timed),
            handed_in_microseconds_ago: handed_in_ago.as_micros() as u64,
            way_of_the_trial,
            at: Default::default(),
        };
        let status = self.enter_or_status(Entry::Commit, &mut words);
        assert!(
            status == 0,
            "{}; the commit was {}; it has {}",
            commits_said::said_of_a_status(Entry::Commit, status),
            commits_said::said_of_where_a_commit_was(words.at, &pieces()),
            said_of_the_pieces(&pieces())
        );
        if words.status != 0 {
            return Err(Refused { work: words.refused_work, status: words.status });
        }
        Ok(Committed { commit: words.commit, skipped_command_count: words.skipped_command_count })
    }

    /// Shows the picture, drawn by `list` (`present::present_list`), as one commit. Nothing,
    /// counted by reason in `results`, when no frame was committed. `said` is for the
    /// panel over the frame.
    ///
    /// # Safety
    /// `picture` is the address of a live texture that is resident, and so is
    /// `interface`: the game's own picture of its interface, laid over the picture and over a
    /// frame made in between. `picture_is_pq`: it is encoded for BT.2100 PQ, not for sRGB.
    pub unsafe fn show(
        &self,
        picture: TextureHandle,
        interface: Option<TextureHandle>,
        picture_is_pq: bool,
        list: &RecordedList,
        results: &'static PresentResultWords,
        said: SaidOfAFrame,
    ) -> Option<u64> {
        let mut words = ShowWords {
            picture: picture.0,
            interface: interface.map_or(0, |texture| texture.0),
            picture_is_pq: picture_is_pq.into(),
            words: list.words().as_ptr(),
            word_count: list.words().len() as u64,
            results: results.address() as u64,
            said,
            commit: 0,
        };
        self.enter(Entry::Show, &mut words);
        (words.commit != 0).then_some(words.commit)
    }

    /// Shows or hides the counter of frames a second, from the next frame on.
    pub fn show_panel(&self, is_shown: bool) {
        self.enter(Entry::ShowPanel, &mut u64::from(is_shown));
    }

    /// The menu of settings in the middle of the frames, from the next one on: its title, then headings (`#`
    /// in front) and rows (name, a tab, value), then the keys, a line each; `selected` counts the rows. Nothing
    /// takes it away.
    pub fn show_menu(&self, menu: Option<(&str, u32)>) {
        let (text, selected) = menu.unwrap_or(("", 0));
        let mut words = [text.as_ptr() as u64, text.len() as u64, u64::from(selected)];
        self.enter(Entry::ShowMenu, &mut words);
    }

    pub fn progress(&self) -> Progress {
        let mut words = ProgressWords { finished_commit: 0, last_commit: 0, has_failed: 0, failed_commit: 0, message: [0; MESSAGE_BYTE_COUNT] };
        self.enter(Entry::Progress, &mut words);
        let message = words.message.split(|&byte| byte == 0).next().unwrap_or_default();
        Progress {
            finished_commit: words.finished_commit,
            last_commit: words.last_commit,
            error: (words.has_failed != 0).then(|| String::from_utf8_lossy(message).into_owned()),
            failed_commit: words.failed_commit,
        }
    }

    pub fn what_the_gpu_did(&self) -> WhatTheGpuDid {
        let mut words = [0u64; 7];
        self.enter(Entry::SlowestCommit, &mut words);
        let [commit, microseconds, busy, idle @ ..] = words;
        WhatTheGpuDid {
            slowest_since_asked: (commit != 0).then_some((commit, Duration::from_micros(microseconds))),
            busy: Duration::from_micros(busy),
            idle: idle.map(Duration::from_micros),
        }
    }

    /// Names the thread that calls, for tools that look at the threads.
    pub fn a_thread_begins(&self, name: &str) {
        let mut words = [0u8; THREAD_NAME_BYTE_COUNT];
        // The last byte stays the end of the text.
        for (place, byte) in words[..THREAD_NAME_BYTE_COUNT - 1].iter_mut().zip(name.bytes()) {
            *place = byte;
        }
        self.enter(Entry::AThreadBegins, &mut words);
    }

    /// Whether the GPU has run the commit within the time.
    pub fn wait(&self, commit: u64, at_most: Duration) -> bool {
        let milliseconds = u64::try_from(at_most.as_millis()).unwrap_or(u64::MAX);
        let mut words = WaitWords { commit, milliseconds, has_run: 0 };
        self.enter(Entry::Wait, &mut words);
        words.has_run != 0
    }

    /// Resident for every commit from now on.
    ///
    /// # Safety
    /// `allocation` is the address of a live texture, buffer, heap or ray structure.
    pub unsafe fn make_resident(&self, allocation: u64) {
        self.enter(Entry::MakeResident, &mut { allocation });
    }

    /// Nothing where the device has no such memory or `byte_count` is 0.
    pub fn make_shared_buffer(&self, byte_count: u64) -> Option<SharedBuffer> {
        let mut words = SharedBufferWords { byte_count, buffer: 0, gpu_address: 0, bytes: 0 };
        self.enter(Entry::MakeSharedBuffer, &mut words);
        let bytes = NonNull::new(words.bytes as *mut u8)?;
        (words.buffer != 0).then_some(SharedBuffer { handle: BufferHandle(words.buffer), address: GpuAddress(words.gpu_address), bytes })
    }

    /// The counts of samples the passes of the lists add to, by place
    /// (`PassCommand::CountSamples`): there as long as the process. Who gives out the places
    /// puts zero at a place before its first use and reads it when the commit has run.
    pub fn sample_counts(&self) -> Option<&'static [AtomicU64]> {
        let mut words = SampleCountsWords { counts: 0, place_count: 0 };
        self.enter(Entry::SampleCounts, &mut words);
        let counts = NonNull::new(words.counts as *mut AtomicU64)?;
        // SAFETY: the library's word: that many counts of 64 bits, shared with the GPU, which
        // only adds whole counts, and never taken away.
        Some(unsafe { std::slice::from_raw_parts(counts.as_ptr(), usize::try_from(words.place_count).ok()?) })
    }

    /// What the steps of the lists have counted so far, and the first records they found
    /// beyond a bound.
    pub fn step_counts(&self) -> Option<step_counts::StepCounts> {
        let mut words = SampleCountsWords { counts: 0, place_count: 0 };
        self.enter(Entry::StepCounts, &mut words);
        let counts = NonNull::new(words.counts as *mut std::sync::atomic::AtomicU32)?;
        // SAFETY: the library's word: that many words of 32 bits, shared with the GPU, which
        // writes whole words, and never taken away.
        let words = unsafe { std::slice::from_raw_parts(counts.as_ptr(), usize::try_from(words.place_count).ok()?) };
        step_counts::StepCounts::of_words(words)
    }

    /// Lets go of a resident allocation once the commit after this has run.
    ///
    /// # Safety
    /// As `make_resident`. The caller's hold on it passes to the library, and no list that is
    /// recorded later names it.
    pub unsafe fn give_back(&self, allocation: u64) {
        self.enter(Entry::GiveBack, &mut { allocation });
    }
}

/// The structures are their maker's to give back (`NativeLibrary::give_back`, by the handle's
/// number).
impl StructureMaker for NativeLibrary {
    fn sizes_of(&mut self, shape: &StructureShape) -> Option<StructureSizes> {
        let shape = shape.to_words();
        let mut words = RayStructureSizesWords {
            words: shape.as_ptr(),
            word_count: shape.len() as u64,
            is_answered: 0,
            structure_byte_count: 0,
            build_scratch_byte_count: 0,
            refit_scratch_byte_count: 0,
        };
        self.enter(Entry::RayStructureSizes, &mut words);
        (words.is_answered != 0).then_some(StructureSizes {
            structure_byte_count: words.structure_byte_count,
            build_scratch_byte_count: words.build_scratch_byte_count,
            refit_scratch_byte_count: words.refit_scratch_byte_count,
        })
    }

    fn make_structure(&mut self, byte_count: u64) -> Option<MadeStructure> {
        let mut words = RayStructureWords { byte_count, structure: 0, resource_id: 0 };
        self.enter(Entry::MakeRayStructure, &mut words);
        (words.structure != 0).then_some(MadeStructure { handle: StructureHandle(words.structure), resource_id: words.resource_id })
    }

    fn keeps_structures(&mut self) -> bool {
        let mut words = KeptRayStructuresWords {
            first_bytes: 0,
            keeps: 0,
            takes_the_bytes: 0,
        };
        self.enter(Entry::KeptRayStructures, &mut words);
        words.keeps != 0
    }

    fn takes_kept_bytes(&mut self, first_bytes: u64) -> bool {
        let mut words = KeptRayStructuresWords {
            first_bytes,
            keeps: 0,
            takes_the_bytes: 0,
        };
        self.enter(Entry::KeptRayStructures, &mut words);
        words.takes_the_bytes != 0
    }
}

/// The library as Wine loads it.
#[cfg(windows)]
mod in_the_game {
    use super::{CallIntoTheLibrary, NativeLibrary, NotOpened, Options};
    use std::ffi::{CStr, c_void};

    /// The question of `NtQueryVirtualMemory` for a module's native half (Wine's own).
    const NATIVE_HALF_OF_A_MODULE: i32 = 1000;
    const THIS_PROCESS: isize = -1;

    type QueryMemory = unsafe extern "system" fn(isize, *const c_void, i32, *mut u64, usize, *mut usize) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *const c_void;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Wine exports the function, or since version 12 a word that holds its address.
    unsafe fn call_into_native_code(ntdll: *mut c_void) -> *const c_void {
        let of_name = |name: &CStr| unsafe { GetProcAddress(ntdll, name.as_ptr()) };
        let function = of_name(c"__wine_unix_call");
        if !function.is_null() {
            return function;
        }
        let word = of_name(c"__wine_unix_call_dispatcher").cast::<*const c_void>();
        if word.is_null() { word.cast() } else { unsafe { *word } }
    }

    impl NativeLibrary {
        /// Loads the library at `path`; Wine finds its native half by the name.
        pub fn load(path: &str, options: Options) -> Result<Self, NotOpened> {
            // SAFETY: loader calls with ended names; the functions have the types Wine exports.
            unsafe {
                let module = LoadLibraryW(wide(path).as_ptr());
                let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
                if module.is_null() || ntdll.is_null() {
                    return Err(NotOpened::NoLibrary);
                }
                let query = GetProcAddress(ntdll, c"NtQueryVirtualMemory".as_ptr());
                let call = call_into_native_code(ntdll);
                if query.is_null() || call.is_null() {
                    return Err(NotOpened::NoLibrary);
                }
                let query: QueryMemory = std::mem::transmute(query);
                let call: CallIntoTheLibrary = std::mem::transmute(call);
                let mut library = 0;
                let status = query(THIS_PROCESS, module, NATIVE_HALF_OF_A_MODULE, &mut library, size_of::<u64>(), std::ptr::null_mut());
                if status != 0 || library == 0 {
                    return Err(NotOpened::NoLibrary);
                }
                Self::open(call, library, options)
            }
        }
    }
}

/// The library linked into a test.
#[cfg(all(feature = "gpu-tests", target_os = "macos"))]
mod in_a_test {
    use super::{NativeLibrary, Options};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    const ENTRY_COUNT: usize = 64;

    unsafe extern "C" {
        /// Nothing where the library has no entry of that number.
        static __wine_unix_call_funcs: [Option<unsafe extern "C" fn(*mut c_void) -> i32>; ENTRY_COUNT];
    }

    unsafe extern "system" fn call(_library: u64, entry: u32, words: *mut c_void) -> i32 {
        unsafe { __wine_unix_call_funcs[entry as usize].map_or(-1, |entry| entry(words)) }
    }

    impl NativeLibrary {
        /// Opened once in a process, as in the game: what it holds is the process's.
        pub fn linked() -> Self {
            static OPEN: OnceLock<NativeLibrary> = OnceLock::new();
            // SAFETY: the table is the library's, called by its numbers.
            *OPEN.get_or_init(|| unsafe { Self::open(call, 0, Options::default()) }.expect("a Metal 4 queue"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = include_str!("../native/library.h");

    #[test]
    fn both_sides_have_the_same_numbers() {
        for (name, number) in [
            ("VERSION", VERSION),
            ("OPEN", Entry::Open as u64),
            ("USE_WINDOW", Entry::UseWindow as u64),
            ("COMMIT", Entry::Commit as u64),
            ("SHOW", Entry::Show as u64),
            ("PROGRESS", Entry::Progress as u64),
            ("WAIT", Entry::Wait as u64),
            ("MAKE_RESIDENT", Entry::MakeResident as u64),
            ("GIVE_BACK", Entry::GiveBack as u64),
            ("RAY_STRUCTURE_SIZES", Entry::RayStructureSizes as u64),
            ("MAKE_RAY_STRUCTURE", Entry::MakeRayStructure as u64),
            ("MAKE_SHARED_BUFFER", Entry::MakeSharedBuffer as u64),
            ("KEPT_RAY_STRUCTURES", Entry::KeptRayStructures as u64),
            ("SHOW_MENU", Entry::ShowMenu as u64),
            ("SAMPLE_COUNTS", Entry::SampleCounts as u64),
            ("STEP_COUNTS", Entry::StepCounts as u64),
            ("MAKE_COMPUTE_PIPELINE", Entry::MakeComputePipeline as u64),
            ("MAKE_RENDER_PIPELINE", Entry::MakeRenderPipeline as u64),
            ("KEEP_ARCHIVES", Entry::KeepArchives as u64),
            ("WRITE_ARCHIVES", Entry::WriteArchives as u64),
            ("TILE_MEASURES", Entry::TileMeasures as u64),
            ("STREAMED_TEXTURE", Entry::StreamedTexture as u64),
            ("TILE_HEAP", Entry::TileHeap as u64),
            ("CHANGE_TILES", Entry::ChangeTiles as u64),
            ("STREAMED_VIEW", Entry::StreamedView as u64),
            ("STAGING", Entry::Staging as u64),
            ("DEVICE_MEMORY", Entry::DeviceMemory as u64),
            ("LET_A_VIEW_GO", Entry::LetAViewGo as u64),
            ("TEXTURE_PROGRAMS_WRITE", Entry::TextureProgramsWrite as u64),
            ("TIMES_OF_A_COMMIT", Entry::TimesOfACommit as u64),
            ("SLOWEST_COMMIT", Entry::SlowestCommit as u64),
            ("A_THREAD_BEGINS", Entry::AThreadBegins as u64),
            ("TEXTURE_OVER_PAGES", Entry::TextureOverPages as u64),
            ("MAP_PAGES", Entry::MapPages as u64),
            ("THREAD_NAME_BYTE_COUNT", THREAD_NAME_BYTE_COUNT as u64),
            ("MESSAGE_BYTE_COUNT", MESSAGE_BYTE_COUNT as u64),
        ] {
            let line = format!("GRAPHICS_LAYER_LIBRARY_{name} = {number}");
            assert!(HEADER.contains(&line), "{line}");
        }
    }
}
