//! AZ-4515 repair: the main server's repair needs and repair intake and the data server's repair step and self-check
//! on a real PostgreSQL 18 (standing for the main database and each data server's replica), real 04 volumes and
//! keyrings, and copies made by the real copy engine: the main server repaired from a data server (AC-1), a damaged or
//! lost copy fetched again (AC-2), nothing to repair from (AC-3), unwanted, bad and second offers (AC-4), a data server
//! away (AC-5), files in motion (AC-6) and a key not held (AC-7).

mod away;
#[allow(dead_code)]
#[path = "../copy/support.rs"]
mod copy_support;
mod decision;
mod in_motion;
mod key;
#[allow(dead_code)]
#[path = "../copy/link.rs"]
mod link;
mod main_repaired;
mod offers;
mod pieces;
mod self_check;
mod support;
mod unrepairable;
