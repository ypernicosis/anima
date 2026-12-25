use alloc::{format, string::String, vec::Vec};
use core::hash::Hasher as _;
use std::{
    hash::DefaultHasher,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const MAGIC: &[u8; 8] = b"KSHADER1";
const COMPILER: &str = "d3dcompiler_47.dll";

static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
static COMPILER_IDENTITY: OnceLock<Option<String>> = OnceLock::new();

pub fn set_shader_cache_directory(directory: PathBuf) {
    let _ = DIRECTORY.set(directory);
}

pub(super) struct CachedShader {
    path: PathBuf,
    key: Vec<u8>,
}

fn hash(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u64(seed);
    for part in parts {
        hasher.write(part);
    }
    hasher.finish()
}

fn file_identity(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(format!("{}|{}|{}", path.display(), metadata.len(), modified.as_nanos()))
}

fn compiler_identity() -> Option<&'static str> {
    COMPILER_IDENTITY
        .get_or_init(|| {
            let beside_program = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(COMPILER))).filter(|path| path.is_file());
            let system = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32").join(COMPILER));
            beside_program.or(system).and_then(|path| file_identity(&path))
        })
        .as_deref()
}

fn push(key: &mut Vec<u8>, part: &[u8]) {
    key.extend_from_slice(&(part.len() as u64).to_le_bytes());
    key.extend_from_slice(part);
}

pub(super) fn cached_shader(source: &str, source_name: Option<&core::ffi::CStr>, entry_point: &str, target: &str, flags: u32) -> Option<CachedShader> {
    let directory = DIRECTORY.get()?;
    let compiler = compiler_identity()?;
    let mut key = Vec::with_capacity(source.len() + 256);
    key.extend_from_slice(MAGIC);
    push(&mut key, compiler.as_bytes());
    push(&mut key, target.as_bytes());
    push(&mut key, entry_point.as_bytes());
    push(&mut key, source_name.map(|name| name.to_bytes()).unwrap_or_default());
    push(&mut key, &flags.to_le_bytes());
    push(&mut key, source.as_bytes());
    let name = format!("{:016x}{:016x}.fxc", hash(0, &[&key]), hash(1, &[&key]));
    Some(CachedShader { path: directory.join(name), key })
}

impl CachedShader {
    pub(super) fn load(&self) -> Option<Vec<u8>> {
        let bytes = std::fs::read(&self.path).ok()?;
        let key_end = self.key.len();
        let stored_key = bytes.get(..key_end)?;
        if stored_key != self.key.as_slice() {
            return None;
        }
        let rest = &bytes[key_end..];
        let (code, check) = rest.split_last_chunk::<8>()?;
        if u64::from_le_bytes(*check) != hash(2, &[&self.key, code]) || !code.starts_with(b"DXBC") {
            return None;
        }
        Some(code.to_vec())
    }

    pub(super) fn store(&self, code: &[u8]) {
        let Some(directory) = self.path.parent() else { return };
        if std::fs::create_dir_all(directory).is_err() {
            return;
        }
        let mut bytes = Vec::with_capacity(self.key.len() + code.len() + 8);
        bytes.extend_from_slice(&self.key);
        bytes.extend_from_slice(code);
        bytes.extend_from_slice(&hash(2, &[&self.key, code]).to_le_bytes());
        let partial = self.path.with_extension(format!("{}-{:?}.part", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        if std::fs::write(&partial, &bytes).is_err() || std::fs::rename(&partial, &self.path).is_err() {
            let _ = std::fs::remove_file(&partial);
        }
    }
}
