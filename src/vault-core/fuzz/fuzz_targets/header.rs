//! ST-19-5, AC-61: no header of a hostile server opens, crashes the client or takes much memory. The input is XORed
//! over a genuine header, so 557 zero bytes are that header and a small input is a small change.
#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use vault_core::{KdfParams, NewVault, Platform, RandomSource, VaultError, unlock_with_recovery};

struct Counted(u8);

impl RandomSource for Counted {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            self.0 = self.0.wrapping_add(1);
            *byte = self.0;
        }
        Ok(())
    }
}

static VAULT: LazyLock<NewVault> = LazyLock::new(|| {
    let passphrase = "correct horse battery staple wagon";
    vault_core::create_vault(passphrase, "Papers", KdfParams::default(), &mut Counted(0))
        .expect("a valid passphrase and name")
});

fuzz_target!(|data: &[u8]| {
    let genuine = VAULT.header_bytes.iter().chain(std::iter::repeat(&0));
    let sent: Vec<u8> = data.iter().zip(genuine).map(|(a, b)| a ^ b).collect();

    // The recovery key needs no Argon2, so one input takes microseconds; the checks before the keys are the same ones.
    let opened = unlock_with_recovery(&sent, &VAULT.recovery_key, None, Platform::Native);

    assert_eq!(opened.is_ok(), sent == VAULT.header_bytes);
});
