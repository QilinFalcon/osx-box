//! The controllers of the Mac, by its GameController framework.
use super::{Controller, MOST_CONTROLLERS, ReadControllers};
use objc2::rc::{Retained, autoreleasepool};
use objc2_game_controller::{GCController, GCControllerButtonInput, GCControllerDirectionPad, GCExtendedGamepad};
use std::ffi::c_void;

/// # Safety
/// `words` is a `ReadControllers` whose `out` has room for `MOST_CONTROLLERS`.
pub unsafe extern "C" fn read_controllers(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let ReadControllers { out } = unsafe { words.cast::<ReadControllers>().read() };
    let mut read = [Controller::default(); MOST_CONTROLLERS];
    autoreleasepool(|_| {
        // SAFETY: the framework's list is a copy, and its values may be read on any thread.
        unsafe {
            let connected = GCController::controllers();
            let with_sticks = connected.iter().filter_map(|controller| Some((controller.extendedGamepad()?, controller)));
            for (place, (pad, controller)) in read.iter_mut().zip(with_sticks) {
                *place = Controller { name: Retained::as_ptr(&controller).addr() as u64, ..state(&pad) };
            }
        }
    });
    // SAFETY: as the caller says.
    unsafe { (out as *mut [Controller; MOST_CONTROLLERS]).write(read) };
    0
}

/// # Safety
/// `stick` is of a connected controller.
unsafe fn position(stick: &GCControllerDirectionPad) -> [f32; 2] {
    // SAFETY: as the caller says.
    unsafe { [stick.xAxis().value(), stick.yAxis().value()] }
}

/// # Safety
/// As above.
unsafe fn state(pad: &GCExtendedGamepad) -> Controller {
    let pressed = |button: Option<Retained<GCControllerButtonInput>>| button.is_some_and(|button| unsafe { button.isPressed() });
    // SAFETY: as the caller says.
    unsafe {
        let cross = pad.dpad();
        // In the order of the bits of `Controller::buttons`.
        let buttons = [
            Some(pad.buttonMenu()),
            pad.buttonOptions(),
            Some(pad.buttonA()),
            Some(pad.buttonB()),
            Some(pad.buttonX()),
            Some(pad.buttonY()),
            Some(cross.up()),
            Some(cross.down()),
            Some(cross.left()),
            Some(cross.right()),
            Some(pad.leftShoulder()),
            Some(pad.rightShoulder()),
            pad.leftThumbstickButton(),
            pad.rightThumbstickButton(),
        ];
        let buttons = buttons.into_iter().enumerate().map(|(bit, button)| u32::from(pressed(button)) << bit).sum();
        Controller {
            name: 0,
            buttons,
            triggers: [pad.leftTrigger().value(), pad.rightTrigger().value()],
            left_stick: position(&pad.leftThumbstick()),
            right_stick: position(&pad.rightThumbstick()),
        }
    }
}
