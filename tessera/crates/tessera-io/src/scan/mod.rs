//! Engine-neutral, metadata-only scan planning (ADR-0062).
//!
//! Planning does not read payloads or indexes, verify integrity, or execute a scan.
//! Budgets bound rows, not bytes: variable-width values have no fixed byte width.

mod plan;

use std::num::NonZeroUsize;

pub use plan::{ScanPlan, ScanUnit};

/// Per-partition row and concurrency budget, with a per-query partition cap.
///
/// Counts cannot be zero. Planning refuses windows that are not multiples of
/// 65,536 rows. Future execution is tracked by #666; planning allocates no workers
/// or row buffers. Raising these counts raises the eventual scan memory bound.
#[derive(Clone, Debug)]
pub struct ScanBudget {
    /// Rows per window, a multiple of 65,536. Default 65,536.
    pub rows_per_window: NonZeroUsize,
    /// Undrained windows per partition. Default 2.
    pub windows_in_flight: NonZeroUsize,
    /// Decoder worker threads per partition, besides its producer. Default 1.
    pub workers: NonZeroUsize,
    /// Buffered output batches per partition. Default 2.
    pub batches_buffered: NonZeroUsize,
    /// Maximum partitions for the entire query, independent of host cores. Default 8.
    pub max_partitions: NonZeroUsize,
}

impl Default for ScanBudget {
    fn default() -> Self {
        Self {
            rows_per_window: NonZeroUsize::new(65_536).unwrap(),
            windows_in_flight: NonZeroUsize::new(2).unwrap(),
            workers: NonZeroUsize::new(1).unwrap(),
            batches_buffered: NonZeroUsize::new(2).unwrap(),
            max_partitions: NonZeroUsize::new(8).unwrap(),
        }
    }
}

/// Inputs to metadata-only planning; all columns and rows remain eligible.
#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// Row and concurrency limits retained by the plan.
    pub budget: ScanBudget,
    /// Requested parallelism before applying the budget cap and unit count. Default 8.
    pub target_partitions: NonZeroUsize,
    /// Maximum output batch rows for the row-budget formula. Default 8,192.
    pub batch_rows: NonZeroUsize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            budget: ScanBudget::default(),
            target_partitions: NonZeroUsize::new(8).unwrap(),
            batch_rows: NonZeroUsize::new(8192).unwrap(),
        }
    }
}
