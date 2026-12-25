use std::path::Path;

pub fn same_file_on_disk(a: &Path, b: &Path) -> bool {
    if let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) {
        return same_existing(a, b, &ma, &mb);
    }
    if a.symlink_metadata().is_ok() && b.symlink_metadata().is_ok() {
        return false;
    }
    a == b
        || (cfg!(any(windows, target_os = "macos"))
            && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
}

#[cfg(unix)]
fn same_existing(_a: &Path, _b: &Path, ma: &std::fs::Metadata, mb: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    ma.dev() == mb.dev() && ma.ino() == mb.ino()
}

#[cfg(windows)]
fn same_existing(a: &Path, b: &Path, _ma: &std::fs::Metadata, _mb: &std::fs::Metadata) -> bool {
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(ca), Ok(cb)) if ca == cb)
}

#[cfg(test)]
mod tests {
    #[test]
    fn same_file_on_disk_follows_the_inode_when_both_exist_and_the_platform_when_one_is_missing() {
        let dir = crate::test_ref::scratch("same-file");
        let a = dir.join("Fab.pdf");
        std::fs::write(&a, "A").unwrap();
        let other = dir.join("other.pdf");
        std::fs::write(&other, "B").unwrap();
        #[cfg(unix)]
        {
            let linked = dir.join("copy.pdf");
            std::fs::hard_link(&a, &linked).unwrap();
            assert!(super::same_file_on_disk(&a, &linked));
            let link = dir.join("link.pdf");
            std::os::unix::fs::symlink(&a, &link).unwrap();
            assert!(super::same_file_on_disk(&a, &link));
            assert!(!super::same_file_on_disk(&a, &other));
        }
        #[cfg(windows)]
        {
            assert!(super::same_file_on_disk(&a, &a));
            assert!(!super::same_file_on_disk(&a, &other));
        }
        let missing = dir.join("nope.pdf");
        assert!(super::same_file_on_disk(&missing, &missing.clone()));
        assert!(!super::same_file_on_disk(&a, &missing));
        #[cfg(any(windows, target_os = "macos"))]
        assert!(super::same_file_on_disk(&missing, &dir.join("NOPE.pdf")));
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(!super::same_file_on_disk(&missing, &dir.join("NOPE.pdf")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
