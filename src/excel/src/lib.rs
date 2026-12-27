//! An Excel workbook while people edit it together, on top of the BetterOffice engine. The server's Office process and
//! the browser run the same code: one order of edits, made by the server, gives everybody the same workbook.

mod area;
mod book;
pub mod check;
mod copy;
mod edit;
pub mod parts;
#[cfg(feature = "wasm")]
pub mod room;
#[cfg(feature = "wasm")]
mod state;
mod stays;
#[cfg(feature = "wasm")]
pub mod web;

pub use area::Area;
pub use book::{Act, Book, BookError, Entry, Refusal};
pub use copy::{Copy, Followed};
pub use edit::{Axis, Edit, Typed};

#[cfg(test)]
mod tests;
