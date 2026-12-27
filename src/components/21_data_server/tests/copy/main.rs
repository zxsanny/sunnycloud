//! AZ-4513 copy: the main server's copy source and the data server's copy engine on a real PostgreSQL 18, real 04
//! volumes and keyrings, and a link that serves the real copy source with failures turned on by the test: catch-up
//! after a day off and a restart (AC-1), resume and verification (AC-2), every kind of stored file (AC-3), the space
//! rules (AC-4), an unreachable or refusing main server (AC-5), waiting for a key (AC-6), listed sources only (AC-7)
//! and two data servers side by side (AC-8); a step's scan budget and where the next step continues; the tally of
//! what each data server misses (AZ-4520).

mod catch_up;
mod cursor;
mod kinds;
#[allow(dead_code)]
pub(crate) mod link;
mod outages;
mod several;
mod source;
mod sources;
mod space;
pub(crate) mod support;
mod tally;
mod verification;
mod waiting_for_key;
