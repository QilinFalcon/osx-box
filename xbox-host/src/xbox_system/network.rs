//! The network as the runtime tells of it: ready, and without a connection.
use super::answers::{Object, REGISTRATION, give, interface, registration_is_ended};
use super::codes::{Code, NO_CONNECTION};
use std::ffi::c_void;

interface!(NETWORK, refuses with NO_CONNECTION, "the host has no connection", {
    0x18 => "XNetworkingQueryPreferredLocalUdpMultiplayerPort",
    0x20 => "XNetworkingQueryPreferredLocalUdpMultiplayerPortAsync",
    0x28 => "XNetworkingQueryPreferredLocalUdpMultiplayerPortAsyncResult",
    0x40 => "XNetworkingQuerySecurityInformationForUrlAsync",
    0x48 => "XNetworkingQuerySecurityInformationForUrlAsyncResultSize",
    0x50 => "XNetworkingQuerySecurityInformationForUrlAsyncResult",
    0x70 => "XNetworkingVerifyServerCertificate",
    0x78 => connection, 0x80 => register, 0x88 => registration_is_ended,
});

/// `XNetworkingConnectivityHint`.
#[repr(C)]
#[derive(Debug)]
struct Connection {
    level: u32,
    cost: u32,
    kind_of_interface: u32,
    is_known: bool,
    is_near_its_limit: bool,
    is_over_its_limit: bool,
    is_abroad: bool,
}

/// `XNetworkingConnectivityLevelHint::None`, `XNetworkingConnectivityCostHint::Unrestricted`.
const NO_LEVEL: u32 = 1;
const FREE: u32 = 1;

/// The game waits for a change while the state is not known.
unsafe extern "system" fn connection(_: *const Object, out: *mut Connection) -> Code {
    let none = Connection {
        level: NO_LEVEL,
        cost: FREE,
        kind_of_interface: 0,
        is_known: true,
        is_near_its_limit: false,
        is_over_its_limit: false,
        is_abroad: false,
    };
    // SAFETY: the game's variable.
    unsafe { give(out, none) }
}

unsafe extern "system" fn register(
    _: *const Object,
    _queue: *const c_void,
    _context: *const c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> Code {
    // SAFETY: the game's variable.
    unsafe { give(out, REGISTRATION) }
}
