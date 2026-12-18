//! The data server's copy of the main database (AZ-4518): how far it is behind ([`LagWatch`]) and what each step of
//! the run loop does with the standby ([`StandbyKeeper`], decision D26).

mod keeper;
mod lag;
mod pg;
mod repo;

pub use keeper::{
    LocalStandby, RebuildReason, SlotProbe, StandbyError, StandbyKeeper, StandbyPorts, StandbyStep,
};
pub use lag::{LagState, LagWatch, StandbySample};
pub use pg::{PgStandby, StandbySettings};
