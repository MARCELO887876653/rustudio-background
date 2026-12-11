//! Private export and restore workflow for dead-session AutoSaves, including
//! legacy raw Place files without metadata.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use crate::autosave::{self, RecoveryEntry};
use rustudio_core::doc::DocKind;
use serde::{Deserialize, Serialize};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXPORTS: usize = 20;
const MANIFEST_VERSION: u32 = 1;
type R<T> = Result<T, String>;

#[derive(Debug, Clone, Serialize)]
pub struct Available {
    pub id: String,
    pub title: String,
    pub bytes: u64,
    pub saved_at_unix: u64,
    pub legacy_source: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Exported {
    pub id: String,
    pub title: String,
    pub bytes: u64,
    pub saved_at_unix: u64,
    pub sha256: String,
    pub legacy_source: bool,
    pub integrity_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    id: String,
    title: String,
    source_name: String,
    saved_at_unix: u64,
    bytes: u64,
    sha256: String,
    file_name: String,
    legacy_source: bool,
}

struct Candidate {
    info: Available,
    source: PathBuf,
    extension: &'static str,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn private_dir(path: &Path) -> R<()> {
    fs::create_dir_all(path).map_err(|e| format!("Private recovery storage unavailable: {e}"))?;
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Private recovery storage unavailable: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("MCP-Recovered must be a regular private directory".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Cannot secure MCP-Recovered: {e}"))?;
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn candidate(source_root: &Path, entry: &RecoveryEntry) -> R<Candidate> {
    let root_meta = fs::symlink_metadata(source_root)
        .map_err(|_| "AutoSaves folder is unavailable".to_string())?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("AutoSaves must be a regular directory".into());
    }
    if entry.kind != DocKind::Place || entry.owner_alive {
        return Err("Only dead-session local Place recoveries can be exported".into());
    }
    if let Some(meta) = &entry.meta {
        if meta.cloud.is_some() || meta.project_file.is_some() {
            return Err("Cloud and project-linked recovery files are excluded".into());
        }
    }
    let meta = fs::symlink_metadata(&entry.data_path)
        .map_err(|_| "Recovery source is unavailable".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES
    {
        return Err("Recovery source is not a safe regular Place file or exceeds 64 MiB".into());
    }
    let root =
        fs::canonicalize(source_root).map_err(|_| "AutoSaves folder is unavailable".to_string())?;
    let path = fs::canonicalize(&entry.data_path)
        .map_err(|_| "Recovery source is unavailable".to_string())?;
    if path.parent() != Some(root.as_path()) {
        return Err("Recovery source is outside the AutoSaves folder".into());
    }
    let extension = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "rbxl" => "rbxl",
        "rbxlx" => "rbxlx",
        _ => return Err("Only .rbxl and .rbxlx Place recoveries are supported".into()),
    };
    let bytes = fs::read(&path).map_err(|_| "Could not read recovery source".to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_BYTES {
        return Err("Recovery source exceeds the export limit".into());
    }
    let legacy = entry.meta.is_none();
    let seed = if let Some(meta) = &entry.meta {
        format!("auto:{}", meta.id)
    } else {
        format!(
            "legacy:{}:{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("recovery"),
            hash(&bytes)
        )
    };
    let id = format!(
        "{}-{}",
        if legacy { "legacy" } else { "auto" },
        &hash(seed.as_bytes())[..20]
    );
    let source_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("recovery.rbxl");
    let title = entry
        .meta
        .as_ref()
        .map(|m| m.title.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(source_name)
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect::<String>();
    Ok(Candidate {
        info: Available {
            id,
            title,
            bytes: bytes.len() as u64,
            saved_at_unix: entry.saved_at_unix,
            legacy_source: legacy,
        },
        source: path,
        extension,
    })
}

fn candidates(source_root: &Path) -> Vec<Candidate> {
    let Ok(root_meta) = fs::symlink_metadata(source_root) else {
        return Vec::new();
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Vec::new();
    }
    autosave::scan_and_clean_dir(source_root, None)
        .into_iter()
        .filter_map(|entry| candidate(source_root, &entry).ok())
        .take(MAX_EXPORTS)
        .collect()
}

pub fn list_available(source_root: &Path) -> Vec<Available> {
    let mut result = candidates(source_root)
        .into_iter()
        .map(|candidate| candidate.info)
        .collect::<Vec<_>>();
    result.sort_by(|a, b| b.saved_at_unix.cmp(&a.saved_at_unix));
    result
}

pub fn list_exports(root: &Path) -> Vec<Exported> {
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return Vec::new();
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut result = entries
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.to_string();
            let (_, exported) = verify_export(root, &id).ok()?;
            Some(exported)
        })
        .collect::<Vec<_>>();
    result.sort_by(|a, b| b.saved_at_unix.cmp(&a.saved_at_unix));
    result
}

pub fn export(source_root: &Path, root: &Path, id: &str) -> R<Exported> {
    if !valid_id(id) {
        return Err("Invalid recovery id".into());
    }
    let candidate = candidates(source_root)
        .into_iter()
        .find(|candidate| candidate.info.id == id)
        .ok_or_else(|| {
            "Recovery entry not found, active, or not eligible for private export".to_string()
        })?;
    private_dir(root)?;
    if list_exports(root).len() >= MAX_EXPORTS {
        return Err("MCP-Recovered limit reached (20 exports)".into());
    }
    let dir = root.join(id);
    fs::create_dir(&dir).map_err(|e| format!("Cannot create recovery export: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Cannot secure recovery export: {e}"))?;
    }

    let extension = candidate.extension;
    let file_name = format!("place.{extension}");
    let data_path = dir.join(&file_name);
    let pending = dir.join("place.pending");
    let manifest_path = dir.join("manifest.json");
    let manifest_pending = dir.join("manifest.pending");
    let result = (|| -> R<Manifest> {
        let bytes = fs::read(&candidate.source)
            .map_err(|_| "Could not read recovery source".to_string())?;
        if bytes.len() as u64 != candidate.info.bytes
            || bytes.is_empty()
            || bytes.len() as u64 > MAX_BYTES
        {
            return Err("Recovery source changed during export; retry from a fresh listing".into());
        }
        let digest = hash(&bytes);
        write_new(&pending, &bytes).map_err(|e| format!("Could not write recovery export: {e}"))?;
        fs::rename(&pending, &data_path)
            .map_err(|e| format!("Could not commit recovery data: {e}"))?;
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            id: candidate.info.id.clone(),
            title: candidate.info.title.clone(),
            source_name: candidate
                .source
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("recovery.rbxl")
                .to_string(),
            saved_at_unix: candidate.info.saved_at_unix,
            bytes: bytes.len() as u64,
            sha256: digest,
            file_name,
            legacy_source: candidate.info.legacy_source,
        };
        let json = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("Could not encode recovery manifest: {e}"))?;
        write_new(&manifest_pending, &json)
            .map_err(|e| format!("Could not write recovery manifest: {e}"))?;
        fs::rename(&manifest_pending, &manifest_path)
            .map_err(|e| format!("Could not commit recovery manifest: {e}"))?;
        Ok(manifest)
    })();

    match result {
        Ok(manifest) => Ok(Exported {
            id: manifest.id,
            title: manifest.title,
            bytes: manifest.bytes,
            saved_at_unix: manifest.saved_at_unix,
            sha256: manifest.sha256,
            legacy_source: manifest.legacy_source,
            integrity_verified: true,
        }),
        Err(error) => {
            let _ = fs::remove_file(&pending);
            let _ = fs::remove_file(&manifest_pending);
            let _ = fs::remove_file(&data_path);
            let _ = fs::remove_file(&manifest_path);
            let _ = fs::remove_dir(&dir);
            Err(error)
        }
    }
}

pub fn verify_export(root: &Path, id: &str) -> R<(PathBuf, Exported)> {
    if !valid_id(id) {
        return Err("Invalid recovery id".into());
    }
    let root_meta = fs::symlink_metadata(root)
        .map_err(|_| "MCP-Recovered folder is unavailable".to_string())?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("MCP-Recovered must be a regular private directory".into());
    }
    let dir = root.join(id);
    let dir_meta =
        fs::symlink_metadata(&dir).map_err(|_| "Recovery export not found".to_string())?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Err("Invalid recovery export directory".into());
    }
    let manifest_path = dir.join("manifest.json");
    let manifest_meta = fs::symlink_metadata(&manifest_path)
        .map_err(|_| "Recovery manifest is missing".to_string())?;
    if manifest_meta.file_type().is_symlink()
        || !manifest_meta.is_file()
        || manifest_meta.len() > 4096
    {
        return Err("Invalid recovery manifest".into());
    }
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(&manifest_path).map_err(|_| "Could not read recovery manifest".to_string())?,
    )
    .map_err(|_| "Invalid recovery manifest".to_string())?;
    if manifest.version != MANIFEST_VERSION
        || manifest.id != id
        || !matches!(manifest.file_name.as_str(), "place.rbxl" | "place.rbxlx")
        || manifest.bytes == 0
        || manifest.bytes > MAX_BYTES
    {
        return Err("Invalid recovery manifest fields".into());
    }
    let path = dir.join(&manifest.file_name);
    let meta = fs::symlink_metadata(&path).map_err(|_| "Recovery data is missing".to_string())?;
    if meta.file_type().is_symlink()
        || !meta.is_file()
        || meta.len() == 0
        || meta.len() > MAX_BYTES
    {
        return Err("Invalid recovery data file".into());
    }
    let bytes = fs::read(&path).map_err(|_| "Could not read recovery data".to_string())?;
    let actual = hash(&bytes);
    if bytes.len() as u64 != manifest.bytes || actual != manifest.sha256 {
        return Err("Recovery export SHA-256 mismatch; restore refused".into());
    }
    Ok((
        path,
        Exported {
            id: manifest.id,
            title: manifest.title,
            bytes: manifest.bytes,
            saved_at_unix: manifest.saved_at_unix,
            sha256: manifest.sha256,
            legacy_source: manifest.legacy_source,
            integrity_verified: true,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("rustudio-recovered-{tag}-{n}"));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn legacy_place_is_listed_exported_and_hash_verified() {
        let base = temp_dir("legacy");
        let source = base.join("AutoSaves");
        let root = base.join("MCP-Recovered");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("OldPlace.rbxl"), b"legacy place bytes").unwrap();
        let available = list_available(&source);
        assert_eq!(available.len(), 1);
        assert!(available[0].legacy_source);
        let exported = export(&source, &root, &available[0].id).unwrap();
        assert!(exported.integrity_verified);
        let (path, verified) = verify_export(&root, &exported.id).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"legacy place bytes");
        assert_eq!(verified.sha256, exported.sha256);
        assert!(export(&source, &root, &exported.id).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn dead_metadata_recovery_is_exported_but_live_and_cloud_entries_are_not() {
        let base = temp_dir("metadata");
        let source = base.join("AutoSaves");
        let root = base.join("MCP-Recovered");
        fs::create_dir_all(source.join(".meta")).unwrap();
        let bytes = b"metadata-backed recovery";
        fs::write(source.join("autosave-session.rbxl"), bytes).unwrap();
        let meta = autosave::RecoveryMeta {
            version: 1,
            id: "session-dead".into(),
            pid: u32::MAX,
            file_name: "autosave-session.rbxl".into(),
            title: "RecoveredPlace".into(),
            kind: "Place".into(),
            original_path: None,
            cloud: None,
            project_file: None,
            saved_at_unix: 123,
            revision: 7,
            instance_count: 4,
            byte_size: bytes.len() as u64,
            dismissed: false,
        };
        fs::write(
            source.join(".meta/session-dead.json"),
            serde_json::to_vec(&meta).unwrap(),
        )
        .unwrap();
        let available = list_available(&source);
        assert_eq!(available.len(), 1);
        assert!(!available[0].legacy_source);
        assert_eq!(available[0].title, "RecoveredPlace");
        let exported = export(&source, &root, &available[0].id).unwrap();
        assert!(verify_export(&root, &exported.id).is_ok());

        let live = autosave::RecoveryMeta {
            id: "session-live".into(),
            pid: std::process::id(),
            file_name: "autosave-live.rbxl".into(),
            ..meta.clone()
        };
        fs::write(source.join("autosave-live.rbxl"), bytes).unwrap();
        fs::write(
            source.join(".meta/session-live.json"),
            serde_json::to_vec(&live).unwrap(),
        )
        .unwrap();
        let cloud = autosave::RecoveryMeta {
            id: "session-cloud".into(),
            pid: u32::MAX,
            file_name: "autosave-cloud.rbxl".into(),
            cloud: Some(rustudio_account::CloudOrigin {
                universe_id: 1,
                place_id: 1,
                version: 1,
                name: "Cloud".into(),
                experience: "Cloud".into(),
                root_place_id: 1,
                creator_id: 1,
                creator_type: rustudio_account::CreatorKind::User,
                creator_name: String::new(),
                team_create: None,
                local_copy: false,
            }),
            ..meta
        };
        fs::write(source.join("autosave-cloud.rbxl"), bytes).unwrap();
        fs::write(
            source.join(".meta/session-cloud.json"),
            serde_json::to_vec(&cloud).unwrap(),
        )
        .unwrap();
        assert_eq!(list_available(&source).len(), 1);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn tampered_export_and_symlink_source_are_rejected() {
        let base = temp_dir("tamper");
        let source = base.join("AutoSaves");
        let root = base.join("MCP-Recovered");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("Place.rbxl"), b"safe bytes").unwrap();
        let item = list_available(&source).pop().unwrap();
        let exported = export(&source, &root, &item.id).unwrap();
        fs::write(root.join(&item.id).join("place.rbxl"), b"tampered").unwrap();
        assert!(verify_export(&root, &item.id)
            .unwrap_err()
            .contains("SHA-256 mismatch"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            fs::remove_file(source.join("Place.rbxl")).unwrap();
            fs::write(base.join("outside.rbxl"), b"outside").unwrap();
            symlink(base.join("outside.rbxl"), source.join("linked.rbxl")).unwrap();
            assert!(list_available(&source).is_empty());
            let linked_root = base.join("linked-autosaves");
            symlink(&source, &linked_root).unwrap();
            assert!(list_available(&linked_root).is_empty());
        }
        let _ = exported;
        fs::remove_dir_all(base).unwrap();
    }
}
