//! Where the game keeps what the controls need, for ONE build of it: the image with the time
//! stamp and the size below (SHA-256 of the file: e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993).
//! From WinMac's `title_controls.rs`. For any other image nothing here is used, the keys act as
//! on foot and the mouse is a stick.
pub const TIME_STAMP: u32 = 0x6af7_83d4;
pub const IMAGE_BYTE_COUNT: u32 = 0x0b06_d000;

/// Bytes that are 0 while the player plays: the front end, and the three ways to pause.
pub const NOT_PLAYING: [u64; 4] = [0x0984_8c01, 0x0abb_e2e0, 0x0abb_e2e1, 0x0744_6278];
/// The address of the player's person.
pub const PLAYER: u64 = 0x0ab5_6e38;
/// The address of the pool of people; the second where the first is empty.
pub const POOL_OF_PEOPLE: [u64; 2] = [0x0abb_6918, 0x0abb_e7d8];
/// The tables of components: of people, and one for each kind of thing.
pub const COMPONENTS_OF_PEOPLE: u64 = 0x0abb_eeb8;
pub const COMPONENTS_BY_KIND: u64 = 0x0abb_f3b0;
/// The game's clock in milliseconds.
pub const CLOCK: u64 = 0x0abb_ef40;

/// A function with the whole instructions it begins with.
pub struct Function {
    pub at: usize,
    pub begins: &'static [u8],
}

/// Fills the block of a camera with how far the player looked.
pub const LOOK: Function = Function { at: 0x00e4_e3d0, begins: &[0x41, 0x57, 0x41, 0x56, 0x56] };
/// Makes the view of a frame of the camera.
pub const MAKE_THE_VIEW: Function = Function { at: 0x0087_4e80, begins: &[0x41, 0x57, 0x41, 0x56, 0x56] };
/// Runs once a frame while the map is open.
pub const MAP_GOES_ON: Function = Function { at: 0x0232_2ea0, begins: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55] };

/// What the menus call for the address of a movie, and the function that it is.
pub const ADDRESS_OF_A_MOVIE: u64 = 0x062f_3388;
/// Gives a text to one of the menus' strings. Only called.
pub const GIVE_A_TEXT: usize = 0x00eb_ba60;
/// Finds a class of a movie by its name (`ApplicationDomain.getDefinition`).
pub const FIND_A_CLASS: Function = Function { at: 0x058f_2b90, begins: &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60] };
