//! AZ-4514 removals: the data server's removal keeper on a real PostgreSQL 18 (standing for the main database and each
//! data server's replica), real 04 volumes and copies made by the real copy engine: the delay on the data server's
//! own clock (AC-1), a file that comes back (AC-2), the mass-deletion stop (AC-3), its release (AC-4), no view is no
//! deletion (AC-5), account erasure and its mark (AC-6, AC-7), the clock and lag holds (AC-8), the delay floor
//! (AC-9), the owners line before the offer, and the folders of earlier enrolments.

#[allow(dead_code)]
#[path = "../copy/support.rs"]
mod copy_support;
mod delay;
mod erasure;
mod extras;
mod holds;
#[allow(dead_code)]
#[path = "../copy/link.rs"]
mod link;
mod stop;
mod support;
