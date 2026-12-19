//! Ports of 06 sharing. The owner side takes the resolved account id; the visitor side takes the presented
//! token and the client address, never an account. Shares between users are in `users`.

mod owner;
mod public;
mod users;

pub use owner::{CreatedShare, ShareError, ShareInfo, ShareService};
pub use public::{
    AccessGrant, PublicShareError, PublicShareService, ShareContent, ShareDerived, ShareOpen,
};
pub use users::{
    NodeShares, ReceivedShare, ShareGuard, ShareGuardError, ShareMember, ShareRole, SharedScope,
    UserShareError, UserShareService,
};
