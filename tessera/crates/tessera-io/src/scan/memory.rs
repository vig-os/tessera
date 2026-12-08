//! Native admission snapshots; managed grants do not bound decoder or process RSS (ADR-0071 D1).
use tessera_core::{Error, Result};
const MIB: u64 = 1024 * 1024;
fn unavailable(probe: impl Into<String>) -> Error {
    Error::MemoryLimitUnavailable(probe.into())
}
#[cfg(target_os = "linux")]
fn number(value: &str) -> Result<u64> {
    value.trim().parse().map_err(|_| unavailable("invalid u64"))
}
/// Version-one admission metrics, in bytes; observations are not reservations or RSS guarantees.
#[derive(Clone, Debug, serde::Serialize)]
#[non_exhaustive]
pub struct MemoryMetrics {
    /// Smallest physical, cgroup or finite process address-space limit.
    pub effective_limit_bytes: u64,
    /// Minimum available headroom across those constraints at probe time.
    pub available_bytes: u64,
    /// Baseline/unmanaged growth reserve: max(64 MiB, effective limit / 8).
    pub baseline_reserve_bytes: u64,
    /// Executor ceiling: min(1 GiB, (available - baseline reserve) / 2).
    pub managed_pool_bytes: u64,
    /// Statement grant, rounded down to 4 KiB; normally min(256 MiB, pool / 4).
    pub statement_grant_bytes: u64,
}
impl MemoryMetrics {
    fn from_bounds(limit: u64, available: u64, requested: Option<u64>) -> Result<Self> {
        if limit == 0 || available > limit {
            return Err(unavailable("inconsistent physical limit/headroom"));
        }
        let reserve = (64 * MIB).max(limit / 8);
        let pool = (1024 * MIB).min(available.saturating_sub(reserve) / 2) & !4095;
        let grant = requested.unwrap_or((256 * MIB).min(pool / 4) & !4095);
        if pool < 64 * MIB || grant < 16 * MIB || grant > pool {
            return Err(Error::MemoryAdmissionUnavailable(grant.max(16 * MIB), pool));
        }
        Ok(Self {
            effective_limit_bytes: limit,
            available_bytes: available,
            baseline_reserve_bytes: reserve,
            managed_pool_bytes: pool,
            statement_grant_bytes: grant,
        })
    }
}
#[cfg(target_os = "linux")]
fn field<'a>(text: &'a str, key: &str) -> Result<&'a str> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.split_whitespace().next())
        .ok_or_else(|| unavailable(key))
}
#[cfg(target_os = "linux")]
fn counter(text: &str, key: &str, scale: u64) -> Result<u64> {
    number(field(text, key)?)?
        .checked_mul(scale)
        .ok_or_else(|| unavailable("counter overflow"))
}
#[cfg(target_os = "linux")]
fn linux_bounds(read: &impl Fn(&str) -> std::io::Result<String>) -> Result<(u64, u64)> {
    use std::path::{Component, Path};
    let required = |path: &str| read(path).map_err(|e| unavailable(format!("{path}: {e}")));
    let info = required("/proc/meminfo")?;
    let physical = counter(&info, "MemTotal:", 1024)?;
    let mut limit = physical;
    let mut available = counter(&info, "MemAvailable:", 1024)?;
    let virtual_bytes = counter(&required("/proc/self/status")?, "VmSize:", 1024)?;
    let membership = required("/proc/self/cgroup")?;
    let mounts = required("/proc/self/mountinfo")?;
    if membership.is_empty() {
        return Err(unavailable("empty cgroup membership"));
    }
    for member in membership.lines() {
        let fields: Vec<_> = member.splitn(3, ':').collect();
        if fields.len() != 3 {
            return Err(unavailable("cgroup membership"));
        }
        let v2 = fields[0] == "0" && fields[1].is_empty();
        if !v2 && !fields[1].split(',').any(|c| c == "memory") {
            continue;
        }
        let path = Path::new(fields[2]);
        if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
            return Err(unavailable("cgroup membership path"));
        }
        let mut resolved = None;
        for mount in mounts.lines() {
            let (left, right) = mount
                .split_once(" - ")
                .ok_or_else(|| unavailable("mountinfo"))?;
            let left: Vec<_> = left.split_whitespace().collect();
            let right: Vec<_> = right.split_whitespace().collect();
            if left.len() < 6 || right.len() < 3 {
                return Err(unavailable("mountinfo fields"));
            }
            let filesystem = if v2 { "cgroup2" } else { "cgroup" };
            if right[0] != filesystem || (!v2 && !right[2].split(',').any(|c| c == "memory")) {
                continue;
            }
            let decode = |s: &str| {
                s.replace("\\040", " ")
                    .replace("\\011", "\t")
                    .replace("\\012", "\n")
                    .replace("\\134", "\\")
            };
            if let Ok(relative) = path.strip_prefix(decode(left[3])) {
                if resolved.is_some() {
                    return Err(unavailable("ambiguous cgroup mount"));
                }
                resolved = Some((
                    std::path::PathBuf::from(decode(left[4])),
                    relative.to_path_buf(),
                ));
            }
        }
        let (root, relative) = resolved.ok_or_else(|| unavailable("memory controller mount"))?;
        let mut current = root.join(relative);
        loop {
            // The global v2 root has no memory.max; a namespaced root can have one.
            let at = |name: &str| format!("{}/{name}", current.display());
            let max_name = ["memory.limit_in_bytes", "memory.max"][usize::from(v2)];
            let max = read(&at(max_name));
            let absent = v2 && matches!(&max, Err(e) if e.kind() == std::io::ErrorKind::NotFound);
            let no_memory = absent
                && !required(&at("cgroup.controllers"))?
                    .split_whitespace()
                    .any(|c| c == "memory");
            if no_memory && current == root {
                let kernel = required("/proc/cgroups")?;
                let legacy = number(field(&kernel, "memory\t")?)? != 0;
                let disabled = |row: &str| row.starts_with("memory\t") && row.ends_with("\t0");
                if !legacy && !kernel.lines().any(disabled) {
                    return Err(unavailable("hidden v2 memory ancestor"));
                }
            }
            if !absent || (current != root && !no_memory) {
                let max = max.map_err(|e| unavailable(format!("{}: {e}", at(max_name))))?;
                let bound = if v2 && max.trim() == "max" {
                    physical
                } else {
                    number(&max)?.min(physical)
                };
                let usage_name = ["memory.usage_in_bytes", "memory.current"][usize::from(v2)];
                let usage = number(&required(&at(usage_name))?)?;
                available = available.min(bound.saturating_sub(usage));
                limit = limit.min(bound);
                if !v2 {
                    let stat = required(&at("memory.stat"))?;
                    let inherited = counter(&stat, "hierarchical_memory_limit ", 1)?.min(physical);
                    if current == root && inherited < bound {
                        return Err(unavailable("hidden v1 ancestor"));
                    }
                    available = available.min(inherited.saturating_sub(usage));
                    limit = limit.min(inherited);
                }
            }
            if current == root {
                break;
            }
            current.pop(); // root.join(relative), with parent traversal rejected above.
        }
    }
    let limits = required("/proc/self/limits")?;
    let address = field(&limits, "Max address space")?;
    if address != "unlimited" {
        let cap = number(address)?;
        limit = limit.min(cap);
        available = available.min(cap.saturating_sub(virtual_bytes));
    }
    Ok((limit, available))
}
#[cfg(target_os = "linux")]
fn native() -> Result<(u64, u64)> {
    linux_bounds(&|p| std::fs::read_to_string(p))
}
#[cfg(target_os = "macos")]
fn native() -> Result<(u64, u64)> {
    Err(unavailable("macOS probes require S1b (#1133)"))
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn native() -> Result<(u64, u64)> {
    Err(Error::BackendNotCompiled("native memory admission"))
}
/// Executor-local managed pool. Clones share four admission slots and charged grants.
/// Grants conservatively remain fully charged until the plan drops; no RSS bound is promised.
#[derive(Clone, Debug)]
pub struct QueryMemory {
    state: std::sync::Arc<std::sync::Mutex<(u64, u64, usize)>>,
    probe: fn() -> Result<(u64, u64)>,
}
impl Default for QueryMemory {
    fn default() -> Self {
        static POOL: std::sync::OnceLock<QueryMemory> = std::sync::OnceLock::new();
        POOL.get_or_init(|| Self::with_probe(native)).clone()
    }
}
impl QueryMemory {
    /// Supply live effective-limit/available-byte probes from a supervisor.
    /// Every call must include ancestor and finite address-space constraints; failures must propagate.
    pub fn with_probe(probe: fn() -> Result<(u64, u64)>) -> Self {
        let state = Default::default();
        Self { state, probe }
    }
    pub(super) fn admit(&self, requested: Option<u64>) -> Result<MemoryGrant> {
        let locked = self.state.lock();
        let mut state = locked.map_err(|_| unavailable("admission lock"))?;
        let (limit, available) = (self.probe)()?;
        let mut metrics = MemoryMetrics::from_bounds(limit, available, requested)?;
        if state.0 == 0 {
            state.0 = metrics.managed_pool_bytes;
        }
        let pool = state.0.min(metrics.managed_pool_bytes);
        metrics.statement_grant_bytes = requested.unwrap_or((256 * MIB).min(pool / 4) & !4095);
        if state.2 == 4 || metrics.statement_grant_bytes > pool.saturating_sub(state.1) {
            return Err(Error::QueryCapacityExceeded);
        }
        metrics.managed_pool_bytes = pool;
        state.1 += metrics.statement_grant_bytes;
        state.2 += 1;
        let owner = self.clone();
        Ok(MemoryGrant { owner, metrics })
    }
}
#[derive(Debug)]
pub(super) struct MemoryGrant {
    owner: QueryMemory,
    pub metrics: MemoryMetrics,
}
impl Drop for MemoryGrant {
    fn drop(&mut self) {
        let mut state = self.owner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.1 -= self.metrics.statement_grant_bytes;
        state.2 -= 1;
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use Error::{MemoryAdmissionUnavailable as Refused, QueryCapacityExceeded as Capacity};
    fn fixture(v2: bool) -> BTreeMap<String, String> {
        let text = "/proc/meminfo=MemTotal: 8388608 kB|MemAvailable: 6291456 kB
/proc/self/status=VmSize: 65536 kB
/proc/self/limits=Max address space unlimited unlimited bytes
/proc/cgroups=memory\t0\t1\t1
/cg/cgroup.controllers=cpu
/proc/self/cgroup=0::/parent/child
/proc/self/mountinfo=1 0 0:1 / /cg rw - cgroup2 cgroup rw
/cg/memory.max=8589934592
/cg/memory.current=0
/cg/memory.stat=hierarchical_memory_limit 8589934592
/cg/parent/memory.max=1073741824
/cg/parent/memory.current=268435456
/cg/parent/memory.stat=hierarchical_memory_limit 1073741824
/cg/parent/child/memory.max=2147483648
/cg/parent/child/memory.current=134217728
/cg/parent/child/memory.stat=hierarchical_memory_limit 1073741824";
        let text = if v2 {
            text.into()
        } else {
            text.replace("0::", "4:memory:")
                .replace("cgroup2 cgroup rw", "cgroup cgroup rw,memory")
                .replace("memory.max", "memory.limit_in_bytes")
                .replace("memory.current", "memory.usage_in_bytes")
        };
        text.lines()
            .map(|line| {
                let (k, v) = line.split_once('=').unwrap();
                (k.into(), v.replace('|', "\n"))
            })
            .collect()
    }
    fn bounds(files: &BTreeMap<String, String>) -> Result<(u64, u64)> {
        let missing = std::io::ErrorKind::NotFound;
        linux_bounds(&|p| files.get(p).cloned().ok_or(missing.into()))
    }
    #[test]
    fn v1_ancestor_limit_and_usage() {
        assert_eq!(bounds(&fixture(false)).unwrap(), (1073741824, 805306368));
    }
    #[test]
    fn v2_ancestor_limit_and_usage() {
        assert_eq!(bounds(&fixture(true)).unwrap(), (1073741824, 805306368));
    }
    #[test]
    fn unlimited_and_host_defaults_use_same_fractions() {
        for v2 in [false, true] {
            let mut files = fixture(v2);
            for (path, value) in &mut files {
                match path.rsplit('/').next().unwrap() {
                    "memory.max" => *value = "max".into(),
                    "memory.limit_in_bytes" => *value = "9223372036854771712".into(),
                    "memory.stat" => {
                        *value = "hierarchical_memory_limit 9223372036854771712".into()
                    }
                    _ => {}
                }
            }
            let (limit, available) = bounds(&files).unwrap();
            assert_eq!((limit, available), (8192 * MIB, 6144 * MIB));
            files.insert("/proc/self/cgroup".into(), "1:cpu:/".into());
            assert_eq!(bounds(&files).unwrap().0, 8192 * MIB);
        }
    }
    #[test]
    fn missing_probe_is_not_an_unsupported_platform() {
        for path in ["/cg/parent/memory.max", "/cg/memory.max"] {
            let mut files = fixture(true);
            files.remove(path);
            let error = bounds(&files).unwrap_err();
            assert!(matches!(error, Error::MemoryLimitUnavailable(..)));
        }
    }
    #[test]
    fn executor_capacity_and_release() {
        static H: AtomicU64 = AtomicU64::new(768 * MIB);
        let pool = QueryMemory::with_probe(|| Ok((1024 * MIB, H.swap(1024 * MIB, Relaxed))));
        let grants: Vec<_> = (0..4).map(|_| pool.admit(None).unwrap()).collect();
        assert!(matches!(pool.admit(None), Err(Capacity)));
        drop(grants);
        let enlarged = pool.admit(Some(160 * MIB)).unwrap();
        assert_eq!(enlarged.metrics.statement_grant_bytes, 160 * MIB);
    }
    #[test]
    fn metrics_schema_and_small_pool_refusal() {
        let metrics = MemoryMetrics::from_bounds(1024 * MIB, 768 * MIB, None).unwrap();
        let expected = serde_json::json!({
            "effective_limit_bytes": 1024 * MIB, "available_bytes": 768 * MIB,
            "baseline_reserve_bytes": 128 * MIB, "managed_pool_bytes": 320 * MIB,
            "statement_grant_bytes": 80 * MIB
        });
        assert_eq!(serde_json::to_value(metrics).unwrap(), expected);
        let small = MemoryMetrics::from_bounds(128 * MIB, 64 * MIB, None);
        assert!(matches!(small, Err(Refused(..))));
        let oversized = MemoryMetrics::from_bounds(1024 * MIB, 768 * MIB, Some(321 * MIB));
        assert!(matches!(oversized, Err(Refused(..))));
    }
}
