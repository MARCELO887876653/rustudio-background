//! Strict local-only staging for background visual model imports.
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_INSTANCES: usize = 2048;

pub fn read_model(root: &Path, spec: &str) -> Result<(PathBuf, Vec<u8>), String> {
    fs::create_dir_all(root).map_err(|_| "Armazenamento privado indisponível".to_string())?;
    let root_meta =
        fs::symlink_metadata(root).map_err(|_| "Armazenamento privado indisponível".to_string())?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("A pasta privada MCP-Imports não é um diretório válido".into());
    }
    let root =
        fs::canonicalize(root).map_err(|_| "Armazenamento privado indisponível".to_string())?;
    // Uploads finished by file_transfer_finish live under an ID subdirectory.
    // Permit only verified, completed transfers, never arbitrary nested paths.
    let uploaded_id = spec.strip_prefix("@upload/").map(str::to_owned).or_else(|| {
        let path = Path::new(spec);
        let rel = path.strip_prefix(&root).ok()?;
        let mut parts = rel.components();
        match (parts.next(), parts.next(), parts.next()) {
            (Some(Component::Normal(id)), Some(Component::Normal(_)), None) =>
                id.to_str().map(str::to_owned),
            _ => None,
        }
    });
    if let Some(id) = uploaded_id {
        let info = super::file_transfer::complete_info(&root, &id)
            .map_err(|e| format!("file/upload_id {id:?}: {e}"))?;
        if !spec.starts_with("@upload/") && Path::new(spec) != info.path.as_path() {
            return Err(format!("file: nome não corresponde ao arquivo transferido {:?}", info.filename));
        }
        if info.bytes > MAX_BYTES {
            return Err(format!("file/size_bytes: {} excede o limite de 32 MiB.", info.bytes));
        }
        if !info.path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("rbxmx")) {
            return Err(format!("file/extension: {:?}; esperado .rbxmx.", info.filename));
        }
        let (info, bytes) = super::file_transfer::read_complete(&root, &id)
            .map_err(|e| format!("file/upload_id {id:?}: {e}"))?;
        validate_xml(&bytes)?;
        return Ok((info.path, bytes));
    }
    let candidate = if let Some(name) = spec.strip_prefix("@model/") {
        let rel = Path::new(name);
        if rel.components().count() != 1
            || !matches!(rel.components().next(), Some(Component::Normal(_)))
        {
            return Err(format!("file: {spec:?} deve usar @model/<nome.rbxmx> sem subpastas, ou @upload/<upload_id> após file_transfer_finish."));
        }
        root.join(rel)
    } else {
        PathBuf::from(spec)
    };
    let meta = fs::symlink_metadata(&candidate)
        .map_err(|e| format!("file: {spec:?}: {e}; para arquivo transferido use @upload/<upload_id>."))?;
    if !meta.file_type().is_file() {
        return Err(format!("file: {spec:?} não é arquivo regular (links simbólicos são bloqueados)."));
    }
    if meta.len() == 0 || meta.len() > MAX_BYTES {
        return Err(format!("file/size_bytes: {} bytes; esperado arquivo não vazio de até 32 MiB.", meta.len()));
    }
    let path = fs::canonicalize(&candidate)
        .map_err(|e| format!("file: {spec:?}: {e}; para arquivo transferido use @upload/<upload_id>."))?;
    if path.parent() != Some(root.as_path()) || !path.starts_with(&root) {
        return Err(format!("file: {spec:?} está fora da pasta MCP-Imports autorizada; use @model/nome.rbxmx ou @upload/<upload_id>."));
    }
    if !path.extension().and_then(|v| v.to_str()).is_some_and(|v| v.eq_ignore_ascii_case("rbxmx")) {
        return Err(format!("file/extension: {spec:?}; esperado .rbxmx."));
    }
    // The decoder needs one contiguous byte slice, but the file is read in
    // bounded 64 KiB chunks and never reserves the full untrusted metadata size.
    let mut input = fs::File::open(&path)
        .map_err(|e| format!("file: {spec:?}: {e}; para arquivo transferido use @upload/<upload_id>."))?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = input
            .read(&mut chunk)
            .map_err(|_| "Falha ao ler o modelo preparado.".to_string())?;
        if n == 0 {
            break;
        }
        if bytes.len() as u64 + n as u64 > MAX_BYTES {
            return Err(
                "O modelo excede o limite de 32 MiB da importação MCP em segundo plano.".into(),
            );
        }
        bytes.try_reserve(n).map_err(|_| {
            "Memória insuficiente para preparar o modelo; libere memória e tente novamente."
                .to_string()
        })?;
        bytes.extend_from_slice(&chunk[..n]);
    }
    if bytes.is_empty() {
        return Err("O modelo preparado está vazio.".into());
    }
    validate_xml(&bytes)?;
    Ok((path, bytes))
}

pub fn validate_xml(bytes: &[u8]) -> Result<(), String> {
    let xml = std::str::from_utf8(bytes)
        .map_err(|_| "O modelo precisa estar em XML UTF-8".to_string())?;
    let trimmed = xml.trim_start_matches('\u{feff}').trim_start();
    if !(trimmed.starts_with("<?xml") || trimmed.starts_with("<roblox")) {
        return Err("O modelo precisa estar em XML UTF-8".into());
    }
    let upper = xml.to_ascii_uppercase();
    // SYSTEM / PUBLIC are ordinary text inside Roblox properties. External
    // declarations require a DOCTYPE or ENTITY, both still expressly blocked.
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err("file/XML: declarações DOCTYPE ou ENTITY não são permitidas.".into());
    }
    Ok(())
}

pub fn visual_class_allowed(class: &str) -> bool {
    rustudio_core::doc::is_a(class, "BasePart")
        || rustudio_core::doc::is_a(class, "GuiObject")
        || rustudio_core::doc::is_a(class, "LayerCollector")
        || rustudio_core::doc::is_a(class, "Constraint")
        || rustudio_core::doc::is_a(class, "Light")
        || rustudio_core::doc::is_a(class, "PostEffect")
        || rustudio_core::doc::is_a(class, "SoundEffect")
        || rustudio_core::doc::is_a(class, "UIComponent")
        || matches!(
            class,
            "Model"
                | "Folder"
                | "WorldModel"
                | "Camera"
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
                | "Sound"
                | "SoundGroup"
                | "ScreenGui"
                | "BillboardGui"
                | "SurfaceGui"
                | "UICorner"
                | "UIStroke"
                | "UIGradient"
                | "UIListLayout"
                | "UIGridLayout"
                | "UIPageLayout"
                | "UITableLayout"
                | "UIScale"
                | "UIPadding"
                | "UIAspectRatioConstraint"
                | "UISizeConstraint"
                | "UITextSizeConstraint"
                | "UIFlexItem"
                | "Sky"
                | "Atmosphere"
                | "Clouds"
                | "BloomEffect"
                | "BlurEffect"
                | "ColorCorrectionEffect"
                | "DepthOfFieldEffect"
                | "SunRaysEffect"
        )
}

/// Counts imported instances without counting the structural DataModel root.
/// WeakDom::descendants() includes that root as its first item.
pub fn instance_counts(dom: &rbx_dom_weak::WeakDom) -> (usize, usize) {
    let root = dom.root_ref();
    let mut count = 0;
    let mut scripts = 0;
    for inst in dom.descendants().filter(|inst| inst.referent() != root) {
        count += 1;
        if rustudio_core::doc::is_a(inst.class.as_str(), "LuaSourceContainer") {
            scripts += 1;
        }
    }
    (count, scripts)
}

/// Validates a staged background import before any instance is pasted.
/// Only the structural DataModel root is skipped; every imported instance is checked.
pub fn validate_visual_dom(dom: &rbx_dom_weak::WeakDom) -> Result<(usize, usize), String> {
    let (count, scripts) = instance_counts(dom);
    if count == 0 {
        return Err("O arquivo não contém instâncias importáveis.".into());
    }
    if count > MAX_INSTANCES {
        return Err("A importação em segundo plano permite no máximo 2.048 instâncias.".into());
    }
    if scripts > 0 {
        let root = dom.root_ref();
        if let Some(inst) = dom.descendants().find(|inst| inst.referent() != root && rustudio_core::doc::is_a(inst.class.as_str(), "LuaSourceContainer")) {
            return Err(format!("file/class: instância {:?}, classe {:?}: scripts executáveis bloqueados ({scripts} encontrados).", inst.name, inst.class));
        }
        return Err(format!("file/class: scripts executáveis bloqueados ({scripts} encontrados)."));
    }
    let root = dom.root_ref();
    if let Some(inst) = dom.descendants().find(|inst| {
        inst.referent() != root && !visual_class_allowed(inst.class.as_str())
    }) {
        return Err(format!(
            "file/class: instância {:?}, classe {:?} não permitida; somente objetos visuais/áudio aprovados.",
            inst.name, inst.class
        ));
    }
    Ok((count, scripts))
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
    fn v37_import_reports_field_and_allows_ordinary_xml_property_text() {
        let root = temp_root();
        let error = read_model(&root, "@model/Piloto.rbxmx").unwrap_err();
        assert!(error.contains("file:") && error.contains("Piloto.rbxmx") && error.contains("@upload/"), "{error}");
        assert!(validate_xml(b"<roblox><Item class=\"TextLabel\"><Properties><string name=\"Text\">A PUBLIC SYSTEM test</string></Properties></Item></roblox>").is_ok());
        assert!(validate_xml(b"<!DOCTYPE roblox><roblox/>").is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn v37_import_reads_verified_transfer_id_and_returned_path() {
        use ::base64::Engine as _;
        use sha2::{Digest, Sha256};
        let root = temp_root();
        let bytes = b"<roblox version=\"4\"/>";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let started = super::super::file_transfer::begin(&root, "Piloto.rbxmx", bytes.len() as u64, &digest).unwrap();
        let payload = ::base64::engine::general_purpose::STANDARD.encode(bytes);
        super::super::file_transfer::append(&root, &started.id, 0, &payload).unwrap();
        let done = super::super::file_transfer::finish(&root, &started.id).unwrap();
        assert_eq!(read_model(&root, &format!("@upload/{}", started.id)).unwrap().1, bytes.to_vec());
        assert_eq!(read_model(&root, done.path.to_str().unwrap()).unwrap().1, bytes.to_vec());
        assert!(read_model(&root, done.path.with_file_name("Other.rbxmx").to_str().unwrap()).unwrap_err().contains("file:"));
        fs::remove_dir_all(root).unwrap();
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
        use std::fs::File;
        File::create(root.join("large.rbxmx"))
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(read_model(&root, "@model/large.rbxmx")
            .unwrap_err()
            .contains("32 MiB"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn accepts_real_rbxmx_larger_than_previous_four_mib_limit() {
        use rustudio_core::doc::Document;
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        let original = Document::new_place().encode_all(true).unwrap();
        let closing = b"</roblox>";
        let at = original
            .windows(closing.len())
            .position(|w| w == closing)
            .expect("encoded place has a roblox root");
        let target: usize = 8 * 1024 * 1024;
        let padding = target.saturating_sub(original.len() + 7);
        let mut large = Vec::with_capacity(original.len() + padding + 7);
        large.extend_from_slice(&original[..at]);
        large.extend_from_slice(b"<!--");
        large.resize(large.len() + padding, b'x');
        large.extend_from_slice(b"-->");
        large.extend_from_slice(&original[at..]);
        assert!(large.len() > 4 * 1024 * 1024);
        fs::write(root.join("large.rbxmx"), &large).unwrap();

        let (path, bytes) = read_model(&root, "@model/large.rbxmx").unwrap();
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("large.rbxmx")
        );
        assert_eq!(bytes.len(), large.len());
        let decoded = Document::decode(&bytes).expect("large staged RBXMX decodes");
        assert!(decoded.descendants().next().is_some());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn visual_allowlist_covers_normal_scene_ui_and_audio_classes_but_not_code() {
        for class in [
            "Part", "MeshPart", "Model", "Folder", "Attachment",
            "Frame", "TextLabel", "ImageLabel", "ScreenGui",
            "BillboardGui", "SurfaceGui", "SurfaceAppearance",
            "Decal", "Texture", "Sound", "SoundGroup",
            "PointLight", "ParticleEmitter", "UICorner", "UIPageLayout",
        ] {
            assert!(visual_class_allowed(class), "{class} should be allowed");
        }
        for class in [
            "DataModel", "Script", "LocalScript", "ModuleScript",
            "CoreScript", "RemoteEvent", "RemoteFunction",
        ] {
            assert!(!visual_class_allowed(class), "{class} must stay blocked");
        }
    }

    #[test]
    fn validates_rbxmx_visual_scene_and_ui_without_rejecting_datamodel_root() {
        use rbx_dom_weak::InstanceBuilder;
        use rustudio_core::doc::Document;

        let mut source = Document::new_place();
        let workspace = source.workspace().unwrap();
        let model = source.insert(
            workspace,
            InstanceBuilder::new("Model").with_name("VisualPackage"),
        );
        source.insert(model, InstanceBuilder::new("Part").with_name("Part"));
        let folder = source.insert(
            model,
            InstanceBuilder::new("Folder").with_name("Folder"),
        );
        let screen = source.insert(
            folder,
            InstanceBuilder::new("ScreenGui").with_name("ScreenGui"),
        );
        let frame = source.insert(
            screen,
            InstanceBuilder::new("Frame").with_name("Frame"),
        );
        source.insert(
            frame,
            InstanceBuilder::new("TextLabel").with_name("TextLabel"),
        );
        source.insert(
            frame,
            InstanceBuilder::new("ImageLabel").with_name("ImageLabel"),
        );

        let bytes = source.encode(&[model], true).unwrap();
        let dom = Document::decode(&bytes).unwrap();
        assert_eq!(
            dom.get_by_ref(dom.root_ref()).unwrap().class.as_str(),
            "DataModel"
        );
        assert_eq!(validate_visual_dom(&dom).unwrap(), (7, 0));
    }

    #[test]
    fn validates_png_and_audio_as_visual_background_assets() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([120, 40, 220, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut png),
                image::ImageFormat::Png,
            )
            .unwrap();

        for (target, expected_class) in [
            (rustudio_core::asset_import::TargetKind::GuiObject, "ImageLabel"),
            (rustudio_core::asset_import::TargetKind::Workspace, "Decal"),
        ] {
            let dom = rustudio_core::asset_import::import_local_bytes(
                "test-axiom.png",
                &png,
                None,
                target,
            )
            .unwrap();
            assert_eq!(validate_visual_dom(&dom).unwrap(), (1, 0));
            let root = dom.root_ref();
            let imported = dom
                .descendants()
                .find(|inst| inst.referent() != root)
                .unwrap();
            assert_eq!(imported.class.as_str(), expected_class);
        }

        let wav = b"RIFF\0\0\0\0WAVE";
        let audio = rustudio_core::asset_import::import_local_bytes(
            "test-tone.wav",
            wav,
            None,
            rustudio_core::asset_import::TargetKind::Workspace,
        )
        .unwrap();
        assert_eq!(validate_visual_dom(&audio).unwrap(), (1, 0));
        let root = audio.root_ref();
        let sound = audio
            .descendants()
            .find(|inst| inst.referent() != root)
            .unwrap();
        assert_eq!(sound.class.as_str(), "Sound");
    }

    #[test]
    fn staged_rbxmx_rejects_executable_scripts() {
        use rbx_dom_weak::InstanceBuilder;
        use rustudio_core::doc::Document;

        let mut source = Document::new_place();
        let workspace = source.workspace().unwrap();
        let model = source.insert(
            workspace,
            InstanceBuilder::new("Model").with_name("UnsafePackage"),
        );
        source.insert(
            model,
            InstanceBuilder::new("Script").with_name("BlockedScript"),
        );
        let bytes = source.encode(&[model], true).unwrap();
        let dom = Document::decode(&bytes).unwrap();
        let error = validate_visual_dom(&dom).unwrap_err();
        assert!(error.contains("scripts executáveis"), "{error}");
    }
}
