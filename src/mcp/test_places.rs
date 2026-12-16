//! Restricted, explicitly approved Android local test place storage.
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

const MAX_PLACE_BYTES: u64 = 128 * 1024 * 1024;

pub fn root(path: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("MCP-Tests must be a regular private directory.".into());
    }
    path.canonicalize().map_err(|e| e.to_string())
}

pub fn path(root: &Path, spec: &str, allow_missing: bool) -> Result<PathBuf, String> {
    let raw = Path::new(spec.strip_prefix("@test/").unwrap_or(spec));
    let name = if raw.is_absolute() {
        raw.strip_prefix(root).map_err(|_| "Outside approved MCP-Tests folder.")?
    } else { raw };
    if name.components().count() != 1 || !matches!(name.components().next(), Some(Component::Normal(_))) {
        return Err("Only a single place filename in MCP-Tests is allowed.".into());
    }
    if !name.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("rbxl") || x.eq_ignore_ascii_case("rbxlx")) {
        return Err("Only .rbxl or .rbxlx is allowed in MCP-Tests.".into());
    }
    let file = root.join(name);
    match fs::symlink_metadata(&file) {
        Ok(m) => {
            if !m.is_file() || m.file_type().is_symlink() || m.len() == 0 || m.len() > MAX_PLACE_BYTES {
                return Err("Test place must be a regular nonempty file of at most 128 MiB.".into());
            }
            #[cfg(unix)]
            { use std::os::unix::fs::MetadataExt; if m.nlink() != 1 { return Err("Hard-linked places are not allowed.".into()); } }
            if file.canonicalize().map_err(|e| e.to_string())? != file { return Err("Noncanonical test path.".into()); }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && allow_missing => {}
        Err(e) => return Err(e.to_string()),
    }
    Ok(file)
}

pub fn write_new(file: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_PLACE_BYTES { return Err("Invalid test place size.".into()); }
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(file).map_err(|e| e.to_string())?;
    if let Err(e) = out.write_all(bytes).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(file);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v38_private_test_places_reject_escape_and_preserve_existing_file() {
        let dir = std::env::temp_dir().join(format!("rustudio-v38-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dir = root(&dir).unwrap();
        assert!(path(&dir, "../other.rbxl", true).is_err());
        assert!(path(&dir, "/outside.rbxl", true).is_err());
        assert!(path(&dir, "folder/x.rbxl", true).is_err());
        assert!(path(&dir, "script.lua", true).is_err());
        let file = path(&dir, "@test/V2.rbxl", true).unwrap();
        write_new(&file, b"place").unwrap();
        assert!(write_new(&file, b"replacement").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"place");
        assert_eq!(path(&dir, "@test/V2.rbxl", false).unwrap(), file);
        #[cfg(unix)] {
            std::os::unix::fs::symlink(&file, dir.join("link.rbxl")).unwrap();
            assert!(path(&dir, "link.rbxl", false).is_err());
            fs::hard_link(&file, dir.join("hard.rbxl")).unwrap();
            assert!(path(&dir, "hard.rbxl", false).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
