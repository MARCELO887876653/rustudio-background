//! Strict local-only staging for background visual model imports.
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_INSTANCES: usize = 2048;

pub fn read_model(root: &Path, spec: &str) -> Result<(PathBuf, Vec<u8>), String> {
    fs::create_dir_all(root).map_err(|_| "Private storage unavailable".to_string())?;
    let root_meta =
        fs::symlink_metadata(root).map_err(|_| "Private storage unavailable".to_string())?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Private MCP-Imports storage is not a regular directory".into());
    }
    let root = fs::canonicalize(root).map_err(|_| "Private storage unavailable".to_string())?;
    let candidate = if let Some(name) = spec.strip_prefix("@model/") {
        let rel = Path::new(name);
        if rel.components().count() != 1
            || !matches!(rel.components().next(), Some(Component::Normal(_)))
        {
            return Err("Invalid staged file".into());
        }
        root.join(rel)
    } else {
        PathBuf::from(spec)
    };
    let meta = fs::symlink_metadata(&candidate).map_err(|_| "Invalid staged file".to_string())?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_BYTES {
        return Err("Model must be a regular file of at most 4 MiB".into());
    }
    let path = fs::canonicalize(&candidate).map_err(|_| "Invalid staged file".to_string())?;
    if path.parent() != Some(root.as_path())
        || !path.starts_with(&root)
        || !path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.eq_ignore_ascii_case("rbxmx"))
    {
        return Err("File outside the authorized MCP-Imports folder".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    fs::File::open(&path)
        .map_err(|_| "Invalid staged file".to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Invalid staged file".to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_BYTES {
        return Err("Model exceeds 4 MiB".into());
    }
    validate_xml(&bytes)?;
    Ok((path, bytes))
}

pub fn validate_xml(bytes: &[u8]) -> Result<(), String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "Model must be XML UTF-8".to_string())?;
    let trimmed = xml.trim_start_matches('\u{feff}').trim_start();
    if !(trimmed.starts_with("<?xml") || trimmed.starts_with("<roblox")) {
        return Err("Model must be XML UTF-8".into());
    }
    let upper = xml.to_ascii_uppercase();
    let normalized = upper
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>();
    if normalized.contains("<!DOCTYPE")
        || normalized.contains("<!ENTITY")
        || normalized.contains(" SYSTEM ")
        || normalized.contains(" PUBLIC ")
    {
        return Err("XML invalid or with declarations not permitted".into());
    }
    Ok(())
}

pub fn visual_class_allowed(class: &str) -> bool {
    rustudio_core::doc::is_a(class, "BasePart")
        || rustudio_core::doc::is_a(class, "GuiObject")
        || matches!(
            class,
            "Model"
                | "Folder"
                | "Attachment"
                | "SurfaceAppearance"
                | "SpecialMesh"
                | "Decal"
                | "Texture"
                | "Weld"
                | "WeldConstraint"
                | "Motor6D"
                | "PointLight"
                | "SpotLight"
                | "SurfaceLight"
                | "ParticleEmitter"
                | "Trail"
                | "Beam"
                | "Highlight"
                | "Fire"
                | "Smoke"
                | "Sparkles"
                | "UICorner"
                | "UIStroke"
                | "UIGradient"
                | "UIListLayout"
                | "UIGridLayout"
                | "UIScale"
                | "UIPadding"
                | "UIAspectRatioConstraint"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustudio-mcp-import-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn accepts_only_a_direct_rbxmx_in_the_staging_root() {
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("chair.rbxmx"),
            b"<?xml version=\"1.0\"?><roblox/>",
        )
        .unwrap();
        assert!(read_model(&root, "@model/chair.rbxmx").is_ok());
        assert!(read_model(&root, "../chair.rbxmx").is_err());
        assert!(read_model(&root, "@model/../chair.rbxmx").is_err());
        assert!(read_model(&root, &root.join("chair.rbxmx").display().to_string()).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_files_outside_the_staging_root() {
        use std::os::unix::fs::symlink;
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        let outside = root.with_extension("outside.rbxmx");
        fs::write(&outside, b"<?xml version=\"1.0\"?><roblox/>").unwrap();
        symlink(&outside, root.join("linked.rbxmx")).unwrap();
        assert!(read_model(&root, "@model/linked.rbxmx").is_err());
        assert!(read_model(&root, &outside.display().to_string()).is_err());
        fs::remove_dir_all(root).unwrap();
        fs::remove_file(outside).unwrap();
    }

    #[test]
    fn rejects_binary_oversized_and_declared_xml() {
        assert!(validate_xml(b"not xml").is_err());
        assert!(validate_xml(b"<?xml version=\"1.0\"?><!DOCTYPE roblox><roblox/>").is_err());
        assert!(validate_xml(
            b"<?xml version=\"1.0\"?><!DOCTYPE roblox SYSTEM 'file:///private'><roblox/>"
        )
        .is_err());
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("large.rbxmx"), vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        assert!(read_model(&root, "@model/large.rbxmx").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn visual_allowlist_excludes_scripts() {
        assert!(visual_class_allowed("Part"));
        assert!(visual_class_allowed("MeshPart"));
        assert!(visual_class_allowed("Model"));
        assert!(visual_class_allowed("SurfaceAppearance"));
        assert!(!visual_class_allowed("Script"));
        assert!(!visual_class_allowed("ModuleScript"));
        assert!(!visual_class_allowed("RemoteEvent"));
    }
}
