//! What the game asked for and did not get: each kind by its name, counted. The only place that
//! counts it.
use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::{Mutex, PoisonError};

pub struct Counted(Mutex<BTreeMap<(&'static str, String), u64>>);

static REFUSED: Counted = Counted::new();

/// Files the game looked for, through whichever function. Many are there only on some
/// consoles; the game goes on without them.
pub static NOT_THERE: Counted = Counted::new();

impl Counted {
    const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    /// True for the first of its kind.
    pub fn count(&self, asked: &'static str, what: impl Display) -> bool {
        let mut counted = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let times = counted.entry((asked, what.to_string())).or_default();
        *times += 1;
        *times == 1
    }

    /// One line each.
    pub fn report(&self) -> String {
        let counted = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        counted.iter().map(|((asked, what), times)| format!("{times:>8}  {asked}: {what}\n")).collect()
    }
}

/// `asked` is the function or method the game called; `why` names the reason, the same words
/// for the same reason. Said once, when it first happens.
pub fn refuse(asked: &'static str, why: impl Display) {
    let why = why.to_string();
    if REFUSED.count(asked, &why) {
        eprintln!("host: refused {asked}: {why}");
    }
}

/// For what the host cannot do and has no way to tell the game, which would go on with whatever
/// lies there instead: the run ends, with its record.
pub fn give_up(asked: &'static str, why: impl Display) -> ! {
    let why = why.to_string();
    refuse(asked, &why);
    #[cfg(windows)]
    crate::start::the_end::the_host_gives_up(&format!("{asked}: {why}"));
    #[cfg(not(windows))]
    panic!("{asked}: {why}")
}

pub fn report() -> String {
    REFUSED.report()
}
