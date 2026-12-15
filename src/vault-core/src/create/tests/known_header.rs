//! One header of each kind made outside this crate, from `vault_format.md` with libsodium and a separate BLAKE3
//! (`_docs/03_implementation/spikes/AZ-4010_known_header.py`). Every other test here would also pass with a wrong
//! label, a wrong Argon2 variant or another order of the random bytes.

use super::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// A no-break space, a letter in decomposed form and a space at the end, so the prepared text differs.
const TYPED: &str = "\u{00A0}qZ7!vR2#pL9@ \u{0438}\u{0306} ";

const CREATED: &str = "\
    010000000000000001000102030405060708090a0b0c0d0e0f000100000000000300000001505152535455565758595a5b5c5d5e5f6061\
    62636465666768696a6b6c6d6e6f7071727374757677521c8642bcf5e7c6a806adf1a746c2a84d5bd42c776ad1cb4751be42bd07b62963\
    bcb093010971b8be413afd7064b73878797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f90c7d8a3a4257341f91290f8c5a21282\
    aea46252b2da01572169caf5baded1a6acd78a6a907a8afe5509b24a3f3c9d70909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6\
    a70351dbdf9aea40b2c6cedc6bc0fe867198102afaa80ce372edeaf568fec3297a015a73a256e37c0b263b641df48c3c3065721dca493c\
    fe89402e527aef1ff036a713ccf3a946424381e9717c1437d6d3f7181a208ab89bb8d65968f577600cbda3455103e8a7c7681e42548804\
    603292ccb3bf1aeb314c5a477a0e77ad4643548d3ba4578bdbf2d4e6327cf42c7f8168b14ae0d7750dc35fe245fb09646bae2c7bb00752\
    96ceb37533afa65775ae36e103ada29d8123a79a51768ca90810e6ed34ad892b4ecb6614c2a5207be70d2b16dd33ecdb9f40287b963bac\
    81882e1027571fe7054229a2febc4f21d0e6cfc0e6e20668eff7c9d7cbc665f9a79127528f8da080ef55e6d2295967fa9a9fda0b9c5af2\
    d83b5d5f1136b33415c834484824f817feca9ad03951451c043bdac196694cb015f4872f00165269d4a03c957a21ee664bbd76d114bad0\
    fee79e7b7573f1";

const REWRAPPED: &str = "\
    010000000000000002000102030405060708090a0b0c0d0e0f000200000000000400000001a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9\
    babbbcbdbebfc0c1c2c3c4c5c6c7c8c9cacbcccdcecf96e93696b0299acefa3b12b915a2f284485ab3237f778246c11784e651212e500e\
    ee1987444e419c537d989d2976e5a378797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f90c7d8a3a4257341f91290f8c5a21282\
    aea46252b2da01572169caf5baded1a6acd78a6a907a8afe5509b24a3f3c9d70909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6\
    a70351dbdf9aea40b2c6cedc6bc0fe867198102afaa80ce372edeaf568fec3297a015a73a256e37c0b263b641df48c3c3065721dca493c\
    fe89402e527aef1ff036a713ccf3a946424381e9717c1437d6d3f7181a208ab89bb8d65968f577600cbda3455103e8a7c7681e42548804\
    603292ccb3bf1aeb314c5a477a0e77ad4643548d3ba4578bdbf2d4e6327cf42c7f8168b14ae0d7750dc35fe245fb09646bae2c7bb00752\
    96ceb37533afa65775ae36e103ada29d8123a79a51768ca90810e6ed34ad892b4ecb6614c2a5207be70d2b16dd33ecdb9f40287b963bac\
    81882e1027571fe7054229a2febc4f21d0e6cfc0e6e20668eff7c9d7cbc665f9a79127528f8da080ef55e6d2295967fa9a9fda0b9c5af2\
    d83b5d5f1136b33415c834484824f817feca9ad03951451c043bdac1966924d2942f93d0511d2f453655173b7bd47a5bfcc89f0483341b\
    c01743c1eac099";

/// Random bytes that count up.
struct Replay(u8);

impl RandomSource for Replay {
    fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError> {
        for byte in dest {
            *byte = self.0;
            self.0 = self.0.wrapping_add(1);
        }
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn headers_are_byte_for_byte_those_of_the_written_format() {
    // Arrange
    let params = KdfParams {
        m_cost_kib: 131_072,
        t_cost: 4,
        p_cost: 1,
    };

    // Act
    let created = create_vault(TYPED, "Папери", KdfParams::default(), &mut Replay(0))
        .expect("a valid passphrase and name");
    let rewrapped = rewrap_header(
        &created.vault,
        &created.header_bytes,
        SECOND,
        params,
        None,
        &mut Replay(0xA8),
    )
    .expect("a valid change");

    // Assert
    assert_eq!(hex(&created.header_bytes), CREATED);
    assert_eq!(hex(&rewrapped.header_bytes), REWRAPPED);
}
