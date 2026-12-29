//! The processes with Apple's shader converter in them. The converter takes one program at a
//! time in a process, so as many run as programs are converted at once: each call takes one
//! that has nothing to do, or starts one. They end when this process does, however it ends:
//! what they read from is closed then.
use crate::conversion::{read, write};
use crate::{ConvertProgram, TakeAnswer};
use std::ffi::c_void;
use std::io;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// Names the program `host-converter`.
const PROGRAM: &str = "HOST_CONVERTER_PROGRAM";

struct Converter {
    process: Child,
    to: ChildStdin,
    from: ChildStdout,
}

impl Converter {
    fn start() -> io::Result<Self> {
        let program = std::env::var_os(PROGRAM).ok_or_else(|| io::Error::other(format!("{PROGRAM} names no program")))?;
        let mut process = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (to, from) = process.stdin.take().zip(process.stdout.take()).ok_or(io::ErrorKind::BrokenPipe)?;
        Ok(Self { process, to, from })
    }

    fn answer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        write(&mut self.to, request).and_then(|()| read(&mut self.from))
    }
}

static WITHOUT_WORK: Mutex<Vec<Converter>> = Mutex::new(Vec::new());

fn answered(request: &[u8]) -> io::Result<Vec<u8>> {
    let waiting = WITHOUT_WORK.lock().unwrap_or_else(PoisonError::into_inner).pop();
    let mut converter = waiting.map_or_else(Converter::start, Ok)?;
    match converter.answer(request) {
        Ok(answer) => {
            WITHOUT_WORK.lock().unwrap_or_else(PoisonError::into_inner).push(converter);
            Ok(answer)
        }
        // The converter has fallen over this program; the next one gets another process.
        Err(why) => {
            let _ = converter.process.kill();
            let end = converter.process.wait()?;
            Err(io::Error::other(format!("the converter's process ended ({end}): {why}")))
        }
    }
}

/// # Safety
/// `words` is a `ConvertProgram` whose request stands during the call.
pub unsafe extern "C" fn convert_program(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    let words = unsafe { &mut *words.cast::<ConvertProgram>() };
    // SAFETY: as the caller says.
    let request = unsafe { std::slice::from_raw_parts(words.request, words.request_byte_count as usize) };
    let (answer, status) = match answered(request) {
        Ok(answer) => (answer, 0),
        Err(why) => (why.to_string().into_bytes(), 1),
    };
    words.answer_byte_count = answer.len() as u64;
    words.answer = Box::into_raw(Box::new(answer)) as u64;
    status
}

/// # Safety
/// `words` is a `TakeAnswer` with an answer of `convert_program` not taken yet, and room for it.
pub unsafe extern "C" fn take_answer(words: *mut c_void) -> i32 {
    // SAFETY: as the caller says.
    unsafe {
        let TakeAnswer { answer, out } = words.cast::<TakeAnswer>().read();
        let answer = Box::from_raw(answer as *mut Vec<u8>);
        std::ptr::copy_nonoverlapping(answer.as_ptr(), out, answer.len());
    }
    0
}
