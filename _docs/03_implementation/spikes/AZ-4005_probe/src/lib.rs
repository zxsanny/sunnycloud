//! AZ-4005, the browser leg: one Argon2id v0x13 derivation, p = 1, 32-byte output, per call.
use argon2::{Algorithm, Argon2, Params, Version};

/// The first key byte, so that the work cannot be optimised away; -1 when the derivation fails.
#[unsafe(no_mangle)]
pub extern "C" fn derive(m_mib: u32, t: u32, run: u32) -> i32 {
    let Ok(params) = Params::new(m_mib * 1024, t, 1, Some(32)) else {
        return -1;
    };
    let mut key = [0u8; 32];
    // The block memory is allocated inside the call, as in one unlock.
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(b"correct horse battery staple!", &[run as u8; 16], &mut key)
        .map_or(-1, |()| i32::from(key[0]))
}
