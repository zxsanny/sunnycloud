//! AZ-4740 and AZ-4741 on a real PostgreSQL 18 and a real 04 volume: which lent computers get a file, that nothing is
//! handed out off the record, what makes a copy count, and what is erased when.

use crate::copy::link;
use crate::copy::support as copy_support;

mod assign;
mod erase;
mod last_copies;
mod leave;
mod moved;
mod program;
mod prove;
mod reading;
mod repair;
mod support;
