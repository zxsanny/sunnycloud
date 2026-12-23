//! An Excel workbook while people edit it together, on top of the BetterOffice engine. The server's Office process and
//! the browser run the same code: one order of edits, made by the server, gives everybody the same workbook.

mod book;
mod copy;
mod edit;
pub mod parts;
#[cfg(feature = "wasm")]
pub mod web;

pub use book::{Act, Book, BookError, Entry, Refusal};
pub use copy::{Copy, Followed};
pub use edit::{Area, Axis, Edit, Typed};

#[cfg(test)]
mod tests;
