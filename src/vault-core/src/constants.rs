//! Format and bound constants (19 §3 and §6, `vault_format.md`). Compile-time values, not operator config.

/// The only format version of headers and files, and the older one of names.
pub const FORMAT_VERSION: u8 = 1;

/// Argon2id memory floor in KiB (64 MiB); also the default.
pub const KDF_M_COST_MIN_KIB: u32 = 65_536;
/// Argon2id memory cap in KiB on native targets (512 MiB).
pub const KDF_M_COST_NATIVE_CAP_KIB: u32 = 524_288;
/// Argon2id memory cap in KiB in a browser and on a phone, and for every vault created or rewrapped on any
/// platform, so that every client can open it (128 MiB, owner decision D48).
pub const KDF_M_COST_SHARED_CAP_KIB: u32 = 131_072;
pub const KDF_T_COST_MIN: u32 = 3;
pub const KDF_T_COST_MAX: u32 = 10;
/// Lanes are fixed to 1: WASM has no threads (deliberate deviation from RFC 9106's p = 4).
pub const KDF_P_COST: u32 = 1;

pub const DEFAULT_KDF_M_COST_KIB: u32 = KDF_M_COST_MIN_KIB;
pub const DEFAULT_KDF_T_COST: u32 = KDF_T_COST_MIN;
pub const DEFAULT_KDF_P_COST: u32 = KDF_P_COST;

/// Length of a vault header (`vault_format.md`, Vault header).
pub const HEADER_LEN: usize = 557;
/// Length of the record a device keeps of a vault (`KnownVault`).
pub const KNOWN_VAULT_LEN: usize = 56;
/// Longest vault name in UTF-8 bytes.
pub const VAULT_NAME_MAX_BYTES: usize = 255;
/// The version of every name this build writes (owner decision D73). It also reads names of [`FORMAT_VERSION`].
pub const NAME_VERSION: u8 = 2;
/// Longest name of a file or folder in a vault, in Unicode characters after NFC, extension included (owner decision
/// D73).
pub const ENTRY_NAME_MAX_CHARS: usize = 256;
/// Characters of every sealed name this build writes. The server may add up to 39 bytes to it.
pub const SEALED_NAME_LEN: usize = 1444;
/// Characters of every sealed name of [`FORMAT_VERSION`].
pub const SEALED_NAME_V1_LEN: usize = 216;

/// Shortest passphrase `check_passphrase` accepts, in characters (19 §3).
pub const PASSPHRASE_MIN_CHARS: usize = 12;
/// Lowest zxcvbn score `check_passphrase` accepts (RESTRICT-33; score 4 = more than 10^10 guesses).
pub const PASSPHRASE_MIN_ZXCVBN_SCORE: u8 = 4;
/// Words in a passphrase from `generate_passphrase` (about 77.5 bits from the 7,776-word list).
pub const GENERATED_PASSPHRASE_WORDS: usize = 6;
/// Length of the fixed word list of `generate_passphrase` (6^5, five dice rolls per word).
pub const PASSPHRASE_WORD_LIST_LEN: usize = 7_776;

/// Plaintext chunk size bounds in bytes (64 KiB to 4 MiB).
pub const CHUNK_SIZE_MIN: u32 = 64 * 1024;
pub const CHUNK_SIZE_MAX: u32 = 4 * 1024 * 1024;
/// Plaintext chunk size of every new file (1 MiB). Each file states its own, so this can change without a new format.
pub const DEFAULT_CHUNK_SIZE: u32 = 1024 * 1024;

/// Default of the caller-supplied `max_file_bytes` limit (100 MiB).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 104_857_600;
