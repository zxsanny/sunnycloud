//! The join code and the token of a data server (D9): `sc_ids` kinds `DataServerJoinCode` (`sc_dsj_`) and
//! `DataServerToken` (`sc_dsv_`), 256 random bits after the prefix. Only their SHA-256 (`sc_ids::sha256_token`,
//! prefix included) is stored, so a join code can never match a token hash and no other credential (session, device
//! token, invite, media worker secret) can match either.

use sc_ids::{RawToken, RngUnavailable, TokenHash, TokenKind, new_token as mint, sha256_token};

/// The prefix of a one-time join code.
pub const JOIN_CODE_PREFIX: &str = TokenKind::DataServerJoinCode.prefix();
/// The prefix of a data server token.
pub const TOKEN_PREFIX: &str = TokenKind::DataServerToken.prefix();

pub(crate) fn new_join_code() -> Result<RawToken, RngUnavailable> {
    mint(TokenKind::DataServerJoinCode)
}

pub(crate) fn new_token() -> Result<RawToken, RngUnavailable> {
    mint(TokenKind::DataServerToken)
}

/// A data server token as received (a stored token file), to hand to its owner or to hash.
pub fn presented(value: String) -> RawToken {
    RawToken::from_presented(TokenKind::DataServerToken, value)
}

/// The stored form of a presented value of `prefix`; `None` for a value without it, which no stored hash can
/// match (empty, another credential's prefix, anything else), so the caller refuses it without a lookup.
pub(crate) fn hash_of(presented: &str, prefix: &str) -> Option<TokenHash> {
    presented
        .starts_with(prefix)
        .then(|| sha256_token(presented))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_tokens_are_long_random_and_prefixed() {
        // Arrange
        let (first, second) = (new_join_code().expect("rng"), new_join_code().expect("rng"));

        // Act
        let token = new_token().expect("rng");

        // Assert
        assert!(first.expose().starts_with(JOIN_CODE_PREFIX));
        assert!(token.expose().starts_with(TOKEN_PREFIX));
        assert_eq!(first.expose().len(), JOIN_CODE_PREFIX.len() + 43);
        assert_ne!(first.expose(), second.expose());
        assert!(!format!("{first:?}{token:?}").contains(first.expose()));
    }

    #[test]
    fn only_a_value_of_its_own_prefix_has_a_hash() {
        // Arrange
        let token = new_token().expect("rng");

        // Act
        let hashes = [
            hash_of(token.expose(), TOKEN_PREFIX),
            hash_of(token.expose(), JOIN_CODE_PREFIX),
            hash_of("", TOKEN_PREFIX),
        ];

        // Assert
        assert_eq!(hashes[0], Some(sha256_token(token.expose())));
        assert!(hashes[1].is_none() && hashes[2].is_none());
    }
}
