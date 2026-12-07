//! Downstream construction remains available when scan structs gain fields.
use std::num::NonZeroUsize;
use tessera_io::scan::{ScanBudget, ScanOptions, ScanUnit};

#[test]
fn extensible_scan_types_support_downstream_construction() {
    let mut budget = ScanBudget::new(NonZeroUsize::new(131072).unwrap());
    budget.max_partitions = NonZeroUsize::new(2).unwrap();
    let mut options = ScanOptions::new(budget);
    options.target_partitions = NonZeroUsize::new(4).unwrap();
    assert_eq!(options.budget.rows_per_window.get(), 131072);
    assert_eq!(options.budget.max_partitions.get(), 2);
    assert_eq!(options.target_partitions.get(), 4);
    let unit = ScanUnit::new("events_0000", 0..65536);
    assert_eq!(unit.block, "events_0000");
    assert_eq!(unit.rows, 0..65536);
}
