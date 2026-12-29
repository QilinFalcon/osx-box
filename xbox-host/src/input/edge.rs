//! `GameInput` as the game calls it: it asks for the newest reading, and for the one before.
use super::history::{History, Reading};
use super::watching::{begin, now, seen};
use crate::calls::edge::watched_table;
use crate::refusals::refuse;
use host_native::Controller;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Once, OnceLock};
use windows_core::{AsImpl, HRESULT, IUnknown, IUnknown_Vtbl, Interface, implement, interface};

const DONE: HRESULT = HRESULT(0);
const NOT_SUPPORTED: HRESULT = HRESULT(0x8007_0032_u32 as i32);
/// `GAMEINPUT_E_...`
const NO_SUCH_DEVICE: HRESULT = HRESULT(0x838A_0002_u32 as i32);
const NO_SUCH_READING: HRESULT = HRESULT(0x838A_0003_u32 as i32);

/// `GameInputKindGamepad`.
const GAMEPAD: u32 = 0x40000;
/// `GameInputDeviceConnected | GameInputDeviceInputEnabled`.
const CONNECTED: u32 = 1 | 2;
const NOT_CONNECTED: u32 = 0;
/// `GameInputFamilyXboxOne`.
const XBOX: u32 = 1;

/// `GameInputDeviceCallback`.
type WhenADeviceChanges =
    unsafe extern "system" fn(token: u64, context: *const c_void, device: *mut c_void, microseconds: u64, now: u32, before: u32);

/// `GameInputDeviceInfo`. The game reads the name, and takes only a device whose supported input
/// says that it is a gamepad.
#[repr(C)]
struct Information {
    byte_count: u32,
    _numbers_and_versions: [u32; 7],
    name: [u64; 4],
    name_of_the_root: [u64; 4],
    family: u32,
    _capabilities: u32,
    supported_input: u32,
    _not_told: [u32; 93],
}

const _: () = assert!(std::mem::offset_of!(Information, name) == 0x20 && std::mem::offset_of!(Information, supported_input) == 0x68);

/// The names and orders of `IGameInput`, `IGameInputDevice` and `IGameInputReading` are those
/// of the public `GameInput.h`; the identifiers stand for nothing, the game asks for none.
#[interface("11be2a7e-4254-445a-9c09-ffc40f006918")]
unsafe trait Input: IUnknown {
    fn time(&self) -> u64;
    fn newest(&self, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT;
    fn next(&self, from: *mut c_void, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT;
    fn previous(&self, from: *mut c_void, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT;
    fn at_a_time(&self) -> HRESULT;
    fn when_read(&self) -> HRESULT;
    fn when_a_device_changes(
        &self,
        device: *mut c_void,
        kind: u32,
        statuses: u32,
        first: u32,
        context: *const c_void,
        tell: WhenADeviceChanges,
        token: *mut u64,
    ) -> HRESULT;
    fn when_a_system_button_changes(&self) -> HRESULT;
    fn when_a_keyboard_layout_changes(&self) -> HRESULT;
    fn stop(&self, token: u64);
    fn forget(&self, token: u64, microseconds: u64) -> bool;
    fn make_dispatcher(&self) -> HRESULT;
    fn make_a_device_of_devices(&self) -> HRESULT;
    fn find(&self, name: *const [u64; 4], out: *mut *mut c_void) -> HRESULT;
}

#[interface("31dd86fb-4c1b-408a-868f-439b3cd47125")]
unsafe trait Device: IUnknown {
    fn information(&self) -> *const Information;
    fn status(&self) -> u32;
    fn battery(&self);
    fn make_effect(&self) -> HRESULT;
    fn is_motor_on(&self) -> bool;
    fn set_gain(&self);
    fn set_haptics(&self) -> HRESULT;
    fn set_rumble(&self, strengths: *const [f32; 4]);
}

#[interface("2156947a-e1fa-4de0-a30b-d812931dbd8d")]
unsafe trait AReading: IUnknown {
    fn kind(&self) -> u32;
    fn number(&self, kind: u32) -> u64;
    fn time(&self) -> u64;
    fn device(&self, out: *mut *mut c_void);
    fn raw(&self) -> bool;
    fn axis_count(&self) -> u32;
    fn axes(&self) -> u32;
    fn button_count(&self) -> u32;
    fn buttons(&self) -> u32;
    fn switch_count(&self) -> u32;
    fn switches(&self) -> u32;
    fn key_count(&self) -> u32;
    fn keys(&self) -> u32;
    fn mouse(&self) -> bool;
    fn touch_count(&self) -> u32;
    fn touches(&self) -> u32;
    fn motion(&self) -> bool;
    fn arcade_stick(&self) -> bool;
    fn flight_stick(&self) -> bool;
    fn gamepad(&self, out: *mut GamepadState) -> bool;
}

/// `GameInputGamepadState`.
#[repr(C)]
struct GamepadState {
    buttons: u32,
    triggers: [f32; 2],
    left_stick: [f32; 2],
    right_stick: [f32; 2],
}

fn not_seen(method: &'static str) -> HRESULT {
    refuse(method, "the game was not seen to call it");
    NOT_SUPPORTED
}

/// What the game is shown of its controller.
static INFORMATION: Information = Information {
    byte_count: size_of::<Information>() as u32,
    _numbers_and_versions: [0; 7],
    name: NAME,
    name_of_the_root: NAME,
    family: XBOX,
    _capabilities: 0,
    supported_input: GAMEPAD,
    _not_told: [0; 93],
};

const NAME: [u64; 4] = [1, 0, 0, 0];

const INPUT_METHODS: usize = size_of::<Input_Vtbl>() / size_of::<usize>();
const DEVICE_METHODS: usize = size_of::<Device_Vtbl>() / size_of::<usize>();

/// `object` with its own methods, behind the three of every object, in the record of calls.
fn in_the_record<I: Interface, const COUNT: usize>(name: &str, object: I) -> I {
    let table = object.as_raw().cast::<*const *const c_void>();
    // SAFETY: an object begins with the address of its table, which has `COUNT` methods; nobody
    // else has the object yet.
    unsafe { table.write(watched_table::<COUNT>(name, table.read(), 3).as_ptr()) };
    object
}

/// # Safety
/// `address` is null or one of our objects of this interface.
unsafe fn borrowed<I: Interface>(address: &*mut c_void) -> Option<&I> {
    // SAFETY: as the caller says.
    unsafe { I::from_raw_borrowed(address) }
}

#[implement(Input)]
struct TheInput {
    controller: Device,
}

impl TheInput {
    /// # Safety
    /// `device` is ours; `out` is the game's variable.
    unsafe fn give(
        &self,
        kind: u32,
        device: *mut c_void,
        out: *mut *mut c_void,
        which: impl Fn(&mut History) -> Option<Reading>,
    ) -> HRESULT {
        if kind != GAMEPAD {
            return NO_SUCH_READING;
        }
        // SAFETY: as the caller says.
        unsafe {
            let Some(device) = borrowed::<Device>(&device) else {
                return NO_SUCH_READING;
            };
            let Some(reading) = which(&mut seen().history) else {
                return NO_SUCH_READING;
            };
            out.write(AReading::from(OneReading { of: device.clone(), reading }).into_raw());
        }
        DONE
    }

    /// The reading `step` after this one.
    ///
    /// # Safety
    /// As above, and `from` is a reading of ours.
    unsafe fn give_from(&self, from: *mut c_void, step: i64, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: as the caller says.
        unsafe {
            let Some(from) = borrowed::<AReading>(&from) else {
                return NO_SUCH_READING;
            };
            let from: &OneReading = from.as_impl();
            self.give(kind, device, out, |history| history.numbered(from.reading.number.checked_add_signed(step)?))
        }
    }
}

impl Input_Impl for TheInput_Impl {
    unsafe fn time(&self) -> u64 {
        now()
    }

    unsafe fn newest(&self, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's words.
        unsafe { self.give(kind, device, out, History::newest) }
    }

    unsafe fn next(&self, from: *mut c_void, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's words.
        unsafe { self.give_from(from, 1, kind, device, out) }
    }

    unsafe fn previous(&self, from: *mut c_void, kind: u32, device: *mut c_void, out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's words.
        unsafe { self.give_from(from, -1, kind, device, out) }
    }

    unsafe fn at_a_time(&self) -> HRESULT {
        not_seen("IGameInput::GetTemporalReading")
    }

    unsafe fn when_read(&self) -> HRESULT {
        not_seen("IGameInput::RegisterReadingCallback")
    }

    /// The game asks for controllers and for keyboards, connected or not, and to be told of
    /// those that are there before this returns. Nothing changes after that.
    unsafe fn when_a_device_changes(
        &self,
        _device: *mut c_void,
        kind: u32,
        _statuses: u32,
        _first: u32,
        context: *const c_void,
        tell: WhenADeviceChanges,
        token: *mut u64,
    ) -> HRESULT {
        static TOKENS: AtomicU64 = AtomicU64::new(1);
        let new = TOKENS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the game's variable, and its function with the words it asked for.
        unsafe {
            token.write(new);
            if kind == GAMEPAD {
                tell(new, context, self.controller.as_raw(), now(), CONNECTED, NOT_CONNECTED);
            }
        }
        DONE
    }

    unsafe fn when_a_system_button_changes(&self) -> HRESULT {
        not_seen("IGameInput::RegisterSystemButtonCallback")
    }

    unsafe fn when_a_keyboard_layout_changes(&self) -> HRESULT {
        not_seen("IGameInput::RegisterKeyboardLayoutCallback")
    }

    unsafe fn stop(&self, _token: u64) {}

    unsafe fn forget(&self, _token: u64, _microseconds: u64) -> bool {
        true
    }

    unsafe fn make_dispatcher(&self) -> HRESULT {
        not_seen("IGameInput::CreateDispatcher")
    }

    unsafe fn make_a_device_of_devices(&self) -> HRESULT {
        not_seen("IGameInput::CreateAggregateDevice")
    }

    unsafe fn find(&self, name: *const [u64; 4], out: *mut *mut c_void) -> HRESULT {
        // SAFETY: the game's words.
        unsafe {
            if *name != NAME {
                return NO_SUCH_DEVICE;
            }
            out.write(self.controller.clone().into_raw());
        }
        DONE
    }
}

#[implement(Device)]
struct TheController;

impl Device_Impl for TheController_Impl {
    unsafe fn information(&self) -> *const Information {
        &raw const INFORMATION
    }

    unsafe fn status(&self) -> u32 {
        CONNECTED
    }

    unsafe fn battery(&self) {
        let _ = not_seen("IGameInputDevice::GetBatteryState");
    }

    unsafe fn make_effect(&self) -> HRESULT {
        not_seen("IGameInputDevice::CreateForceFeedbackEffect")
    }

    unsafe fn is_motor_on(&self) -> bool {
        false
    }

    unsafe fn set_gain(&self) {
        let _ = not_seen("IGameInputDevice::SetForceFeedbackMotorGain");
    }

    unsafe fn set_haptics(&self) -> HRESULT {
        not_seen("IGameInputDevice::SetHapticMotorState")
    }

    unsafe fn set_rumble(&self, _strengths: *const [f32; 4]) {
        static SAID: Once = Once::new();
        SAID.call_once(|| refuse("IGameInputDevice::SetRumbleState", "controllers do not rumble yet, said once"));
    }
}

#[implement(AReading)]
struct OneReading {
    of: Device,
    reading: Reading,
}

impl AReading_Impl for OneReading_Impl {
    unsafe fn kind(&self) -> u32 {
        GAMEPAD
    }

    unsafe fn number(&self, _kind: u32) -> u64 {
        self.reading.number
    }

    unsafe fn time(&self) -> u64 {
        self.reading.microseconds
    }

    unsafe fn device(&self, out: *mut *mut c_void) {
        // SAFETY: the game's variable.
        unsafe { out.write(self.of.clone().into_raw()) };
    }

    unsafe fn raw(&self) -> bool {
        false
    }

    unsafe fn axis_count(&self) -> u32 {
        0
    }

    unsafe fn axes(&self) -> u32 {
        0
    }

    unsafe fn button_count(&self) -> u32 {
        0
    }

    unsafe fn buttons(&self) -> u32 {
        0
    }

    unsafe fn switch_count(&self) -> u32 {
        0
    }

    unsafe fn switches(&self) -> u32 {
        0
    }

    unsafe fn key_count(&self) -> u32 {
        0
    }

    unsafe fn keys(&self) -> u32 {
        0
    }

    unsafe fn mouse(&self) -> bool {
        false
    }

    unsafe fn touch_count(&self) -> u32 {
        0
    }

    unsafe fn touches(&self) -> u32 {
        0
    }

    unsafe fn motion(&self) -> bool {
        false
    }

    unsafe fn arcade_stick(&self) -> bool {
        false
    }

    unsafe fn flight_stick(&self) -> bool {
        false
    }

    unsafe fn gamepad(&self, out: *mut GamepadState) -> bool {
        let state = if waits_for_the_pipelines(&self.reading.state) { Controller::default() } else { self.reading.state };
        let Controller { buttons, triggers, left_stick, right_stick, .. } = state;
        // SAFETY: the game's variable.
        unsafe { out.write(GamepadState { buttons, triggers, left_stick, right_stick }) };
        true
    }
}

static HAS_BEGUN: AtomicBool = AtomicBool::new(false);

/// The player has pressed a button that reached the game.
pub fn has_begun() -> bool {
    HAS_BEGUN.load(Ordering::Relaxed)
}

/// Until the pipelines are built, which happens once, no button gets the player past the title.
/// Whoever has pressed one since is never kept again.
fn waits_for_the_pipelines(state: &Controller) -> bool {
    if has_begun() {
        return false;
    }
    let waits = crate::shader_conversion::edge::is_building();
    if !waits && state.buttons != 0 {
        HAS_BEGUN.store(true, Ordering::Relaxed);
    }
    waits
}

/// The object is made once and stays; the thread ends with the process.
///
/// # Safety
/// `out` is the game's variable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn GameInputCreate(out: *mut *mut c_void) -> HRESULT {
    static INPUT: OnceLock<usize> = OnceLock::new();
    let input = INPUT.get_or_init(|| {
        begin();
        let controller = in_the_record::<Device, DEVICE_METHODS>("IGameInputDevice", TheController.into());
        in_the_record::<Input, INPUT_METHODS>("IGameInput", TheInput { controller }.into()).into_raw().addr()
    });
    let input = *input as *mut c_void;
    // SAFETY: the object is never let go here; the game's variable gets a hold of its own.
    unsafe {
        borrowed::<Input>(&input).map_or(NOT_SUPPORTED, |input| {
            out.write(input.clone().into_raw());
            DONE
        })
    }
}
