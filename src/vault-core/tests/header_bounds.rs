//! AZ-4009 AC-1 and AC-2 from outside the crate: a header with refused costs takes no memory and no time, and an
//! accepted one runs the real Argon2id. Its own test binary, because it replaces the allocator.
#![cfg(not(target_arch = "wasm32"))]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use vault_core::{ParamField, Platform, VaultError, unlock};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is passed on to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(live, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MIB: usize = 1024 * 1024;

/// A header by the offsets of `vault_format.md`, with empty locks.
fn header(m_cost: u32, t_cost: u32, p_cost: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 557];
    bytes[0] = 1;
    bytes[8] = 1;
    bytes[25..29].copy_from_slice(&m_cost.to_be_bytes());
    bytes[29..33].copy_from_slice(&t_cost.to_be_bytes());
    bytes[33..37].copy_from_slice(&p_cost.to_be_bytes());
    bytes
}

/// The error of `operation`, the most memory in use above the start, and the time.
fn refused_by<T>(
    operation: impl FnOnce() -> Result<T, VaultError>,
) -> (Option<VaultError>, usize, Duration) {
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let started = Instant::now();
    let error = operation().err();
    let taken = started.elapsed();
    (error, PEAK.load(Ordering::Relaxed) - before, taken)
}

fn opened(bytes: &[u8]) -> (Option<VaultError>, usize, Duration) {
    refused_by(|| unlock(bytes, "any passphrase", None, Platform::Native))
}

/// A creation with refused costs; it needs no random bytes.
#[cfg(feature = "passphrase-policy")]
fn created(m_cost_kib: u32, t_cost: u32, p_cost: u32) -> (Option<VaultError>, usize, Duration) {
    struct Unused;
    impl vault_core::RandomSource for Unused {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), VaultError> {
            Err(VaultError::Rng)
        }
    }
    let params = vault_core::KdfParams {
        m_cost_kib,
        t_cost,
        p_cost,
    };
    refused_by(|| vault_core::create_vault("qZ7!vR2#pL9@", "", params, &mut Unused))
}

/// One test, so that nothing else allocates while it measures.
#[test]
fn refused_costs_take_no_memory_and_accepted_ones_run_argon2id() {
    // Arrange
    let refused = [
        ((u32::MAX, 3, 1), ParamField::MCost),
        ((64 * 1024 * 1024, 3, 1), ParamField::MCost),
        ((513 * 1024, 3, 1), ParamField::MCost),
        ((64 * 1024, u32::MAX, 1), ParamField::TCost),
        ((64 * 1024, 3, 4), ParamField::PCost),
    ];
    // Memory in MiB, passes.
    let accepted = [(64, 3), (64, 10), (128, 3), (512, 3)];

    for ((m_cost, t_cost, p_cost), field) in refused {
        // Act
        let outcomes = [
            opened(&header(m_cost, t_cost, p_cost)),
            #[cfg(feature = "passphrase-policy")]
            created(m_cost, t_cost, p_cost),
        ];

        // Assert
        for (error, memory, taken) in outcomes {
            assert_eq!(error, Some(VaultError::ParamsOutOfBounds { field }));
            assert!(memory < 8 * MIB, "{field:?}: {memory} bytes");
            assert!(taken < Duration::from_millis(50), "{field:?}: {taken:?}");
        }
    }
    for (memory_mib, passes) in accepted {
        // Act
        let (error, memory, _) = opened(&header(memory_mib * 1024, passes, 1));

        // Assert: the memory of exactly one derivation.
        assert_eq!(error, Some(VaultError::WrongPassphraseOrTampered));
        let expected = memory_mib as usize * MIB;
        assert!(
            (expected..expected + 8 * MIB).contains(&memory),
            "{memory_mib} MiB: {memory} bytes"
        );
    }
}
