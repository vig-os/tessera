//! Options shared by the command parser and the optional HDF5 comparison.

/// Volume edge — 256³ int16 = 32 MiB raw, matching `bench/ecosystems/common.py` (#143).
pub const VOL_N: usize = 256;
/// Table rows — `u8 + 2×f4`, matching `bench/ecosystems/common.py` (#143) scaled for a longer read.
pub const TABLE_ROWS: usize = 4_000_000;

/// Parsed head-to-head comparison options.
#[cfg(feature = "hdf5")]
pub struct CompareOpts {
    pub dataset: String,
    pub iters: usize,
    pub format: String,
    pub cold: bool,
    pub vol_n: usize,
    pub rows: usize,
}
