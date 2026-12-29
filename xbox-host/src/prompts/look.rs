//! Which pictures the prompts show: the Xbox's while the player holds a controller, otherwise
//! the keys, which do not do the same everywhere.
use crate::input::player::{Doing, Player};
use std::sync::atomic::{AtomicU8, Ordering};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Xbox,
    OnFoot,
    Driving,
    Flying,
    Menu,
    Map,
}

static NOW: AtomicU8 = AtomicU8::new(Look::Menu as u8);

impl Look {
    pub const ALL: [Self; 6] = [Self::Xbox, Self::OnFoot, Self::Driving, Self::Flying, Self::Menu, Self::Map];

    pub fn of(player: Player, holds_a_controller: bool) -> Self {
        match player {
            _ if holds_a_controller => Self::Xbox,
            Player { does: Doing::LooksAtTheMap, .. } => Self::Map,
            Player { is_in_a_menu: true, .. } => Self::Menu,
            Player { does: Doing::Driving, .. } => Self::Driving,
            Player { does: Doing::Flying, .. } => Self::Flying,
            Player { does: Doing::OnFoot, .. } => Self::OnFoot,
        }
    }

    /// The player who sees this look; none for the Xbox's.
    pub fn player(self) -> Option<Player> {
        let doing = |does| Some(Player { does, ..Player::default() });
        match self {
            Self::Xbox => None,
            Self::OnFoot => doing(Doing::OnFoot),
            Self::Driving => doing(Doing::Driving),
            Self::Flying => doing(Doing::Flying),
            Self::Menu => Some(Player { is_in_a_menu: true, ..Player::default() }),
            Self::Map => doing(Doing::LooksAtTheMap),
        }
    }

    /// The game's pictures follow in their next frame.
    pub fn show(self) {
        NOW.store(self as u8, Ordering::Relaxed);
    }

    pub fn now() -> Self {
        Self::ALL[usize::from(NOW.load(Ordering::Relaxed))]
    }
}
