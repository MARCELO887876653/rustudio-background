//! Authenticated MCP chunk transfer into app-private storage.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_TRANSFER_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_BACKGROUND_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_CHUNK_BYTES: usize = 256 * 1024;
const MAX_ACTIVE_UPLOADS: usize = 1;
const MAX_COMPLETED_UPLOADS: usize = 32;
const MAX_STORED_BYTES: u64 = 256 * 1024 * 1024;
const STALE_AFTER_SECS: u64 = 24 * 60 * 60;
type R<T> = Result<T, String>;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    id: String,
    filename: String,
    total_bytes: u64,
    sha256: String,
    received_bytes: u64,
    next_chunk: u64,
    started_at: u64,
    complete: bool,
    imported: bool,
}

#[derive(Debug, Clone)]
pub struct Started {
    pub id: String,
    pub chunk_bytes: usize,
    pub max_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub next_chunk: u64,
}

#[derive(Debug, Clone)]
pub struct CompleteInfo {
    pub id: String,
    pub filename: String,
    pub bytes: u64,
    pub sha256: String,
    pub path: PathBuf,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn valid_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn safe_filename(name: &str) -> R<()> {
    if name.is_empty()
        || name.len() > 128
        || name.starts_with('.')
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._ -()".contains(&b))
    {
        return Err("Nome de arquivo inválido; envie apenas um nome simples, sem pastas.".into());
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    const ALLOWED: &[&str] = &[
        "rbxm", "rbxmx", "rbxl", "rbxlx", "fbx", "obj", "gltf", "glb", "mesh", "png", "jpg",
        "jpeg", "bmp", "tga", "dds", "mp3", "ogg", "wav", "flac",
    ];
    if !ALLOWED.contains(&ext.as_str()) {
        return Err("Formato não permitido. Aceitos: RBXM/RBXMX/RBXL/RBXLX, FBX/OBJ/GLTF/GLB/MESH, imagens e áudio.".into());
    }
    Ok(())
}

fn private_root(root: &Path) -> R<PathBuf> {
    fs::create_dir_all(root).map_err(|e| format!("Armazenamento privado indisponível: {e}"))?;
    let meta = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("MCP-Imports precisa ser uma pasta privada normal.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Não foi possível proteger MCP-Imports: {e}"))?;
    }
    fs::canonicalize(root).map_err(|e| e.to_string())
}

fn upload_dir(root: &Path, id: &str) -> R<PathBuf> {
    if !valid_id(id) {
        return Err("ID de transferência inválido.".into());
    }
    let root = private_root(root)?;
    let dir = root.join(id);
    let meta =
        fs::symlink_metadata(&dir).map_err(|_| "Transferência não encontrada.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Pasta de transferência inválida.".into());
    }
    let resolved = fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    if resolved.parent() != Some(root.as_path()) {
        return Err("Transferência fora do armazenamento privado.".into());
    }
    Ok(resolved)
}

fn read_manifest(dir: &Path) -> R<Manifest> {
    let path = dir.join("manifest.json");
    let meta = fs::symlink_metadata(&path)
        .map_err(|_| "Manifesto de transferência ausente.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 4096 {
        return Err("Manifesto de transferência inválido.".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_slice(&bytes)
        .map_err(|_| "Manifesto de transferência inválido.".to_string())?;
    if m.version != 1
        || !valid_id(&m.id)
        || safe_filename(&m.filename).is_err()
        || m.total_bytes == 0
        || m.total_bytes > MAX_TRANSFER_BYTES
        || m.sha256.len() != 64
        || !m.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Manifesto de transferência inválido.".into());
    }
    Ok(m)
}

fn write_manifest(dir: &Path, m: &Manifest) -> R<()> {
    let bytes = serde_json::to_vec(m).map_err(|e| e.to_string())?;
    let tmp = dir.join("manifest.pending");
    let dst = dir.join("manifest.json");
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
    f.write_all(&bytes).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    fs::rename(tmp, dst).map_err(|e| e.to_string())
}

fn hash_file(path: &Path, limit: u64) -> R<(u64, String)> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or("Tamanho de arquivo inválido")?;
        if total > limit {
            return Err("Arquivo excede o limite de transferência.".into());
        }
        hash.update(&buf[..n]);
    }
    Ok((total, format!("{:x}", hash.finalize())))
}

fn check_capacity(root: &Path, incoming_bytes: u64) -> R<()> {
    let mut active = 0usize;
    let mut completed = 0usize;
    let mut stored = 0u64;
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            continue;
        }
        let dir = entry.path();
        let Ok(m) = read_manifest(&dir) else { continue };
        if m.complete {
            completed += 1;
            stored = stored.saturating_add(m.total_bytes);
        } else if now().saturating_sub(m.started_at) > STALE_AFTER_SECS {
            let _ = fs::remove_dir_all(&dir);
        } else {
            active += 1;
        }
    }
    if active >= MAX_ACTIVE_UPLOADS {
        return Err("Já existe uma transferência incompleta. Finalize-a ou aguarde a limpeza automática após 24 horas.".into());
    }
    if completed >= MAX_COMPLETED_UPLOADS
        || stored.saturating_add(incoming_bytes) > MAX_STORED_BYTES
    {
        return Err("Armazenamento de transferências cheio (máximo: 32 arquivos ou 256 MiB). Remova arquivos antigos de MCP-Imports.".into());
    }
    Ok(())
}

pub fn begin(root: &Path, filename: &str, total_bytes: u64, expected_sha256: &str) -> R<Started> {
    safe_filename(filename)?;
    if total_bytes == 0 || total_bytes > MAX_TRANSFER_BYTES {
        return Err("O arquivo precisa ter entre 1 byte e 64 MiB.".into());
    }
    let hash = expected_sha256.to_ascii_lowercase();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("SHA-256 inválido: informe 64 caracteres hexadecimais.".into());
    }
    let root = private_root(root)?;
    check_capacity(&root, total_bytes)?;
    let nonce = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seed = format!(
        "{}:{}:{}:{}:{}:{}",
        filename,
        total_bytes,
        hash,
        nanos,
        std::process::id(),
        nonce
    );
    let id = format!("{:x}", Sha256::digest(seed.as_bytes()))[..24].to_string();
    let dir = root.join(&id);
    fs::create_dir(&dir).map_err(|e| format!("Não foi possível iniciar a transferência: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    let part = dir.join("data.part");
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    if let Err(e) = opts.open(part) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e.to_string());
    }
    let manifest = Manifest {
        version: 1,
        id: id.clone(),
        filename: filename.to_string(),
        total_bytes,
        sha256: hash,
        received_bytes: 0,
        next_chunk: 0,
        started_at: now(),
        complete: false,
        imported: false,
    };
    if let Err(e) = write_manifest(&dir, &manifest) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(Started {
        id,
        chunk_bytes: MAX_CHUNK_BYTES,
        max_bytes: MAX_TRANSFER_BYTES,
    })
}

pub fn append(root: &Path, id: &str, index: u64, data_b64: &str) -> R<Progress> {
    let dir = upload_dir(root, id)?;
    let mut m = read_manifest(&dir)?;
    if m.complete {
        return Err("Transferência já foi finalizada.".into());
    }
    if index != m.next_chunk {
        return Err(format!(
            "Chunk fora de ordem: esperado {}, recebido {}.",
            m.next_chunk, index
        ));
    }
    let max_b64 = MAX_CHUNK_BYTES.div_ceil(3) * 4;
    if data_b64.len() > max_b64 {
        return Err("Chunk excede 256 KiB (base64). Divida o arquivo em partes menores.".into());
    }
    let bytes = STANDARD
        .decode(data_b64)
        .map_err(|_| "Chunk base64 inválido.".to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_CHUNK_BYTES {
        return Err("Cada chunk deve conter entre 1 byte e 256 KiB.".into());
    }
    let next = m
        .received_bytes
        .checked_add(bytes.len() as u64)
        .ok_or("Tamanho de transferência inválido")?;
    if next > m.total_bytes {
        return Err("Os chunks ultrapassam o tamanho total declarado.".into());
    }
    let part = dir.join("data.part");
    let existing = fs::metadata(&part)
        .map_err(|_| "Arquivo parcial ausente.".to_string())?
        .len();
    if existing < m.received_bytes {
        return Err("Arquivo parcial foi truncado; reinicie a transferência.".into());
    }
    if existing > m.received_bytes {
        OpenOptions::new()
            .write(true)
            .open(&part)
            .and_then(|f| f.set_len(m.received_bytes))
            .map_err(|e| format!("Não foi possível recuperar o chunk anterior: {e}"))?;
    }
    let mut f = OpenOptions::new()
        .append(true)
        .open(&part)
        .map_err(|e| e.to_string())?;
    f.write_all(&bytes).map_err(|e| e.to_string())?;
    f.sync_data().map_err(|e| e.to_string())?;
    m.received_bytes = next;
    m.next_chunk += 1;
    write_manifest(&dir, &m)?;
    Ok(Progress {
        received_bytes: m.received_bytes,
        total_bytes: m.total_bytes,
        next_chunk: m.next_chunk,
    })
}

pub fn finish(root: &Path, id: &str) -> R<CompleteInfo> {
    let dir = upload_dir(root, id)?;
    let mut m = read_manifest(&dir)?;
    if m.complete {
        return complete_info(root, id);
    }
    if m.received_bytes != m.total_bytes {
        return Err(format!(
            "Transferência incompleta: {} de {} bytes recebidos.",
            m.received_bytes, m.total_bytes
        ));
    }
    let part = dir.join("data.part");
    let (bytes, actual) = hash_file(&part, MAX_TRANSFER_BYTES)?;
    if bytes != m.total_bytes || actual != m.sha256 {
        let _ = fs::remove_dir_all(&dir);
        return Err(
            "SHA-256 ou tamanho não conferem; a transferência inválida foi descartada.".into(),
        );
    }
    let final_path = dir.join(&m.filename);
    fs::rename(&part, &final_path)
        .map_err(|e| format!("Não foi possível finalizar o arquivo: {e}"))?;
    m.complete = true;
    if let Err(e) = write_manifest(&dir, &m) {
        let _ = fs::rename(&final_path, &part);
        return Err(e);
    }
    Ok(CompleteInfo {
        id: m.id,
        filename: m.filename,
        bytes,
        sha256: actual,
        path: final_path,
    })
}

pub fn complete_info(root: &Path, id: &str) -> R<CompleteInfo> {
    let dir = upload_dir(root, id)?;
    let m = read_manifest(&dir)?;
    if !m.complete {
        return Err("Transferência ainda não foi finalizada.".into());
    }
    if m.imported {
        return Err(
            "Este arquivo já foi importado; inicie outra transferência para importá-lo novamente."
                .into(),
        );
    }
    let path = dir.join(&m.filename);
    let meta =
        fs::symlink_metadata(&path).map_err(|_| "Arquivo transferido ausente.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() != m.total_bytes {
        return Err("Arquivo transferido foi alterado ou tem tamanho inválido.".into());
    }
    let (size, actual) = hash_file(&path, MAX_TRANSFER_BYTES)?;
    if size != m.total_bytes || actual != m.sha256 {
        return Err("Verificação SHA-256 falhou; o arquivo transferido foi alterado.".into());
    }
    Ok(CompleteInfo {
        id: m.id,
        filename: m.filename,
        bytes: size,
        sha256: actual,
        path,
    })
}

pub fn read_complete(root: &Path, id: &str) -> R<(CompleteInfo, Vec<u8>)> {
    let info = complete_info(root, id)?;
    let mut file = File::open(&info.path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if bytes.len() as u64 + n as u64 > MAX_TRANSFER_BYTES {
            return Err("Arquivo excede o limite de 64 MiB.".into());
        }
        bytes
            .try_reserve(n)
            .map_err(|_| "Memória insuficiente para importar o arquivo.".to_string())?;
        bytes.extend_from_slice(&chunk[..n]);
    }
    if bytes.len() as u64 != info.bytes || format!("{:x}", Sha256::digest(&bytes)) != info.sha256 {
        return Err("SHA-256 mudou durante a leitura; importação cancelada.".into());
    }
    Ok((info, bytes))
}

pub fn mark_imported(root: &Path, id: &str) -> R<()> {
    let dir = upload_dir(root, id)?;
    let mut m = read_manifest(&dir)?;
    if !m.complete || m.imported {
        return Err("Estado de importação inválido.".into());
    }
    m.imported = true;
    write_manifest(&dir, &m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    fn temp_root() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rustudio-mcp-transfer-{}-{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn round_trip_two_mib_file_in_base64_chunks_with_sha256() {
        let root = temp_root();
        let original = rustudio_core::doc::Document::new_place()
            .encode_all(true)
            .unwrap();
        let closing = b"</roblox>";
        let at = original
            .windows(closing.len())
            .position(|w| w == closing)
            .unwrap();
        let target: usize = 2 * 1024 * 1024;
        let padding = target.saturating_sub(original.len() + 7);
        let mut bytes = Vec::with_capacity(original.len() + padding + 7);
        bytes.extend_from_slice(&original[..at]);
        bytes.extend_from_slice(b"<!--");
        bytes.resize(bytes.len() + padding, b'x');
        bytes.extend_from_slice(b"-->");
        bytes.extend_from_slice(&original[at..]);
        assert!(bytes.len() >= 2 * 1024 * 1024);
        let sha = format!("{:x}", Sha256::digest(&bytes));
        let started = begin(&root, "MenuTransferTest.rbxmx", bytes.len() as u64, &sha).unwrap();
        assert_eq!(started.chunk_bytes, 256 * 1024);
        let mut index = 0u64;
        for part in bytes.chunks(MAX_CHUNK_BYTES) {
            let encoded = STANDARD.encode(part);
            let progress = append(&root, &started.id, index, &encoded).unwrap();
            index += 1;
            assert_eq!(progress.next_chunk, index);
        }
        let complete = finish(&root, &started.id).unwrap();
        assert_eq!(complete.bytes, bytes.len() as u64);
        assert_eq!(complete.sha256, sha);
        let (verified, received) = read_complete(&root, &started.id).unwrap();
        assert_eq!(verified.path.file_name().unwrap(), "MenuTransferTest.rbxmx");
        assert_eq!(received, bytes);
        let imported = rustudio_core::asset_import::import_local_bytes(
            "MenuTransferTest.rbxmx",
            &received,
            None,
            rustudio_core::asset_import::TargetKind::Workspace,
        )
        .expect("transferred RBXMX imports");
        assert!(imported.descendants().next().is_some());
        mark_imported(&root, &started.id).unwrap();
        assert!(complete_info(&root, &started.id)
            .unwrap_err()
            .contains("já foi importado"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_out_of_order_oversized_chunks_and_path_traversal() {
        let root = temp_root();
        let bytes = b"abc";
        let sha = format!("{:x}", Sha256::digest(bytes));
        assert!(begin(&root, "../evil.rbxmx", 3, &sha).is_err());
        let started = begin(&root, "safe.rbxmx", 3, &sha).unwrap();
        let data = STANDARD.encode(bytes);
        assert!(append(&root, &started.id, 1, &data)
            .unwrap_err()
            .contains("fora de ordem"));
        assert!(append(
            &root,
            &started.id,
            0,
            &STANDARD.encode(vec![1u8; MAX_CHUNK_BYTES + 1])
        )
        .unwrap_err()
        .contains("256 KiB"));
        let p = append(&root, &started.id, 0, &data).unwrap();
        assert_eq!(p.received_bytes, 3);
        assert_eq!(finish(&root, &started.id).unwrap().sha256, sha);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_wrong_hash_and_total_over_64_mib() {
        let root = temp_root();
        assert!(begin(&root, "big.rbxmx", MAX_TRANSFER_BYTES + 1, &"0".repeat(64)).is_err());
        let started = begin(&root, "wrong.rbxmx", 3, &"0".repeat(64)).unwrap();
        append(&root, &started.id, 0, &STANDARD.encode(b"abc")).unwrap();
        assert!(finish(&root, &started.id).unwrap_err().contains("SHA-256"));
        fs::remove_dir_all(root).unwrap();
    }
}
