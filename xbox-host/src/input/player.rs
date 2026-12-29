//! What the player is doing, as the game's own memory has it. The game goes on while it is
//! read, so an address may lead nowhere by then: that is no answer, and never a fault.
use super::places;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    /// Also where nothing is known.
    #[default]
    OnFoot,
    Driving,
    Flying,
    LooksAtTheMap,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Player {
    pub does: Doing,
    /// In the front end or a pause.
    pub is_in_a_menu: bool,
    pub is_unarmed: bool,
}

/// The memory of the game; `read` says no where there is none.
pub struct Memory<'a> {
    pub image: u64,
    pub read: &'a dyn Fn(u64, &mut [u8]) -> bool,
}

const VEHICLE: u8 = 2;
const PERSON: u8 = 3;
/// The kinds of a vehicle's model that fly, as bits.
const FLYING_KINDS: u32 = 0x62;
const UNARMED: u32 = 0xa271_9263;

/// The name of a thing: its place in the pool, its kind, and how often the place was used.
#[derive(Clone, Copy)]
struct Name(u32);

impl Name {
    fn place(self) -> u64 {
        (self.0 & 0x1_ffff).into()
    }

    fn kind(self) -> u8 {
        (self.0 >> 17 & 0x1f) as u8
    }
}

impl Memory<'_> {
    fn bytes<const COUNT: usize>(&self, at: u64) -> Option<[u8; COUNT]> {
        let mut bytes = [0; COUNT];
        (self.read)(at, &mut bytes).then_some(bytes)
    }

    fn byte(&self, at: u64) -> Option<u8> {
        self.bytes(at).map(u8::from_le_bytes)
    }

    fn word(&self, at: u64) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn address(&self, at: u64) -> Option<u64> {
        self.bytes(at).map(u64::from_le_bytes).filter(|address| *address != 0)
    }

    /// The thing at `at`, if it is of this kind.
    fn name(&self, at: u64, kind: u8) -> Option<Name> {
        let name = Name(self.word(at + 0x9c)?);
        (self.byte(at + 0x30)? == kind && name.kind() == kind).then_some(name)
    }

    /// The component `which` of a thing, in the tables at `tables` of the image.
    fn component(&self, tables: u64, of: Name, which: u64) -> Option<u64> {
        const NONE: u16 = 0xffff;
        let tables = self.image + tables;
        let count: u64 = self.word(tables + 0x14)?.into();
        if which >= count {
            return None;
        }
        let row = self.address(tables + 0x20)?.wrapping_add((of.place() * count + which) * 2);
        let place = self.bytes(row).map(u16::from_le_bytes).filter(|place| *place != NONE)?;
        let pool = self.address(tables + 0x30)?.wrapping_add(which * 16);
        Some(self.address(pool)?.wrapping_add(self.address(pool.wrapping_add(8))?.wrapping_mul(place.into())))
    }

    fn vehicle_of(&self, player: Name) -> Option<u64> {
        let is_vehicle = |at: &u64| self.name(*at, VEHICLE).is_some();
        let sits = || {
            let component = self.component(places::COMPONENTS_OF_PEOPLE, player, 0x47)?;
            (self.word(component + 0x10)? & 0x20 != 0).then(|| self.address(component + 0x898))?
        };
        let gets_in = || {
            let component = self.component(places::COMPONENTS_OF_PEOPLE, player, 0x46)?;
            (self.byte(component + 0xdb2)? & 1 != 0).then(|| self.address(component + 0xda0))?
        };
        sits().filter(is_vehicle).or_else(|| gets_in().filter(is_vehicle))
    }

    /// The person with this name, if the place in the pool is still theirs.
    fn person(&self, name: Name) -> Option<u64> {
        let pool = places::POOL_OF_PEOPLE.into_iter().find_map(|pool| self.address(self.image + pool))?;
        let (uses, is_used) = (self.address(pool + 0x28)?, self.word(pool + 0x30)?);
        let used = self.word(uses.wrapping_add(name.place() * 4))?;
        let is_theirs = used & is_used == is_used && used & 0x07fe_0000 == name.0 & 0xfffe_0000;
        let byte_count: u64 = self.word(pool + 8)?.into();
        is_theirs.then_some(self.address(pool)?.wrapping_add(name.place() * byte_count))
    }

    fn drives(&self, player: u64, vehicle: u64) -> Option<bool> {
        const BETWEEN_KINDS: u64 = 0x238;
        const MOST_SEATS: u8 = 16;
        let tables = places::COMPONENTS_BY_KIND + u64::from(VEHICLE) * BETWEEN_KINDS;
        let which = self.byte(self.image + tables + 0x77)?;
        let seats = self.component(tables, self.name(vehicle, VEHICLE)?, which.into())?;
        let seat_of_the_driver = self.byte(seats + 0x40).filter(|seat| *seat < MOST_SEATS)?;
        let driver = Name(self.word(seats + 0x84 + u64::from(seat_of_the_driver) * 4)?);
        Some(self.person(driver)? == player)
    }

    fn flies(&self, vehicle: u64) -> Option<bool> {
        let model = self.address(vehicle + 0x20)?;
        let kind = self.word(model + 0x1dc)?;
        Some(self.byte(model + 0x99)? & 7 == 5 && FLYING_KINDS.checked_shr(kind).is_some_and(|kinds| kinds & 1 != 0))
    }

    fn at_the_wheel(&self, player: u64, name: Name) -> Option<Doing> {
        let vehicle = self.vehicle_of(name)?;
        self.drives(player, vehicle)?.then(|| if self.flies(vehicle) == Some(true) { Doing::Flying } else { Doing::Driving })
    }

    /// `map_is_open` is not in the game's memory: the host sees the map go on.
    pub fn player(&self, map_is_open: bool) -> Player {
        let plays = places::NOT_PLAYING.iter().all(|place| self.byte(self.image + place) == Some(0));
        let player = self.address(self.image + places::PLAYER).filter(|_| plays);
        if map_is_open || player.is_none() {
            let does = if map_is_open { Doing::LooksAtTheMap } else { Doing::OnFoot };
            return Player { does, is_in_a_menu: player.is_none(), is_unarmed: false };
        }
        let known = player.and_then(|at| Some((at, self.name(at, PERSON)?)));
        let weapon = known.and_then(|(_, name)| {
            let component = self.component(places::COMPONENTS_OF_PEOPLE, name, 0x4b)?;
            self.word(component + 0x1714)
        });
        let does = known.and_then(|(at, name)| self.at_the_wheel(at, name)).unwrap_or_default();
        Player { does, is_in_a_menu: false, is_unarmed: weapon == Some(UNARMED) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Pretended(RefCell<BTreeMap<u64, u8>>);

    impl Pretended {
        fn put(&self, at: u64, value: impl Into<u64>, byte_count: usize) {
            let bytes = value.into().to_le_bytes();
            self.0.borrow_mut().extend(bytes.into_iter().take(byte_count).enumerate().map(|(index, byte)| (at + index as u64, byte)));
        }

        fn player(&self, map_is_open: bool) -> Player {
            let read = |at: u64, out: &mut [u8]| {
                let memory = self.0.borrow();
                out.iter_mut().zip(at..).all(|(byte, at)| memory.get(&at).map(|known| *byte = *known).is_some())
            };
            Memory { image: 0, read: &read }.player(map_is_open)
        }

        /// The place 0 of the pool of components `which` is `at`, and belongs to the thing at `place`.
        fn component(&self, tables: u64, place: u64, which: u64, at: u64) {
            const COUNT: u64 = 0x50;
            let (rows, pools) = (tables + 0x10_0000_0000, tables + 0x20_0000_0000);
            [(0x14, COUNT, 4), (0x20, rows, 8), (0x30, pools, 8)]
                .into_iter()
                .for_each(|(word, value, count)| self.put(tables + word, value, count));
            self.put(rows + (place * COUNT + which) * 2, 0_u64, 2);
            self.put(pools + which * 16, at, 8);
            self.put(pools + which * 16 + 8, 0x2000_u64, 8);
        }
    }

    #[test]
    fn who_sits_at_the_wheel_drives_or_flies_and_who_does_not_is_on_foot() {
        const PLAYER: u64 = 0x5000_0000 + 2 * 0x100;
        const CAR: u64 = 0x6000_0000;
        let of_vehicles = places::COMPONENTS_BY_KIND + 2 * 0x238;
        let memory = Pretended::default();
        assert_eq!(memory.player(false), Player { is_in_a_menu: true, ..Player::default() }, "nothing can be read");
        places::NOT_PLAYING.into_iter().for_each(|place| memory.put(place, 0_u8, 1));
        memory.put(places::PLAYER, PLAYER, 8);
        memory.put(PLAYER + 0x30, PERSON, 1);
        memory.put(PLAYER + 0x9c, 3_u32 << 17 | 2, 4);
        memory.component(places::COMPONENTS_OF_PEOPLE, 2, 0x4b, 0x7000_0000);
        memory.put(0x7000_1714, UNARMED, 4);
        assert_eq!(memory.player(false), Player { is_unarmed: true, ..Player::default() });

        memory.component(places::COMPONENTS_OF_PEOPLE, 2, 0x47, 0x7100_0000);
        memory.put(0x7100_0010, 0x20_u32, 4);
        memory.put(0x7100_0898, CAR, 8);
        [(0x20, 0x7200_0000_u64, 8), (0x30, VEHICLE.into(), 1), (0x9c, 2 << 17 | 7, 4)]
            .into_iter()
            .for_each(|(at, value, count)| memory.put(CAR + at, value, count));
        [(0x99, 5_u64, 1), (0x1dc, 0, 4)].into_iter().for_each(|(at, value, count)| memory.put(0x7200_0000 + at, value, count));
        memory.component(of_vehicles, 7, 0x11, 0x7300_0000);
        memory.put(of_vehicles + 0x77, 0x11_u8, 1);
        memory.put(0x7300_0040, 1_u8, 1);
        memory.put(0x7300_0088, 3_u32 << 17 | 3, 4);
        memory.put(places::POOL_OF_PEOPLE[0], 0x7400_0000_u64, 8);
        [(0, 0x5000_0000_u64, 8), (8, 0x100, 4), (0x28, 0x7500_0000, 8), (0x30, 0x8000_0000, 4)]
            .into_iter()
            .for_each(|(at, value, count)| memory.put(0x7400_0000 + at, value, count));
        [2, 3].into_iter().for_each(|place| memory.put(0x7500_0000 + place * 4, 0x8000_0000_u32 | 3 << 17, 4));
        assert_eq!(memory.player(false).does, Doing::OnFoot, "another one drives");
        memory.put(0x7300_0088, 3_u32 << 17 | 2, 4);
        assert_eq!(memory.player(false).does, Doing::Driving);
        memory.put(0x7200_01dc, 1_u32, 4);
        assert_eq!(memory.player(false).does, Doing::Flying);
        assert_eq!(memory.player(true).does, Doing::LooksAtTheMap);
    }
}
