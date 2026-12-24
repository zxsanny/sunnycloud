//! Ports of 06 sharing. The owner side takes the resolved account id; the visitor side takes the presented
//! token and the client address, never an account. Shares between users are in `users`.

mod mail;
mod owner;
mod public;
mod upload_link;
mod users;

pub use mail::{Mail, Mailer};
pub use owner::{CreatedShare, ShareError, ShareInfo, ShareService, UploadAllowance};
pub use public::{
    AccessGrant, PublicShareError, PublicShareService, ShareContent, ShareDerived, ShareOpen,
};
pub use upload_link::{
    OpenUploads, ReceivedFile, UploadLinkError, UploadLinkGuard, UploadLinkScope,
    UploadLinkSessions,
};
pub use users::{
    NodeShares, ReceivedShare, ShareEmail, ShareGuard, ShareGuardError, ShareMember, ShareRole,
    SharedScope, UserShareError, UserShareService,
};
