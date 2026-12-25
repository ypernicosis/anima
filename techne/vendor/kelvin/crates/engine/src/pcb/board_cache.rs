use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

use super::board::Board;

struct Entry {
    length: u64,
    modified: Option<SystemTime>,
    board: Board,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<PathBuf, Entry>,
    take: bool,
}

#[derive(Clone, Default)]
pub struct BoardCache(Arc<Mutex<Cache>>);

impl std::fmt::Debug for BoardCache {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("BoardCache")
    }
}

impl PartialEq for BoardCache {
    fn eq(&self, other: &BoardCache) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl BoardCache {
    fn lock(&self) -> MutexGuard<'_, Cache> {
        self.0.lock().expect("no thread panics while it holds the board cache")
    }

    pub fn forget_all(&self) {
        self.lock().entries.clear();
    }

    pub fn keep_a_copy(&self, keep: bool) {
        self.lock().take = !keep;
    }
}

pub fn parse_cached<E>(cache: Option<&BoardCache>, path: &Path, parse: impl FnOnce() -> Result<(Board, bool), E>) -> Result<Board, E> {
    let key = cache.and_then(|cache| {
        let meta = std::fs::metadata(path).ok()?;
        Some((cache, std::path::absolute(path).ok()?, meta.len(), Some(meta.modified().ok()?)))
    });
    let Some((cache, absolute, length, modified)) = key else { return parse().map(|(board, _)| board) };
    {
        let mut cache = cache.lock();
        let unchanged = cache.entries.get(&absolute).is_some_and(|entry| entry.length == length && entry.modified == modified);
        if unchanged {
            if cache.take {
                return Ok(cache.entries.remove(&absolute).expect("the entry that was just found").board);
            }
            return Ok(cache.entries[&absolute].board.clone());
        }
        cache.entries.remove(&absolute);
    }
    let (board, same_for_every_reader) = parse()?;
    let mut cache = cache.lock();
    if same_for_every_reader && !cache.take {
        cache.entries.insert(absolute, Entry { length, modified, board: board.clone() });
    }
    Ok(board)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::pcb::{parse_board, write_board};

    fn parse_file(cache: Option<&BoardCache>, path: &Path, calls: &Cell<u32>) -> Result<Board, String> {
        parse_cached(cache, path, || {
            calls.set(calls.get() + 1);
            std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| parse_board(&text).map(|board| (board, true)).map_err(|e| e.to_string()))
        })
    }

    #[test]
    fn a_job_that_changes_its_board_does_not_change_the_next_jobs_board() {
        let dir = crate::test_ref::scratch("board-cache");
        let path = dir.join("cached.kicad_pcb");
        std::fs::write(&path, write_board(&Board::default())).unwrap();
        let calls = Cell::new(0);
        let cache = BoardCache::default();
        let pristine = write_board(&parse_file(Some(&cache), &path, &calls).unwrap());
        let mut first = parse_file(Some(&cache), &path, &calls).unwrap();
        first.current_variant = "changed".to_string();
        first.design.max_error = 7;
        first.nets.push("leaked".to_string());
        first.footprints.push(Default::default());
        first.zones.clear();
        first.tracks.clear();
        let second = parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(write_board(&second), pristine);
        assert_ne!(write_board(&first), pristine);
        cache.forget_all();
        parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 2);
        std::fs::write(&path, format!("{}\n", write_board(&Board::default()))).unwrap();
        parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 3);
        cache.keep_a_copy(false);
        parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 3);
        parse_file(Some(&cache), &path, &calls).unwrap();
        parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 5);
        parse_file(None, &path, &calls).unwrap();
        parse_file(None, &path, &calls).unwrap();
        assert_eq!(calls.get(), 7);
        let cache = BoardCache::default();
        let lossy = || parse_cached(Some(&cache), &path, || parse_board(&write_board(&Board::default())).map(|board| (board, false)).map_err(|e| e.to_string()));
        lossy().unwrap();
        parse_file(Some(&cache), &path, &calls).unwrap();
        assert_eq!(calls.get(), 8, "a board read with replaced bytes is not shared");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
