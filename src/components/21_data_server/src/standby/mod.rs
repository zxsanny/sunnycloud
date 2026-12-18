//! The data server's copy of the main database (AZ-4518): how far it is behind ([`LagWatch`]).

mod lag;

pub use lag::{LagState, LagWatch, StandbySample};
