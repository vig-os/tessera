//! Engine-neutral, metadata-only scan planning (ADR-0062).
//!
//! Planning does not read payloads or indexes, verify integrity, or execute a scan.
//! Budgets bound rows, not bytes: variable-width values have no fixed byte width.

mod memory;
mod plan;
pub use memory::{MemoryMetrics, QueryMemory};

use std::num::NonZeroUsize;

pub use plan::{ScanPlan, ScanUnit};

/// Per-partition row and concurrency budget, with a per-query partition cap.
///
/// Counts cannot be zero. Planning refuses windows that are not multiples of
/// 65,536 rows. Future execution is tracked by #666; planning allocates no workers
/// or row buffers. Raising these counts raises the eventual scan memory bound.
/// Non-exhaustive so future budget controls can be added without breaking callers;
/// construct with [`Self::new`] or [`Self::default`], then set public fields.
/// Exhaustive literals are intentionally unavailable to downstream callers:
/// ```compile_fail
/// let _ = tessera_io::scan::ScanBudget { ..Default::default() };
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ScanBudget {
    /// Shared admission pool; the default executor is process-wide. Supervisors can supply live probes.
    pub memory: QueryMemory,
    /// Managed statement bytes; None selects native ADR-0071 defaults during planning.
    /// This does not replace the row bound or cover third-party decoder allocations.
    pub memory_bytes: Option<std::num::NonZeroU64>,
    /// Rows per window, a multiple of 65,536. Default 65,536.
    pub rows_per_window: NonZeroUsize,
    /// Undrained windows per partition. Default 2. Validated as nonzero now;
    /// consumed by execution (#1174/#1175), not metadata planning.
    pub windows_in_flight: NonZeroUsize,
    /// Decoder worker threads per partition, besides its producer. Default 1.
    /// Validated as nonzero now; consumed by execution (#1174/#1175).
    pub workers: NonZeroUsize,
    /// Buffered output batches per partition. Default 2. Validated as nonzero now;
    /// consumed by execution (#1174/#1175).
    pub batches_buffered: NonZeroUsize,
    /// Maximum partitions for the entire query, independent of host cores. Default 8.
    pub max_partitions: NonZeroUsize,
}

impl ScanBudget {
    /// Set a nonzero window size with default concurrency controls.
    /// Planning validates that the window is a multiple of 65,536 rows.
    pub fn new(rows_per_window: NonZeroUsize) -> Self {
        Self {
            rows_per_window,
            ..Self::default()
        }
    }
}

impl Default for ScanBudget {
    fn default() -> Self {
        Self {
            memory: QueryMemory::default(),
            memory_bytes: None,
            rows_per_window: const { NonZeroUsize::new(65_536).unwrap() },
            windows_in_flight: const { NonZeroUsize::new(2).unwrap() },
            workers: NonZeroUsize::MIN,
            batches_buffered: const { NonZeroUsize::new(2).unwrap() },
            max_partitions: const { NonZeroUsize::new(8).unwrap() },
        }
    }
}

/// Inputs to metadata-only planning; all columns and rows remain eligible.
/// Non-exhaustive to allow the projection, predicate, limit and integrity options
/// in ADR-0062. Construct with [`Self::new`] or [`Self::default`], then set fields.
/// ```compile_fail
/// let _ = tessera_io::scan::ScanOptions { ..Default::default() };
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ScanOptions {
    /// Row and concurrency limits retained by the plan.
    pub budget: ScanBudget,
    /// Requested parallelism before applying the budget cap and unit count. Default 8.
    pub target_partitions: NonZeroUsize,
    /// Maximum output batch rows for the row-budget formula. Default 8,192.
    /// Validated as nonzero now; consumed by execution (#1174/#1175).
    pub batch_rows: NonZeroUsize,
}

impl ScanOptions {
    /// Use the supplied budget with default target partitions and batch rows.
    pub fn new(budget: ScanBudget) -> Self {
        Self {
            budget,
            ..Self::default()
        }
    }
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            budget: ScanBudget::default(),
            target_partitions: const { NonZeroUsize::new(8).unwrap() },
            batch_rows: const { NonZeroUsize::new(8192).unwrap() },
        }
    }
}
#[cfg(test)]
pub(crate) fn test_options() -> ScanOptions {
    let mut options = ScanOptions::default();
    options.budget.memory = QueryMemory::with_probe(|| Ok((8 << 30, 6 << 30)));
    options
}
