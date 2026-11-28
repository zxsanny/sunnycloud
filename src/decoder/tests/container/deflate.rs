//! The zlib writer of the corpus's decompression bombs: a stream that inflates to a short prefix and
//! then a long run of one byte at about 1000:1 (the ratio of zlib's own best effort on such a run).
//! Only the harness writes these streams; libpng and libvips in the image read them. The PNG chunk
//! framing is `common::media::png_chunk`.

/// A zlib stream (RFC 1950) that inflates to `prefix` followed by `count` bytes `fill`, `count` at
/// least 1. `fill` is 0 or in 11..=244 (see [`deflate`]).
pub fn zlib(prefix: &[u8], fill: u8, count: u64) -> Vec<u8> {
    let mut stream = vec![0x78, 0x01];
    stream.extend(deflate(prefix, fill, count));
    stream.extend_from_slice(&adler32(prefix, fill, count).to_be_bytes());
    stream
}

/// Huffman codes as (bits, length), bit-reversed: deflate packs codes from their most significant bit
/// into a stream that fills each byte from its least significant bit.
type Code = (u64, u32);

/// The raw deflate data (RFC 1951): `prefix` in a stored block, then one dynamic-Huffman block whose
/// codes hold only the literal `fill`, the length 258, the end of block and the distance 1. One
/// literal starts the run, so each further 258 bytes cost a 1-bit length and a 1-bit distance code.
/// The unused literals are written as runs of zero code lengths of 11 to 138 (code 18), hence the
/// range of `fill`.
fn deflate(prefix: &[u8], fill: u8, count: u64) -> Vec<u8> {
    // Canonical codes of the code-length alphabet (symbol 18 has length 1, symbols 1 and 2 length 2)
    // and of the literal/length alphabet (285 has length 1, `fill` and 256 length 2).
    const LENGTH_1: Code = (0b01, 2);
    const LENGTH_2: Code = (0b11, 2);
    const LITERAL_FILL: Code = (0b01, 2);
    const END_OF_BLOCK: Code = (0b11, 2);
    assert!(count >= 1, "the run starts with one literal");
    assert!(
        fill == 0 || (11..=244).contains(&fill),
        "fill {fill}: the unused literals around it are runs of 11 or more"
    );
    let mut bits = Bits::default();
    if !prefix.is_empty() {
        let len = u16::try_from(prefix.len()).expect("a stored block holds at most 65535 bytes");
        bits.push((0b000, 3)); // BFINAL 0, BTYPE 00: stored
        bits.align();
        bits.bytes(&len.to_le_bytes());
        bits.bytes(&(!len).to_le_bytes());
        bits.bytes(prefix);
    }
    bits.push((0b101, 3)); // BFINAL 1, BTYPE 10: dynamic Huffman
    bits.push((29, 5)); // HLIT: 286 literal/length codes
    bits.push((0, 5)); // HDIST: 1 distance code
    bits.push((14, 4)); // HCLEN: 18 code-length codes
    // Their lengths in the order 16 17 18 0 8 7 9 6 10 5 11 4 12 3 13 2 14 1.
    for length in [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2] {
        bits.push((length, 3));
    }
    // The 287 code lengths: `fill` and 256 are 2, length symbol 285 is 1, the one distance code is
    // 1, every other literal/length symbol is 0.
    bits.zero_lengths(u64::from(fill));
    bits.push(LENGTH_2);
    bits.zero_lengths(255 - u64::from(fill));
    bits.push(LENGTH_2);
    bits.zero_lengths(28);
    bits.push(LENGTH_1);
    bits.push(LENGTH_1);
    bits.push(LITERAL_FILL);
    // Length 258 (code 0) and distance 1 (code 0): two zero bits per match.
    bits.zeros(2 * ((count - 1) / 258));
    for _ in 0..(count - 1) % 258 {
        bits.push(LITERAL_FILL);
    }
    bits.push(END_OF_BLOCK);
    bits.finish()
}

/// Adler-32 of `prefix` and `count` bytes `fill`: after n such bytes `a` grows by n * fill and `b` by
/// n * a + fill * n (n + 1) / 2.
fn adler32(prefix: &[u8], fill: u8, count: u64) -> u32 {
    const MOD: u128 = 65_521;
    let (mut a, mut b) = (1_u128, 0_u128);
    for &byte in prefix {
        a = (a + u128::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    let (n, fill) = (u128::from(count), u128::from(fill));
    b = (b + n % MOD * a + fill * (n * (n + 1) / 2 % MOD)) % MOD;
    a = (a + n % MOD * fill) % MOD;
    u32::try_from(b << 16 | a).expect("two 16-bit halves")
}

/// Bits packed from the least significant end, as deflate stores them.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

impl Bits {
    fn push(&mut self, (value, count): Code) {
        self.acc |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.count -= 8;
        }
    }

    /// `count` zero bits at once: whole zero bytes go straight to the output.
    fn zeros(&mut self, count: u64) {
        let total = u64::from(self.count) + count;
        let bytes = usize::try_from(total / 8).expect("fits memory");
        if bytes > 0 {
            self.out.push(self.acc as u8);
            self.out.resize(self.out.len() + bytes - 1, 0);
            self.acc = 0;
        }
        self.count = u32::try_from(total % 8).expect("under 8");
    }

    /// `count` zero code lengths as code-18 runs of 11 to 138 (the code-length code of symbol 18 is
    /// one zero bit, its 7 extra bits the run less 11).
    fn zero_lengths(&mut self, mut count: u64) {
        assert!(count == 0 || count >= 11, "a run of {count} zero lengths");
        while count > 0 {
            let run = if count > 138 && count - 138 < 11 {
                count - 11
            } else {
                count.min(138)
            };
            self.push((0, 1));
            self.push((run - 11, 7));
            count -= run;
        }
    }

    fn align(&mut self) {
        if self.count > 0 {
            self.out.push(self.acc as u8);
            self.acc = 0;
            self.count = 0;
        }
    }

    fn bytes(&mut self, bytes: &[u8]) {
        assert_eq!(self.count, 0, "raw bytes start on a byte boundary");
        self.out.extend_from_slice(bytes);
    }

    fn finish(mut self) -> Vec<u8> {
        self.align();
        self.out
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::*;
    use crate::common::media::crc32;

    /// What the host's `gzip -dc` inflates from the deflate data in a gzip member (its CRC-32 and
    /// length are checked by gzip).
    fn gunzip(deflated: &[u8], expected: &[u8]) -> Vec<u8> {
        let mut member = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        member.extend_from_slice(deflated);
        member.extend_from_slice(&crc32(expected).to_le_bytes());
        member.extend_from_slice(&(expected.len() as u32).to_le_bytes());
        let mut child = Command::new("gzip")
            .arg("-dc")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the host's gzip");
        child
            .stdin
            .take()
            .expect("gzip stdin")
            .write_all(&member)
            .expect("feed gzip");
        let output = child.wait_with_output().expect("gzip output");
        assert!(
            output.status.success(),
            "gzip refused the stream: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    #[test]
    fn a_stream_inflates_to_its_prefix_and_its_run_and_carries_their_adler32() {
        for (prefix, fill, count) in [
            (&b""[..], 0, 1),
            (&b""[..], 0, 258 * 3 + 2),
            (&b"\x00\x00\x00\x84acsp header"[..], 0, 70_000),
            (&b""[..], b'A', 70_000),
            (&b"key"[..], b'A', 1),
        ] {
            // Arrange
            let mut expected = prefix.to_vec();
            expected.resize(prefix.len() + count as usize, fill);

            // Act
            let inflated = gunzip(&deflate(prefix, fill, count), &expected);

            // Assert
            assert_eq!(inflated, expected, "prefix {prefix:?}, {count} x {fill}");
            let (mut a, mut b) = (1_u32, 0_u32);
            for &byte in &expected {
                a = (a + u32::from(byte)) % 65_521;
                b = (b + a) % 65_521;
            }
            assert_eq!(adler32(prefix, fill, count), b << 16 | a);
        }
    }

    #[test]
    fn a_gib_run_takes_about_a_thousandth_of_its_size() {
        // Arrange
        let gib = 1_u64 << 30;

        // Act
        let stream = zlib(&[], b'A', gib);

        // Assert
        assert!((stream.len() as u64) < gib / 1000, "{} bytes", stream.len());
    }
}
