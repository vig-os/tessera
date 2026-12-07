//! Repository-wide storage lifetime protection (ADR-0069 D1).
use std::fs::{File, TryLockError};
use std::sync::Arc;

use tessera_core::{Error, Result};

use super::{Repository, WriterLock};

/// Shared repository-wide GC lease. Clones retain the same open-file description;
/// independent admissions use independent descriptions. The final clone's drop releases it.
/// Retain a clone in every asynchronous read task, including during cancellation cleanup.
///
/// This protects storage lifetime, not a transaction cut. It writes no pin, acquires no
/// writer lock and performs no fsync. Ordinary commits continue while readers hold it;
/// long readers can defer reclamation indefinitely. There is no retry or expiry policy.
/// Linux and macOS use std's `flock` locks, attached to open-file descriptions.
/// Solaris std uses process-associated `fcntl` locks: closing another descriptor can release
/// them, so admission refuses that unsupported lifetime model. Coherent local advisory locks
/// are required; NFS and object-store coordination are unsupported. Readers open read-only;
/// collectors open read-write, as exclusive `fcntl` locking requires writable access.
/// Descriptors are close-on-exec. After fork, the child must close inherited leases before
/// doing other work; never pass leases to child processes. OS closure after a crash releases
/// protection once the last inherited descriptor is closed.
#[derive(Clone, Debug)]
#[must_use = "retain the lease until every repository read task has stopped"]
pub struct GcReadLease {
    _file: Arc<File>,
}

#[cfg(test)]
thread_local! {
    static SHARED_LOCK_ERRNO: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    static BEFORE_ADMISSION: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

fn shared_lock(file: &File) -> std::result::Result<(), TryLockError> {
    #[cfg(test)]
    if let Some(errno) = SHARED_LOCK_ERRNO.with(|slot| slot.take()) {
        return Err(TryLockError::Error(std::io::Error::from_raw_os_error(
            errno,
        )));
    }
    file.try_lock_shared()
}

impl Repository {
    pub(super) fn gc_write_lease(&self, _writer: &WriterLock) -> Result<File> {
        if cfg!(target_os = "solaris") {
            return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
        }
        let file = self.open_gc_lock(true)?;
        match file.try_lock() {
            Ok(()) => {
                #[cfg(test)]
                crate::durable::seam::record(crate::durable::seam::Event::GcLeaseAcquired);
                Ok(file)
            }
            Err(TryLockError::WouldBlock) => Err(Error::GcBusy {
                root: self.root.clone(),
            }),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Acquire a shared GC lease before resolving any ref or address for a snapshot.
    /// Opens the stable `gc.lock` read-only and never creates or repairs repository files.
    /// A collector holding the exclusive lease returns [`Error::SnapshotBusy`] immediately;
    /// unsupported locking or other OS errors are returned as [`Error::Io`], with no fallback.
    /// Layout 3 alone cannot supply ADR-0070's layout-4 global atomic query cut.
    pub fn gc_read_lease(&self) -> Result<GcReadLease> {
        if cfg!(target_os = "solaris") {
            return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
        }
        self.layout()?;
        #[cfg(test)]
        BEFORE_ADMISSION.with(|slot| {
            let before = slot.borrow_mut().take();
            if let Some(before) = before {
                before();
            }
        });
        let file = self.open_gc_lock(false)?;
        match shared_lock(&file) {
            Ok(()) => Ok(GcReadLease {
                _file: Arc::new(file),
            }),
            Err(TryLockError::WouldBlock) => Err(Error::SnapshotBusy {
                root: self.root.clone(),
            }),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::GC_LOCK;
    use super::*;
    use std::os::fd::AsRawFd;

    #[test]
    fn unsupported_locking_refuses_full_admission() {
        if super::super::tests::isolated() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        for errno in [libc::ENOLCK, libc::EOPNOTSUPP] {
            SHARED_LOCK_ERRNO.with(|slot| slot.set(Some(errno)));
            assert!(matches!(repo.gc_read_lease(), Err(Error::Io(error))
                if error.raw_os_error() == Some(errno)));
        }
    }

    #[test]
    fn admission_refuses_a_symlink_swapped_after_layout_check() {
        if super::super::tests::isolated() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let lock = dir.path().join(GC_LOCK);
        let target = dir.path().join("target");
        std::fs::write(&target, b"untouched").unwrap();
        BEFORE_ADMISSION.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                std::fs::remove_file(&lock).unwrap();
                std::os::unix::fs::symlink(target, lock).unwrap();
            }))
        });
        assert!(matches!(
            repo.gc_read_lease(),
            Err(Error::InvalidGcLock { .. })
        ));
    }

    fn fd_flags(file: &File, command: libc::c_int) -> libc::c_int {
        // SAFETY: the borrowed File owns a live descriptor; these queries take no pointer argument.
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), command) };
        assert!(flags >= 0, "fcntl: {}", std::io::Error::last_os_error());
        flags
    }

    #[test]
    fn shared_descriptor_is_read_only_and_close_on_exec() {
        if super::super::tests::isolated() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let lease = repo.gc_read_lease().unwrap();
        assert_eq!(
            fd_flags(&lease._file, libc::F_GETFL) & libc::O_ACCMODE,
            libc::O_RDONLY
        );
        assert_ne!(fd_flags(&lease._file, libc::F_GETFD) & libc::FD_CLOEXEC, 0);
        drop(lease);
        let writer = repo.lock().unwrap();
        assert_ne!(fd_flags(&writer._file, libc::F_GETFD) & libc::FD_CLOEXEC, 0);
        let collector = repo.gc_write_lease(&writer).unwrap();
        assert_eq!(
            fd_flags(&collector, libc::F_GETFL) & libc::O_ACCMODE,
            libc::O_RDWR
        );
        assert_ne!(fd_flags(&collector, libc::F_GETFD) & libc::FD_CLOEXEC, 0);
    }
}
