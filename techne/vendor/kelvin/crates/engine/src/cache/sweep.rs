use std::fs::OpenOptions;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::{is_plain_folder, open_without_following, Cache, Kind, MAGIC};

pub const BOUND_BYTES: u64 = 256 << 20;
pub(super) const TEMPORARY_PREFIX: &str = "tmp-";
const TEMPORARY_LIFE: Duration = Duration::from_secs(600);

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn children(folder: &Path) -> impl Iterator<Item = (String, std::fs::Metadata, PathBuf)> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|child| Some((child.file_name().into_string().ok()?, child.metadata().ok()?, child.path())))
}

fn starts_with_magic(path: &Path) -> bool {
    let mut head = [0u8; MAGIC.len()];
    open_without_following(OpenOptions::new().read(true), path).and_then(|mut file| file.read_exact(&mut head)).is_ok() && &head == MAGIC
}

impl Cache {
    pub fn sweep(&self, bound: u64) {
        if !self.is_own() {
            return;
        }
        let now = SystemTime::now();
        let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for kind in Kind::ALL {
            let folder = self.dir.join(kind.extension());
            if !is_plain_folder(&folder) {
                continue;
            }
            for (_, _, shard) in children(&folder).filter(|(name, meta, _)| meta.is_dir() && is_hex(name, 2)) {
                for (name, meta, path) in children(&shard).filter(|(_, meta, _)| meta.is_file()) {
                    let Ok(modified) = meta.modified() else { continue };
                    let temporary = name.strip_prefix(TEMPORARY_PREFIX).is_some_and(|random| is_hex(random, 16));
                    let entry = name.split_once('.').is_some_and(|(key, extension)| is_hex(key, 64) && extension == kind.extension());
                    if !(temporary || entry) || !(starts_with_magic(&path) || temporary && meta.len() == 0) {
                        continue;
                    }
                    if entry {
                        entries.push((modified, meta.len(), path));
                    } else if now.duration_since(modified).is_ok_and(|age| age > TEMPORARY_LIFE) {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        }
        let mut total: u64 = entries.iter().map(|entry| entry.1).sum();
        if total <= bound {
            return;
        }
        entries.sort();
        for (_, length, path) in entries {
            if total <= bound / 10 * 8 {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= length;
            }
        }
    }
}
