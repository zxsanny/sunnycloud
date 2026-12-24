//! The visitor's `open`: one lookup by token hash, then the same two target reads in every case, then the decision
//! in code (`target`). A link that is missing, expired or revoked (and every malformed token, which simply hashes to a value
//! no row holds) reads a fixed dummy target instead of its own, so the five not-found cases run the same statements
//! and differ from each other only in values (AC-12, IT-06-9). No password is checked here, so no Argon2 runs.
//! The address is checked against the invalid-token limit before the lookup, and every `NotFound` counts on it
//! (`abuse`), so the not-found cases also do the same limiter work. The `PublicShareService` implementation here is
//! the one public entry of the visitor operations.

use std::net::IpAddr;

use contracts::{
    AccessGrant, NodeSelector, PublicShareError, PublicShareService, ShareContent, ShareDerived,
    ShareOpen, UploadLinkScope, async_trait,
};
use sc_db::{DbError, RunError};
use sc_ids::{RawToken, sha256_token};

use crate::lookup_repo::{self, LinkRow};
use crate::service::PgShareService;
use crate::target::{DUMMY_TARGET, decide, live_link, target_of};

impl PgShareService {
    /// `PublicShareService::open`: `Available` with the name, the current revision's size and media type and the
    /// expiry; `PasswordRequired` for a live password link on a live file without a valid grant of its own (the
    /// rule of `content::allowed_file`: an expired, altered, empty, oversized or other link's grant counts as
    /// absent), with no file data; a link without a password ignores grants; `NotFound` for everything else, counted against `client_ip`'s invalid tokens; `RateLimited` before any read while that
    /// address is limited (AC-20).
    pub(crate) async fn open_link(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<ShareOpen, PublicShareError> {
        Ok(self.look_up(token, grant, client_ip).await?.1)
    }

    /// The live link, if any, beside the answer to its visitor.
    pub(crate) async fn look_up(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<(Option<LinkRow>, ShareOpen), PublicShareError> {
        let ip = client_ip.to_canonical();
        self.check_token_ip(ip)?;
        let now = self.clock.now_utc();
        let token_hash = sha256_token(token.expose());
        let row = lookup_repo::by_token_hash(&self.db, &token_hash)
            .await
            .map_err(run_unexpected)?;
        let link = live_link(row, now);
        let (account, node) = link.map_or(DUMMY_TARGET, |row| (row.account_id, row.node_id));
        // Both reads run whatever the first answers, so a gone target costs what a live one does.
        let file = self.tree.resolve_live_file(account, node).await;
        let view = self.tree.get_node(account, NodeSelector::Id(node)).await;
        let target = target_of(file, view)?;
        let granted = grant.is_some_and(|grant| self.grants.accepts(&token_hash, grant, now));
        let answer = decide(link.as_ref(), target, granted);
        if answer == ShareOpen::NotFound {
            self.count_invalid_token(ip).await;
        }
        Ok((link, answer))
    }
}

/// The port is the one public path of the visitor operations; each method is its module's implementation (`open`
/// here, `authorize_upload` in `upload_link`, `verify_password` in `password`, `authorize_content` and `authorize_derived` in `content`).
#[async_trait]
impl PublicShareService for PgShareService {
    async fn open(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<ShareOpen, PublicShareError> {
        self.open_link(token, grant, client_ip).await
    }

    async fn authorize_upload(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<UploadLinkScope, PublicShareError> {
        self.authorize_link_upload(token, grant, client_ip).await
    }

    async fn verify_password(
        &self,
        token: &RawToken,
        password: &str,
        client_ip: IpAddr,
    ) -> Result<AccessGrant, PublicShareError> {
        self.verify_link_password(token, password, client_ip).await
    }

    async fn authorize_content(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
        starts_download: bool,
    ) -> Result<ShareContent, PublicShareError> {
        self.authorize_link_content(token, grant, client_ip, starts_download)
            .await
    }

    async fn authorize_derived(
        &self,
        token: &RawToken,
        grant: Option<&AccessGrant>,
        client_ip: IpAddr,
    ) -> Result<ShareDerived, PublicShareError> {
        self.authorize_link_derived(token, grant, client_ip).await
    }
}

pub(crate) fn run_unexpected(error: RunError<DbError>) -> PublicShareError {
    match error {
        RunError::Closure(inner) | RunError::Db(inner) => {
            PublicShareError::Unexpected(Box::new(inner))
        }
    }
}
