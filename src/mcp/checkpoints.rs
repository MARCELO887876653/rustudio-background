//! Local, immutable named checkpoints. No arbitrary paths or overwrite.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 20;
type R<T> = Result<T, String>;

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn list(root: &Path) -> R<Vec<(String, u64)>> {
    let dirs = match fs::read_dir(root) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut entries = Vec::new();
    for entry in dirs {
        let entry = entry.map_err(|e| e.to_string())?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if valid_id(&id) && entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            if let Ok(meta) = fs::symlink_metadata(entry.path().join("place.rbxl")) {
                if meta.is_file() && meta.len() <= MAX_BYTES {
                    entries.push((id, meta.len()));
                }
            }
        }
    }
    entries.sort();
    Ok(entries)
}

pub fn verify(root: &Path, id: &str) -> R<PathBuf> {
    if !valid_id(id) {
        return Err("Invalid checkpoint name".into());
    }
    let dir = root.join(id);
    let place = dir.join("place.rbxl");
    let meta = fs::symlink_metadata(&place).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_BYTES {
        return Err("Invalid checkpoint file".into());
    }
    let hash_path = dir.join("place.sha256");
    let hash_meta = fs::symlink_metadata(&hash_path)
        .map_err(|_| "Checkpoint has no integrity hash; use the original local file workflow for legacy copies".to_string())?;
    if !hash_meta.file_type().is_file() || hash_meta.len() > 128 {
        return Err("Invalid checkpoint integrity file".into());
    }
    let expected = fs::read_to_string(&hash_path)
        .map_err(|_| "Invalid checkpoint integrity file".to_string())?;
    let bytes = fs::read(&place).map_err(|e| e.to_string())?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if expected.trim() != actual {
        return Err("Checkpoint SHA-256 mismatch; restore refused".into());
    }
    Ok(place)
}

pub fn create(root: &Path, id: &str, bytes: &[u8]) -> R<()> {
    if !valid_id(id) {
        return Err("Invalid checkpoint name".into());
    }
    if bytes.is_empty() || bytes.len() as u64 > MAX_BYTES {
        return Err("Checkpoint exceeds size limit or is empty".into());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    if list(root)?.len() >= MAX_ENTRIES {
        return Err("Checkpoint limit reached (20)".into());
    }
    let dir = root.join(id);
    fs::create_dir(&dir).map_err(|e| format!("Cannot create checkpoint: {e}"))?;
    let tmp = dir.join("place.pending");
    let hash_tmp = dir.join("hash.pending");
    let hash = format!("{:x}", Sha256::digest(bytes));
    let result = (|| -> std::io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        let mut hash_opts = fs::OpenOptions::new();
        hash_opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            hash_opts.mode(0o600);
        }
        let mut h = hash_opts.open(&hash_tmp)?;
        h.write_all(hash.as_bytes())?;
        h.sync_all()?;
        drop(h);
        fs::rename(&tmp, dir.join("place.rbxl"))?;
        fs::rename(&hash_tmp, dir.join("place.sha256"))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&hash_tmp);
        let _ = fs::remove_file(dir.join("place.rbxl"));
        let _ = fs::remove_file(dir.join("place.sha256"));
        let _ = fs::remove_dir(&dir);
        return Err(e.to_string());
    }
    Ok(())
}

pub fn path(root: &Path, id: &str) -> R<PathBuf> {
    if !valid_id(id) {
        return Err("Invalid checkpoint name".into());
    }
    if !list(root)?.iter().any(|(name, _)| name == id) {
        return Err("Checkpoint not found".into());
    }
    verify(root, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_and_over_limit_checkpoints_are_not_accepted() {
        let root =
            std::env::temp_dir().join(format!("rustudio-checkpoint-limit-{}", std::process::id()));
        fs::create_dir_all(root.join("incomplete")).unwrap();
        fs::write(root.join("incomplete/pending"), b"partial").unwrap();
        assert!(path(&root, "incomplete").is_err());
        assert!(create(&root, "empty", b"").is_err());
        for i in 0..MAX_ENTRIES {
            create(&root, &format!("checkpoint-{i}"), b"data").unwrap();
        }
        assert_eq!(list(&root).unwrap().len(), MAX_ENTRIES);
        assert!(create(&root, "overflow", b"data").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_checkpoint_paths_are_not_listed() {
        use std::os::unix::fs::symlink;
        let root =
            std::env::temp_dir().join(format!("rustudio-checkpoint-link-{}", std::process::id()));
        fs::create_dir_all(root.join("real")).unwrap();
        fs::write(root.join("real/place.rbxl"), b"data").unwrap();
        symlink(root.join("real"), root.join("linked")).unwrap();
        fs::create_dir(root.join("linked-file")).unwrap();
        symlink(
            root.join("real/place.rbxl"),
            root.join("linked-file/place.rbxl"),
        )
        .unwrap();
        assert_eq!(list(&root).unwrap(), vec![("real".into(), 4)]);
        assert!(path(&root, "linked").is_err());
        assert!(path(&root, "linked-file").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn checkpoint_hash_is_required_and_detects_tampering() {
        let root =
            std::env::temp_dir().join(format!("rustudio-checkpoint-hash-{}", std::process::id()));
        fs::create_dir_all(root.join("legacy")).unwrap();
        fs::write(root.join("legacy/place.rbxl"), b"legacy").unwrap();
        assert!(verify(&root, "legacy")
            .unwrap_err()
            .contains("no integrity hash"));
        create(&root, "secure", b"original").unwrap();
        assert!(verify(&root, "secure").is_ok());
        fs::write(root.join("secure/place.rbxl"), b"tampered").unwrap();
        assert!(verify(&root, "secure")
            .unwrap_err()
            .contains("SHA-256 mismatch"));
        assert!(path(&root, "secure").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn checkpoint_is_immutable_and_names_are_scoped() {
        let root = std::env::temp_dir().join(format!("rustudio-checkpoint-{}", std::process::id()));
        assert!(list(&root).unwrap().is_empty());
        assert!(create(&root, "../escape", b"bad").is_err());
        create(&root, "first", b"original").unwrap();
        assert!(create(&root, "first", b"replacement").is_err());
        assert_eq!(
            fs::read(path(&root, "first").unwrap()).unwrap(),
            b"original"
        );
        assert_eq!(list(&root).unwrap(), vec![("first".into(), 8)]);
        assert!(path(&root, "../first").is_err());
        assert!(path(&root, "missing").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
