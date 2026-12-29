//! Stands in the game's place: x86-64, imports by the same names, one check for each thing the
//! game relies on. Prints a line for each and ends with how many failed.
//!
//! With the path of a program it also checks that each of that program's imports is there, and,
//! where `WINMAC_MSC_LIB` names Apple's converter, that the shader programs in it are converted.
#[cfg(windows)]
mod devices;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod graphics;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod names;
#[cfg(windows)]
mod program;
#[cfg(windows)]
mod programs;
#[cfg(windows)]
mod xbox_system;

#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcA, WM_DESTROY};

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut checks = program::checks().to_vec();
    checks.push(("nothing can be written into the program's folder", std::fs::write("a new file", "").is_err()));
    checks.extend(memory::checks());
    checks.extend(graphics::checks());
    checks.extend(xbox_system::checks());
    checks.extend(files::checks());
    checks.extend(devices::checks());
    if std::env::var_os("HOST_LIGHT_PACKS").is_some() {
        checks.push(("an archive that has given back its disk is read as it was", files::holes_are_filled("G:/navmeshes.rpf")?));
    }
    if let Some(program) = std::env::args().nth(1) {
        let (not_found, count) = names::not_found(program.as_ref())?;
        not_found.iter().for_each(|name| println!("     no {name}"));
        println!("     {} of {count} imports not found", not_found.len());
        checks.push(("every import of the program is there", not_found.is_empty()));
        if std::env::var_os("WINMAC_MSC_LIB").is_some() {
            let (count, converted) = programs::converted(program.as_ref())?;
            println!("     {converted} of {count} shader programs in it converted");
            checks.push(("the shader programs in it are converted", converted == count && count != 0));
        }
    }
    for (what, holds) in &checks {
        println!("{} {what}", if *holds { "pass" } else { "FAIL" });
    }
    let failed = checks.iter().filter(|(_, holds)| !holds).count();
    println!("{} checks, {failed} failed", checks.len());
    if failed == 0 {
        // The last check: the message of a window that is gone ends the program, with 0.
        // SAFETY: a message for no window.
        unsafe { DefWindowProcA(std::ptr::null_mut(), WM_DESTROY, 0, 0) };
        println!("FAIL the end of the window ends the program");
    }
    std::process::exit(1);
}

#[cfg(not(windows))]
fn main() {}
