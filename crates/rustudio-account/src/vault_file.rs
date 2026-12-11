//! Atomic persistence of sealed vault entries. No cryptographic keys or
//! plaintext are accepted here.
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn replace(path: &Path, sealed: &[u8]) -> io::Result<()> {
    if !sealed.starts_with(b"vault-v1:") || sealed.len() <= 9 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Missing vault envelope",
        ));
    }
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "No vault directory"))?;
    std::fs::create_dir_all(dir)?;
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".vault-{}-{seq}.tmp", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    let result = (|| {
        f.write_all(sealed)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_rejects_unsealed_and_preserves_existing_entry() {
        let dir = std::env::temp_dir().join(format!("rustudio-vault-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("fixture");
        replace(&file, b"vault-v1:synthetic-old").unwrap();
        assert!(replace(&file, b"not-sealed").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"vault-v1:synthetic-old");
        replace(&file, b"vault-v1:synthetic-new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"vault-v1:synthetic-new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_commit_removes_its_temporary_file() {
        let dir =
            std::env::temp_dir().join(format!("rustudio-vault-failure-{}", std::process::id()));
        let target = dir.join("existing-directory");
        std::fs::create_dir_all(&target).unwrap();
        assert!(replace(&target, b"vault-v1:synthetic").is_err());
        assert!(target.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
