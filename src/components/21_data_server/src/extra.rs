//! 21's own bytes inside the key bundle (D19): 04 seals them with the ring (`KeyringTransfer::seal_ring`) and hands
//! them back after the install (`InstalledRing::extra`), so they reach the data server only sealed to its key and
//! bound to its id and the bundle version.
//!
//! Format 2 (written): magic `SCKB`, format byte `2`, the replication password (u16 big endian length || UTF-8), the
//! database certificates (u8 count, per entry u16 length || one PEM certificate; two while a renewal is under way), and
//! the named takeover secrets (u16 count, per entry u8 name length || name || u16 value length || value). Nothing may
//! follow.
//!
//! Format 1 (read only): the same with, instead of the certificates, a certificate fingerprint (one byte 0 or 1, then
//! u16 length || bytes when 1). libpq cannot pin a fingerprint (decision D25), so a format 1 bundle reads as one
//! without certificates.

use zeroize::Zeroizing;

const MAGIC: &[u8; 4] = b"SCKB";
const FORMAT_VERSION: u8 = 2;
const FORMAT_FINGERPRINT: u8 = 1;

/// What a bundle carries for 21. `Debug` prints placeholders for the secrets.
pub(crate) struct BundleExtra {
    pub replication_password: Zeroizing<String>,
    /// The main database's TLS certificates, PEM, that the standby trusts (`sslrootcert`, D25): the current one, and
    /// the next one too while a renewal is under way. Empty when the main server has none.
    pub db_certificates: Vec<Vec<u8>>,
    /// Named secrets a takeover needs; empty until the takeover tasks fill it (AZ-4522 to AZ-4525).
    pub takeover_secrets: Vec<(String, Zeroizing<Vec<u8>>)>,
}

impl std::fmt::Debug for BundleExtra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BundleExtra")
            .field("replication_password", &"<redacted>")
            .field("db_certificates", &self.db_certificates.len())
            .field("takeover_secrets", &self.takeover_secrets.len())
            .finish()
    }
}

/// A part longer than its length field can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLarge;

impl BundleExtra {
    pub(crate) fn encode(&self) -> Result<Zeroizing<Vec<u8>>, TooLarge> {
        let mut bytes = Zeroizing::new(Vec::new());
        bytes.extend_from_slice(MAGIC);
        bytes.push(FORMAT_VERSION);
        put_u16_part(&mut bytes, self.replication_password.as_bytes())?;
        let certificates = u8::try_from(self.db_certificates.len()).map_err(|_| TooLarge)?;
        bytes.push(certificates);
        for certificate in &self.db_certificates {
            put_u16_part(&mut bytes, certificate)?;
        }
        let count = u16::try_from(self.takeover_secrets.len()).map_err(|_| TooLarge)?;
        bytes.extend_from_slice(&count.to_be_bytes());
        for (name, value) in &self.takeover_secrets {
            let name_len = u8::try_from(name.len()).map_err(|_| TooLarge)?;
            bytes.push(name_len);
            bytes.extend_from_slice(name.as_bytes());
            put_u16_part(&mut bytes, value)?;
        }
        Ok(bytes)
    }

    /// Reads the bytes front to back; `None` on another magic or format, any shape error or trailing bytes.
    pub(crate) fn decode(bytes: &[u8]) -> Option<BundleExtra> {
        let (format, body) = bytes.strip_prefix(MAGIC.as_slice())?.split_first()?;
        let (password, body) = take_u16_part(body)?;
        let replication_password = Zeroizing::new(String::from_utf8(password.to_vec()).ok()?);
        let (db_certificates, body) = match *format {
            FORMAT_VERSION => take_certificates(body)?,
            FORMAT_FINGERPRINT => (Vec::new(), skip_fingerprint(body)?),
            _ => return None,
        };
        let (count, mut body) = body.split_first_chunk::<2>()?;
        let mut takeover_secrets = Vec::new();
        for _ in 0..u16::from_be_bytes(*count) {
            let (name_len, rest) = body.split_first()?;
            let (name, rest) = rest.split_at_checked(usize::from(*name_len))?;
            let (value, rest) = take_u16_part(rest)?;
            takeover_secrets.push((
                String::from_utf8(name.to_vec()).ok()?,
                Zeroizing::new(value.to_vec()),
            ));
            body = rest;
        }
        if !body.is_empty() {
            return None;
        }
        Some(BundleExtra {
            replication_password,
            db_certificates,
            takeover_secrets,
        })
    }
}

fn take_certificates(body: &[u8]) -> Option<(Vec<Vec<u8>>, &[u8])> {
    let (count, mut body) = body.split_first()?;
    let mut certificates = Vec::new();
    for _ in 0..*count {
        let (certificate, rest) = take_u16_part(body)?;
        certificates.push(certificate.to_vec());
        body = rest;
    }
    Some((certificates, body))
}

/// Format 1's fingerprint flag and part, read past and dropped.
fn skip_fingerprint(body: &[u8]) -> Option<&[u8]> {
    match body.split_first()? {
        (0, rest) => Some(rest),
        (1, rest) => take_u16_part(rest).map(|(_, rest)| rest),
        _ => None,
    }
}

fn put_u16_part(bytes: &mut Vec<u8>, part: &[u8]) -> Result<(), TooLarge> {
    let len = u16::try_from(part.len()).map_err(|_| TooLarge)?;
    bytes.extend_from_slice(&len.to_be_bytes());
    bytes.extend_from_slice(part);
    Ok(())
}

fn take_u16_part(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (len, rest) = bytes.split_first_chunk::<2>()?;
    rest.split_at_checked(usize::from(u16::from_be_bytes(*len)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extra(certificates: Vec<Vec<u8>>) -> BundleExtra {
        BundleExtra {
            replication_password: Zeroizing::new("p4ss-word".to_owned()),
            db_certificates: certificates,
            takeover_secrets: vec![("fence".to_owned(), Zeroizing::new(vec![1, 2, 3]))],
        }
    }

    #[test]
    fn the_extra_bytes_read_back_as_written_and_refuse_any_other_length() {
        // Arrange
        let cases = [
            extra(Vec::new()),
            extra(vec![b"current".to_vec()]),
            extra(vec![b"current".to_vec(), b"next".to_vec()]),
        ];

        for written in cases {
            // Act
            let encoded = written.encode().expect("encode");
            let read = BundleExtra::decode(&encoded).expect("decode");
            let mut longer = encoded.to_vec();
            longer.push(0);

            // Assert
            assert_eq!(*read.replication_password, *written.replication_password);
            assert_eq!(read.db_certificates, written.db_certificates);
            assert_eq!(read.takeover_secrets.len(), 1);
            assert_eq!(read.takeover_secrets[0].0, "fence");
            assert_eq!(*read.takeover_secrets[0].1, vec![1, 2, 3]);
            assert!(
                BundleExtra::decode(&longer).is_none(),
                "trailing byte accepted"
            );
            assert!(
                BundleExtra::decode(&encoded[..encoded.len() - 1]).is_none(),
                "short bytes accepted"
            );
        }
    }

    /// A bundle of format 1 (a fingerprint in place of the certificates) still installs, without certificates.
    #[test]
    fn a_format_1_bundle_reads_without_certificates() {
        // Arrange
        let password = b"p4ss-word";
        let mut with_fingerprint = b"SCKB\x01".to_vec();
        with_fingerprint.extend_from_slice(&(password.len() as u16).to_be_bytes());
        with_fingerprint.extend_from_slice(password);
        let mut without = with_fingerprint.clone();
        with_fingerprint.extend_from_slice(&[1, 0, 2, 0xab, 0xcd, 0, 0]);
        without.extend_from_slice(&[0, 0, 0]);

        for bytes in [with_fingerprint, without] {
            // Act
            let read = BundleExtra::decode(&bytes).expect("format 1 decodes");

            // Assert
            assert_eq!(*read.replication_password, "p4ss-word");
            assert!(read.db_certificates.is_empty());
            assert!(read.takeover_secrets.is_empty());
        }
    }

    #[test]
    fn another_magic_format_or_fingerprint_flag_is_refused() {
        // Arrange
        let encoded = extra(Vec::new()).encode().expect("encode");
        let changed = |index: usize, value: u8| {
            let mut bytes = encoded.to_vec();
            bytes[index] = value;
            bytes
        };
        let after_password = 4 + 1 + 2 + "p4ss-word".len();
        let mut bad_flag = changed(4, 1);
        bad_flag[after_password] = 2;
        let cases = [changed(0, b'X'), changed(4, 3), bad_flag];

        for bytes in cases {
            // Act
            let read = BundleExtra::decode(&bytes);

            // Assert
            assert!(read.is_none());
        }
    }

    #[test]
    fn debug_of_the_extra_prints_no_secret() {
        // Arrange
        let written = extra(vec![b"current".to_vec()]);

        // Act
        let printed = format!("{written:?}");

        // Assert
        assert!(!printed.contains("p4ss-word"), "{printed}");
        assert!(printed.contains("<redacted>"), "{printed}");
    }
}
