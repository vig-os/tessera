use std::{num::NonZeroU64, ops::Range};

use tessera_core::{Error, Result};

use super::ScanOptions;
use crate::LogicalTableView;

/// One contiguous row-group run in one block of the supplied logical table.
///
/// The product is implicit in the view used to plan. Row offsets are block-local,
/// half-open, and aligned to the 65,536-row grid except for the block's final end.
/// Non-exhaustive for future product identity (ADR-0062 §6); use [`Self::new`].
/// ```compile_fail
/// let _ = tessera_io::scan::ScanUnit { block: "events".into(), rows: 0..1 };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScanUnit {
    /// Manifest block name, in logical table order.
    pub block: String,
    /// Block-local rows, covering at most one configured window.
    pub rows: Range<u64>,
}

impl ScanUnit {
    /// Describe a block-local run. Planning supplies ordered, window-aligned ranges;
    /// this constructor records the caller's range without reading or validating payloads.
    pub fn new(block: impl Into<String>, rows: Range<u64>) -> Self {
        Self {
            block: block.into(),
            rows,
        }
    }
}

/// Ordered work and contiguous partition assignments, derived only from manifest metadata.
///
/// Space is proportional to the number of windows. No payload is opened or decoded;
/// no statistics pruning or integrity verification is performed. Units preserve table
/// order within each partition; concurrent partitions promise no global output order.
#[derive(Debug)]
pub struct ScanPlan {
    options: ScanOptions,
    memory: super::memory::MemoryGrant,
    units: Vec<ScanUnit>,
    partitions: Vec<Range<usize>>,
}

impl ScanPlan {
    /// Admission-time native limits and effective managed grant (not RSS measurements).
    pub fn memory_metrics(&self) -> &super::MemoryMetrics {
        &self.memory.metrics
    }

    /// Validated options captured when this plan was built.
    pub fn options(&self) -> &ScanOptions {
        &self.options
    }

    /// Work units in logical block order, then ascending block-local row order.
    pub fn units(&self) -> &[ScanUnit] {
        &self.units
    }

    /// Nonempty contiguous ranges into [`Self::units`], balanced by unit count.
    ///
    /// Count is `min(target_partitions, max_partitions, units.len())`.
    /// Empty input has no units and no partitions.
    pub fn partitions(&self) -> &[Range<usize>] {
        &self.partitions
    }
}

impl LogicalTableView {
    /// Admit a managed grant, then plan windows using manifest row counts alone.
    /// Native probe failures and memory pressure are typed refusals; macOS native probes
    /// require S1b (#1133). The process-default executor shares four live-plan slots.
    ///
    /// A window must be a multiple of 65,536 rows; otherwise returns
    /// [`Error::ScanOptions`]. No reader is required, so this cannot read payloads
    /// or decode data. Empty blocks contribute no units. Index pruning is #666 step 3.
    pub fn plan_scan(&self, options: &ScanOptions) -> Result<ScanPlan> {
        let window = options.budget.rows_per_window.get();
        if !window.is_multiple_of(crate::table::ROWS_PER_GROUP) {
            return Err(Error::ScanOptions {
                field: "rows_per_window",
                reason: "must be a multiple of 65,536",
            });
        }
        let mut options = options.clone();
        let budget = &mut options.budget;
        let memory = budget.memory.admit(budget.memory_bytes.map(|n| n.get()))?;
        budget.memory_bytes = NonZeroU64::new(memory.metrics.statement_grant_bytes);
        let mut units = Vec::new();
        for (block, rows) in self.blocks_with_rows() {
            let mut start = 0;
            while start < rows {
                let end = start + (rows - start).min(window as u64);
                units.push(ScanUnit::new(block, start..end));
                start = end;
            }
        }
        let count = options
            .target_partitions
            .get()
            .min(options.budget.max_partitions.get())
            .min(units.len());
        let mut partitions = Vec::with_capacity(count);
        let mut start = 0;
        for p in 0..count {
            let len = units.len() / count + usize::from(p < units.len() % count);
            partitions.push(start..start + len);
            start += len;
        }
        Ok(ScanPlan {
            options,
            memory,
            units,
            partitions,
        })
    }
}
