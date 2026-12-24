//! The share and media routes (E-21/c14, IT-11-5 and the share parts of IT-11-6 and NFT-SEC-09/16/17): the whole
//! server over real TCP, with the ports of 06, 08 and 03 as recording stubs and 01's authenticator as a double.

mod link_uploads;
mod media;
mod owner;
mod password;
mod range;
mod received;
mod received_changes;
mod received_support;
mod received_uploads;
mod redaction;
mod registry;
mod share_thumbnail;
pub mod support;
mod uniform;
mod users;
