//! A process with Apple's shader converter: reads one program after the other from its input
//! and answers each on its output, until the input is closed. `WINMAC_MSC_LIB` names the
//! converter's library.
#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    host_native::with_the_converter::answer_all()
}

#[cfg(not(target_os = "macos"))]
fn main() {}
