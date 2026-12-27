//! ST-03-5 disk-filler half (AZ-3758 AC-5; AC-39): the free-space floor at 03's boundary on the real 04 volume.
//! Its own test binary: the floor is measured as the free bytes of the runner's temporary volume, so no other test
//! of 03 may write to that volume while it runs (inside the binary the two tests take turns).

use crate::transfer::put_support;
use crate::transfer::rig_config;
use crate::transfer::start_support;
use crate::transfer::support;

mod floor;
