//! ADR-0070 P1 primitives. Layout 4 cannot yet be opened or created by `Repository`.
//! These primitives do not publish, recover, or certify a query cut (P2–P7, #1118–#1123).
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use tessera_core::{Error, Result};

const MARKER: &[u8] = b"tessera-repository 4\n";
const FENCE: &str = "coordinator.lock";

// Canonical lowercase UUID metadata; equality alone never proves shared authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DomainId(String);

fn invalid(root: &Path, reason: impl Into<String>) -> Error {
    Error::InvalidCommitDomain {
        root: root.to_path_buf(),
        reason: reason.into(),
    }
}

fn open_error(root: &Path, e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ELOOP) {
        invalid(root, e.to_string())
    } else {
        e.into()
    }
}

thread_local! {
    static AFTER_LOCK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

impl DomainId {
    pub(crate) fn read(root: &Path) -> Result<Self> {
        use std::io::Read;
        let mut bytes = Vec::new();
        regular(root, "layout", false)?
            .take(23)
            .read_to_end(&mut bytes)?;
        if bytes != MARKER {
            return Err(invalid(root, "expected exact layout-4 marker"));
        }
        bytes.clear();
        regular(root, "domain", false)?
            .take(55)
            .read_to_end(&mut bytes)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| invalid(root, "domain is not UTF-8"))?;
        let uuid = text
            .strip_prefix("tessera-domain 1\n")
            .and_then(|s| s.strip_suffix('\n'))
            .filter(|s| s.len() == 36)
            .ok_or_else(|| invalid(root, "invalid domain record version or length"))?;
        if !uuid.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        }) || uuid == "00000000-0000-0000-0000-000000000000"
        {
            return Err(invalid(root, "expected a nonnil lowercase UUID"));
        }
        Ok(Self(uuid.into()))
    }
}

fn regular(root: &Path, name: &str, writable: bool) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = OpenOptions::new()
        .read(true)
        .write(writable)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(root.join(name))
        .map_err(|e| {
            if std::fs::symlink_metadata(root.join(name)).is_ok_and(|m| !m.is_file()) {
                invalid(root, format!("{name}: not a regular file"))
            } else {
                open_error(root, e)
            }
        })?;
    if !file.metadata()?.is_file() {
        return Err(invalid(root, format!("{name}: not a regular file")));
    }
    Ok(file)
}

#[derive(Debug)]
#[must_use = "retain the fence for the entire coordinator or frozen-reader lifetime"]
pub(crate) struct CoordinatorFence {
    _file: File,
}

impl CoordinatorFence {
    pub(crate) fn acquire(root: &Path) -> Result<Self> {
        Self::lock(root, false)
    }

    pub(crate) fn probe(root: &Path) -> Result<Self> {
        Self::lock(root, true)
    }

    fn lock(root: &Path, shared: bool) -> Result<Self> {
        if !cfg!(any(target_os = "linux", target_os = "macos")) {
            return Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into());
        }
        let identity = DomainId::read(root)?;
        let file = regular(root, FENCE, !shared)?;
        let result = if shared {
            file.try_lock_shared()
        } else {
            file.try_lock()
        };
        match result {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(Error::CoordinatorBusy { root: root.into() })
            }
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        AFTER_LOCK.with(|slot| {
            if let Some(after) = slot.borrow_mut().take() {
                after();
            }
        });
        let locked = file.metadata()?;
        let path = std::fs::symlink_metadata(root.join(FENCE)).map_err(|e| open_error(root, e))?;
        if !path.is_file() || (locked.dev(), locked.ino()) != (path.dev(), path.ino()) {
            return Err(invalid(root, "coordinator fence was replaced"));
        }
        if DomainId::read(root)? != identity {
            return Err(invalid(root, "identity changed during fence acquisition"));
        }
        Ok(Self { _file: file })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::Repository;
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    const RECORD: &str = "tessera-domain 1\n01234567-89ab-4def-8123-456789abcdef\n";

    fn assert_damaged<T>(result: Result<T>) {
        assert!(matches!(result, Err(Error::InvalidCommitDomain { .. })));
    }
    fn assert_busy(result: Result<CoordinatorFence>) {
        assert!(matches!(result, Err(Error::CoordinatorBusy { .. })));
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        Repository::init(dir.path()).unwrap();
        std::fs::write(dir.path().join("layout"), MARKER).unwrap();
        std::fs::write(dir.path().join("domain"), RECORD).unwrap();
        File::create(dir.path().join(FENCE))
            .unwrap()
            .sync_all()
            .unwrap();
        dir
    }

    #[test]
    fn domain_identity_is_stable_and_strict() {
        let dir = fixture();
        let id = DomainId::read(dir.path()).unwrap();
        assert_eq!(id.0, "01234567-89ab-4def-8123-456789abcdef");
        assert_eq!(DomainId::read(dir.path()).unwrap(), id);
        let record = std::fs::read_to_string(dir.path().join("domain")).unwrap();
        for bad in [format!("{record}x"), record.repeat(2)] {
            std::fs::write(dir.path().join("domain"), bad).unwrap();
            assert_damaged(DomainId::read(dir.path()));
        }
        for bad in [
            "",
            "tessera-domain 2\n01234567-89ab-4def-8123-456789abcdef\n",
            "tessera-domain 1\n00000000-0000-0000-0000-000000000000\n",
            "tessera-domain 1\n01234567-89AB-4def-8123-456789abcdef\n",
        ] {
            std::fs::write(dir.path().join("domain"), bad).unwrap();
            assert_damaged(DomainId::read(dir.path()));
        }
    }

    #[test]
    fn io_errors_and_replaced_fences_refuse() {
        let dir = fixture();
        let path = dir.path().join("domain");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0)).unwrap();
        assert!(matches!(DomainId::read(dir.path()), Err(Error::Io(e))
            if e.kind() == std::io::ErrorKind::PermissionDenied));
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let root = dir.path().to_path_buf();
        AFTER_LOCK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                std::fs::rename(root.join(FENCE), root.join("old-fence")).unwrap();
                File::create(root.join(FENCE)).unwrap();
            }))
        });
        assert_damaged(CoordinatorFence::acquire(dir.path()));
    }

    #[test]
    fn layout_four_is_private_and_strict() {
        let dir = fixture();
        assert!(DomainId::read(dir.path()).is_ok());
        assert!(matches!(
            Repository::open(dir.path()),
            Err(Error::UnsupportedRepositoryLayout { .. })
        ));
        assert!(matches!(
            Repository::init(dir.path()),
            Err(Error::UnsupportedRepositoryLayout { .. })
        ));
        for marker in [
            b"tessera-repository 3\n".as_slice(),
            b"tessera-repository 4",
            b"tessera-repository 4\nextra",
        ] {
            std::fs::write(dir.path().join("layout"), marker).unwrap();
            assert!(DomainId::read(dir.path()).is_err());
        }
        let fresh = tempfile::tempdir().unwrap();
        Repository::init(fresh.path()).unwrap();
        Repository::open(fresh.path()).unwrap();
        assert_eq!(
            std::fs::read(fresh.path().join("layout")).unwrap(),
            super::super::LAYOUT_V3.as_bytes()
        );
        assert!(!fresh.path().join("domain").exists());
    }

    #[test]
    fn coordinator_fence_is_stable_and_nonblocking() {
        if super::super::tests::isolated() {
            return;
        }
        if let Some(root) = std::env::var_os("TESSERA_P1_FENCE_CHILD") {
            assert_busy(CoordinatorFence::acquire(Path::new(&root)));
            println!("fence contention confirmed"); // guardrails-ok: child protocol confirmation
            return;
        }
        let dir = fixture();
        let path = dir.path().join(FENCE);
        let ino = std::fs::metadata(&path).unwrap().ino();
        let probe = CoordinatorFence::probe(dir.path()).unwrap();
        assert_busy(CoordinatorFence::acquire(dir.path()));
        drop(probe);
        let writer = CoordinatorFence::acquire(dir.path()).unwrap();
        assert_busy(CoordinatorFence::acquire(dir.path()));
        assert_busy(CoordinatorFence::probe(dir.path()));
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env("TESSERA_P1_FENCE_CHILD", dir.path())
            .output()
            .unwrap();
        assert!(status.status.success());
        assert!(String::from_utf8(status.stdout)
            .unwrap()
            .contains("fence contention confirmed"));
        drop(writer);
        drop(CoordinatorFence::acquire(dir.path()).unwrap());
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), ino);
        std::fs::remove_file(&path).unwrap();
        assert_damaged(CoordinatorFence::acquire(dir.path()));
        assert!(!path.exists());
        symlink("domain", &path).unwrap();
        assert_damaged(CoordinatorFence::probe(dir.path()));
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
    }
}
