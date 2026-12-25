use std::fs;
use std::path::Path;

use super::run;
use crate::jobs::{ExportPcbIpc2581, Job};
use crate::test_ref::reference;

#[cfg(windows)]
fn block_the_replacement(_: &Path, target: &Path) -> Box<dyn std::any::Any> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE_BUT_NOT_DELETE: u32 = 0x1 | 0x2;
    Box::new(fs::OpenOptions::new().read(true).share_mode(SHARE_READ_AND_WRITE_BUT_NOT_DELETE).open(target).unwrap())
}

#[cfg(unix)]
fn block_the_replacement(directory: &Path, _: &Path) -> Box<dyn std::any::Any> {
    use std::os::unix::fs::PermissionsExt;
    struct Writable(std::path::PathBuf);
    impl Drop for Writable {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }
    fs::set_permissions(directory, fs::Permissions::from_mode(0o555)).unwrap();
    Box::new(Writable(directory.to_path_buf()))
}

#[test]
fn an_ipc2581_export_that_cannot_replace_its_file_keeps_the_old_file_and_says_why() {
    let scratch = crate::test_ref::scratch("ipc2581-replace");
    let board = scratch.join("board.kicad_pcb");
    fs::copy(reference("kicad/demos/pic_programmer/pic_programmer.kicad_pcb"), &board).unwrap();
    for compress in [false, true] {
        let directory = scratch.join(if compress { "zip" } else { "xml" });
        fs::create_dir_all(&directory).unwrap();
        let target = directory.join(if compress { "fab.zip" } else { "fab.xml" });
        fs::write(&target, "the last good file").unwrap();
        let mut job = ExportPcbIpc2581::default();
        job.filename = board.to_string_lossy().into_owned();
        job.base.output_path = target.to_string_lossy().into_owned();
        job.compress = compress;
        let blocked = block_the_replacement(&directory, &target);
        let outcome = run(&Job::ExportPcbIpc2581(job.clone())).expect("the job runs here");
        drop(blocked);
        let said: Vec<&str> = outcome.reporter.messages.iter().map(|(_, text)| text.as_str()).collect();
        assert_ne!(outcome.code, super::OK, "compress {compress}: {said:?}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "the last good file", "compress {compress}");
        assert!(said.iter().any(|text| text.starts_with("Error generating IPC-2581 file") && text.contains("os error")), "compress {compress}: {said:?}");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1, "compress {compress}: no temporary file stays");
        assert_eq!(run(&Job::ExportPcbIpc2581(job)).expect("the job runs here").code, super::OK, "compress {compress}");
        assert_ne!(fs::read(&target).unwrap(), b"the last good file", "compress {compress}: a good export replaces it");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1, "compress {compress}: no temporary file stays");
    }
    let _ = fs::remove_dir_all(&scratch);
}

#[test]
fn an_output_path_that_ends_in_a_separator_is_a_folder_that_is_created_like_kicads_wxfilename_get_path() {
    let scratch = crate::test_ref::scratch("issue20-output-folder");
    let nested = format!("{}/a/b/", scratch.display());
    assert!(super::ensure_path_exists(Path::new(&nested), true));
    assert!(scratch.join("a").join("b").is_dir(), "issue #20: fp export svg -o a/b/ must create a/b");
    let file = scratch.join("c").join("x.svg");
    assert!(super::ensure_path_exists(&file, true));
    assert!(scratch.join("c").is_dir() && !file.exists(), "a path to a file creates its folder only");
}
