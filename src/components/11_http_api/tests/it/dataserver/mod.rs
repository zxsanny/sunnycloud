//! The data server routes of AZ-4516 (IT-11-10 for the class, AC-1 to AC-3 of the task): the whole server over real
//! TCP with the ports of 21 as recording stubs and the data server authenticator scripted.

mod admin;
mod credentials;
mod join;
mod pieces;
mod registry;
mod rotated;
mod routes;
mod status;
mod support;
mod unwired;

pub use support::stored_bytes;
