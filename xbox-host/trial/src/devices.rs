//! The sound hardware and the controllers, in the order of the game's own start.
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcA, WM_KEYDOWN, WM_KEYUP};

type Object = *const *const usize;

#[link(name = "AcpHal", kind = "raw-dylib")]
unsafe extern "system" {
    fn ApuCreateHeap(with_a_cache: u32, without: u32) -> i32;
    fn ApuAlloc(address: *mut *mut u8, of_the_hardware: *mut u32, byte_count: u32, alignment: u32, kind: u32) -> i32;
    fn ApuIsVirtualAddressValid(address: *const u8, alignment: u32) -> bool;
    fn ApuMapVirtualAddress(address: *const u8) -> u32;
    fn ApuMapApuAddress(address: u32) -> *mut u8;
    fn AcpHalAllocateShapeContexts(streams: *mut [usize; 11]) -> i32;
    fn AcpHalCreate(out: *mut Object) -> i32;
}

#[link(name = "xapu", kind = "raw-dylib")]
unsafe extern "system" {
    fn XApuConnect(name: *mut c_void, shared: *mut *mut u8, connection: *mut usize) -> i32;
    fn XApuEnqueueCommand(connection: usize, command: *const u32, flags: u32) -> i32;
    fn XApuGetResultCount(connection: usize, flags: u32) -> u32;
    fn XApuDequeueResult(connection: usize, answer: *mut [u32; 16]) -> i32;
}

#[link(name = "GameInput", kind = "raw-dylib")]
unsafe extern "system" {
    #[link_ordinal(1)]
    fn GameInputCreate(out: *mut Object) -> i32;
}

fn hardware_memory() -> bool {
    let mut address = std::ptr::null_mut();
    // SAFETY: the calls of the game's start, with variables that outlive them.
    unsafe {
        ApuCreateHeap(1 << 20, 1 << 20) >= 0
            && ApuAlloc(&mut address, std::ptr::null_mut(), 0x2_2E00, 0x800, 2) >= 0
            && ApuIsVirtualAddressValid(address, 0x800)
            && !ApuIsVirtualAddressValid((&raw const address).cast(), 8)
            && ApuMapApuAddress(ApuMapVirtualAddress(address)) == address
    }
}

type Submit = unsafe extern "system" fn(Object, u32, u32, u32, *const u32, u32) -> i32;

/// A stream of one frame that is none: its place is silent, and the stream is over.
///
/// # Safety
/// `record` is the first of the decoder's streams.
unsafe fn a_stream_is_begun_and_over(hardware: Object, record: *mut u32) -> bool {
    const BEGIN: u32 = 5;
    const IS_TAKEN: u32 = 0x12;
    let mut packet = std::ptr::null_mut();
    // SAFETY: the memory of the hardware, a packet and behind it the room for samples and for
    // the overlap; the record as the game fills it.
    unsafe {
        if ApuAlloc(&mut packet, std::ptr::null_mut(), 0x2800, 0x800, 2) < 0 {
            return false;
        }
        packet.write_bytes(0, 0x2800);
        // One frame, of 100 bits.
        packet.copy_from_nonoverlapping([1 << 2, 0, 1, 0, 0, 200].as_ptr(), 6);
        packet.add(0x800).write_bytes(0xff, 0x1700);
        let at = ApuMapVirtualAddress(packet);
        let words = [1 | 1 << 20 | 23 << 22, 4 << 20 | 3 << 27 | 1 << 31, 32, 0, 0, at, at, at + 0x800, at + 0x1F00, 0];
        for (place, word) in words.into_iter().enumerate() {
            record.add(place).write_volatile(word);
        }
        let submit = std::mem::transmute::<usize, Submit>((*hardware).add(2).read());
        submit(hardware, BEGIN, u32::MAX, u32::MAX, &0, 0);
        let started = Instant::now();
        while record.read_volatile() >> 27 != 4 && started.elapsed() < Duration::from_secs(2) {
            std::thread::yield_now();
        }
        submit(hardware, IS_TAKEN, u32::MAX, u32::MAX, [0, 4].as_ptr(), 0);
        let samples = std::slice::from_raw_parts(packet.add(0x800), 0x500);
        record.read_volatile() >> 20 == 4 << 7 | 23 << 2
            && record.add(9).read_volatile() == 4
            && samples[..0x400].iter().all(|byte| *byte == 0)
            && samples[0x400..].iter().all(|byte| *byte == 0xff)
    }
}

fn wave_decoder() -> bool {
    type Connect = unsafe extern "system" fn(Object, u32, u32) -> i32;
    let mut streams = [0_usize; 11];
    streams[2] = 0x15E;
    let mut hardware: Object = std::ptr::null();
    let messages = 0xC0;
    // SAFETY: as above; the methods are the ones the game calls at these places.
    unsafe {
        AcpHalAllocateShapeContexts(&mut streams) >= 0
            && ApuIsVirtualAddressValid(streams[7] as *const u8, 64)
            && AcpHalCreate(&mut hardware) >= 0
            && std::mem::transmute::<usize, Connect>((*hardware).read())(hardware, 0x1000, 0x1000) >= 0
            && std::mem::transmute::<usize, Submit>((*hardware).add(2).read())(hardware, 2, 0xF0F0_F0F0, u32::MAX, &messages, 0) >= 0
            && a_stream_is_begun_and_over(hardware, streams[7] as *mut u32)
    }
}

/// A stream is opened, one frame of silence is decoded, and both are answered.
fn speech_decoder() -> bool {
    let mut shared = std::ptr::null_mut();
    let mut connection = 0;
    // SAFETY: as above; the packet and the room for its frame lie in the shared memory.
    unsafe {
        if XApuConnect(std::ptr::null_mut(), &mut shared, &mut connection) < 0 {
            return false;
        }
        let out = shared.add(0x14000);
        shared.write(0xF8);
        out.cast::<f32>().write(1.0);
        let halves = |address: *mut u8| [address.addr() as u32, (address.addr() >> 32) as u32];
        let ([packet, packet_high], [frame, frame_high]) = (halves(shared), halves(out));
        let open = [1, 5, 0, 0, 0, 0, 1];
        let decode = [3, 5, 0, 0, 0, 0, 0, 48_000_f32.to_bits(), 1, 960, 1, packet, packet_high, 0xF00, frame, frame_high];
        XApuEnqueueCommand(connection, open.as_ptr(), 0);
        XApuEnqueueCommand(connection, decode.as_ptr(), 0);
        let started = Instant::now();
        while XApuGetResultCount(connection, 0) < 2 && started.elapsed() < Duration::from_secs(2) {
            std::thread::yield_now();
        }
        let mut answers = [[0; 16]; 2];
        answers.iter_mut().all(|answer| XApuDequeueResult(connection, answer) >= 0)
            && answers.map(|answer| (answer[0], answer[1], answer[13])) == [(1, 5, 0), (3, 5, 0xF00)]
            && out.cast::<f32>().read().abs() < 1e-4
    }
}

/// The game gives its packets on the thread that mixes all its sound: the call only takes them.
fn speech_takes_no_time() -> bool {
    // SAFETY: only sleeps.
    unsafe { asks_for_no_time() };
    const PACKETS: usize = 400;
    let (mut shared, mut connection) = (std::ptr::null_mut(), 0);
    let mut encoder = opus_pure::OpusEncoder::new(48_000, 1, opus_pure::Application::Audio).expect("an encoder");
    // SAFETY: as above; each packet has a place of its own, and all one room.
    unsafe {
        if XApuConnect(std::ptr::null_mut(), &mut shared, &mut connection) < 0 {
            return false;
        }
        let halves = |address: *mut u8| [address.addr() as u32, (address.addr() >> 32) as u32];
        let [frame, frame_high] = halves(shared.add(0x14000));
        XApuEnqueueCommand(connection, [1, 5, 0, 0, 0, 0, 1].as_ptr(), 0);
        let mut commands = Vec::new();
        for number in 0..128 {
            let sound: Vec<f32> =
                (0..960).map(|at| ((number * 960 + at) as f32 * 0.05).sin() * 0.4 + ((at * at) as f32).sin() * 0.1).collect();
            let place = shared.add(number * 0x280);
            let byte_count = encoder.encode(&sound, 960, std::slice::from_raw_parts_mut(place, 0x280)).expect("a packet") as u32;
            let [packet, packet_high] = halves(place);
            commands.push([3, 5, 0, 0, 0, 0, 0, 0, 1, 960, byte_count, packet, packet_high, 0xF00, frame, frame_high]);
        }
        let begin = Instant::now();
        let mut longest = Duration::ZERO;
        for number in 0..PACKETS {
            let call = Instant::now();
            XApuEnqueueCommand(connection, commands[number % 128].as_ptr(), 0);
            longest = longest.max(call.elapsed());
        }
        let given = begin.elapsed();
        while XApuGetResultCount(connection, 0) < PACKETS as u32 + 1 && begin.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let each = begin.elapsed() / PACKETS as u32;
        println!("     a packet of speech takes {each:?}; {PACKETS} were given in {given:?}, the slowest call {longest:?}");
        each < Duration::from_millis(1) && given < Duration::from_millis(40)
    }
}

unsafe extern "system" fn when_a_device_changes(_: u64, told: *const c_void, device: Object, _: u64, now: u32, before: u32) {
    const CONNECTED_WITH_INPUT: u32 = 1 | 2;
    if (now, before) == (CONNECTED_WITH_INPUT, 0) {
        // SAFETY: the variable of the check that runs.
        unsafe { &*told.cast::<AtomicPtr<*const usize>>() }.store(device.cast_mut(), Ordering::Relaxed);
    }
}

/// The buttons of the newest reading of the player's controller.
///
/// # Safety
/// `input` is the object of `GameInputCreate`, `device` the one it told of.
unsafe fn buttons(input: Object, device: Object) -> Option<u32> {
    type Newest = unsafe extern "system" fn(Object, u32, Object, *mut Object) -> i32;
    type Gamepad = unsafe extern "system" fn(Object, *mut [u32; 7]) -> bool;
    type Release = unsafe extern "system" fn(Object) -> u32;
    let (mut reading, mut state) = (std::ptr::null(), [0; 7]);
    // SAFETY: the methods of the public header, with room for what they answer.
    unsafe {
        if std::mem::transmute::<usize, Newest>((*input).add(4).read())(input, GAMEPAD, device, &mut reading) < 0 {
            return None;
        }
        let is_read = std::mem::transmute::<usize, Gamepad>((*reading).add(22).read())(reading, &mut state);
        std::mem::transmute::<usize, Release>((*reading).add(2).read())(reading);
        is_read.then_some(state[0])
    }
}

const GAMEPAD: u32 = 0x40000;

unsafe extern "C" {
    fn asks_for_no_time();
}

/// The game's own test: it leaves out a device whose information does not name gamepads among
/// its input.
///
/// # Safety
/// `device` is the one the input object told of.
unsafe fn is_a_gamepad(device: Object) -> bool {
    type GetInformation = unsafe extern "system" fn(Object) -> *const u32;
    const SUPPORTED_INPUT: usize = 0x68 / 4;
    // SAFETY: the method of the public header; its answer is a `GameInputDeviceInfo`.
    unsafe { std::mem::transmute::<usize, GetInformation>((*device).add(3).read())(device).add(SUPPORTED_INPUT).read() & GAMEPAD != 0 }
}

/// The one controller is told of at once, and a key the window hears of is a button of it.
fn controller() -> bool {
    type Register = unsafe extern "system" fn(
        Object,
        Object,
        u32,
        u32,
        u32,
        *const c_void,
        unsafe extern "system" fn(u64, *const c_void, Object, u64, u32, u32),
        *mut u64,
    ) -> i32;
    type Forget = unsafe extern "system" fn(Object, u64, u64) -> bool;
    const ENTER: usize = 0x0D;
    const A: u32 = 0x4;
    const X: u32 = 0x10;
    let (mut input, mut token) = (std::ptr::null(), 0);
    let told = AtomicPtr::<*const usize>::default();
    // SAFETY: as above; the window procedure is the one the game leaves its messages to.
    unsafe {
        let is_told = GameInputCreate(&mut input) >= 0
            && std::mem::transmute::<usize, Register>((*input).add(9).read())(
                input,
                std::ptr::null(),
                GAMEPAD,
                1,
                2,
                (&raw const told).cast(),
                when_a_device_changes,
                &mut token,
            ) >= 0;
        let device = told.load(Ordering::Relaxed).cast_const();
        if !is_told || token == 0 || device.is_null() {
            return false;
        }
        let hears = |message, key, place: isize| {
            DefWindowProcA(std::ptr::null_mut(), message, key, place << 16);
            buttons(input, device)
        };
        let after = |message| hears(message, ENTER, 0x1C);
        let is_heard = is_a_gamepad(device) && after(WM_KEYDOWN) == Some(A) && after(WM_KEYUP) == Some(0);
        // The key where an American keyboard has B, on one that has N there.
        let is_heard = is_heard && hears(WM_KEYDOWN, b'N'.into(), 0x30) == Some(X) && hears(WM_KEYUP, b'N'.into(), 0x30) == Some(0);
        std::mem::transmute::<usize, Forget>((*input).add(13).read())(input, token, 5000) && is_heard
    }
}

#[link(name = "chad", kind = "raw-dylib")]
unsafe extern "system" {
    fn XDspActivate(connection: u64, wanted: *const Room, status: *mut *const [u32; 4], filter: *mut usize) -> i32;
    fn XDspSubmitCommand(filter: usize, command: *const EchoOfABlock, number: *mut u32) -> i32;
    fn XDspDeactivate(filter: usize) -> i32;
}

#[repr(C, packed(4))]
struct Room {
    /// Kind, options, the length of a block, channels.
    numbers: [u32; 4],
    length: u32,
    response: *const f32,
}

#[repr(C)]
struct EchoOfABlock {
    gains: [f32; 2],
    voice: *const f32,
    out: *mut f32,
    zero: u64,
}

/// A room of six seconds that throws the voice back once, at once: its spectrum is 1, -1, 1...
fn a_room_answers() -> bool {
    const BLOCK: usize = 1024;
    const BLOCKS: usize = 280;
    let mut response = vec![0.0_f32; BLOCKS * 2 * BLOCK];
    (0..BLOCK).for_each(|frequency| response[2 * frequency] = if frequency % 2 == 0 { 1.0 } else { -1.0 });
    let room = Room { numbers: [1, 2, 1024, 2], length: response.len() as u32, response: response.as_ptr() };
    let voice: Vec<f32> = (0..2 * BLOCK).map(|index| (index as f32 / 40.0).sin() / 2.0).collect();
    let mut out = vec![0.0_f32; 2 * BLOCK];
    let command = EchoOfABlock { gains: [1.0; 2], voice: voice.as_ptr(), out: out.as_mut_ptr(), zero: 0 };
    let (mut status, mut filter, mut number) = (std::ptr::null(), 0, 0);
    // SAFETY: all of it outlives the filter.
    unsafe {
        let is_taken = XDspActivate(1, &room, &mut status, &mut filter) == 0;
        let begin = std::time::Instant::now();
        let is_done = is_taken && (1..=20).all(|_| XDspSubmitCommand(filter, &command, &mut number) == 0);
        println!("     an echo of 6 s in two channels takes {:?} for a block of 21 ms", begin.elapsed() / 20);
        let is_told = is_done && number == 20 && status.read_volatile()[1] == number && status.read_volatile()[3] == 0;
        let is_heard = voice.iter().zip(&out).skip(BLOCK / 4).all(|(voice, out)| (voice * 2.0 - out).abs() < 0.02);
        is_told && is_heard && XDspDeactivate(filter) == 0
    }
}

pub fn checks() -> [(&'static str, bool); 6] {
    [
        ("the sound hardware's memory has addresses of both kinds", hardware_memory()),
        ("a stream of waves is begun, heard and over", wave_decoder()),
        ("a packet of speech is decoded and answered", speech_decoder()),
        ("the game does not wait for its speech", speech_takes_no_time()),
        ("a voice comes back from a room", a_room_answers()),
        ("a key is a button of the controller the game is told of", controller()),
    ]
}
