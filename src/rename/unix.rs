use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(['/', '\0'])
        && if cfg!(target_os = "macos") {
            name.encode_utf16().count() <= 255
        } else {
            name.len() <= 255
        }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct FileId {
    device: u64,
    inode: u64,
    created: Option<SystemTime>,
}

impl FileId {
    fn read(path: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() {
            return Err(io::Error::other("Not a regular file"));
        }
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            // Birth time distinguishes reused inodes where the filesystem exposes it.
            created: metadata.created().ok(),
        })
    }
}

pub(super) struct Source {
    path: PathBuf,
    pub(super) id: FileId,
}

impl Source {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            id: FileId::read(path)?,
        })
    }

    pub(super) fn rename(self, target: &Path) -> io::Result<()> {
        // Unix renames use paths, not handles. Recheck just before the syscall;
        // never fall back to a potentially overwriting rename.
        if FileId::read(&self.path)? != self.id {
            return Err(io::Error::other("The source file has been replaced"));
        }
        renameat_with(CWD, &self.path, CWD, target, RenameFlags::NOREPLACE)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_symlinks_and_changed_sources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recorded 12:22.wav");
        let target = dir.path().join("new.wav");
        fs::write(&path, "original").unwrap();
        let source = Source::open(&path).unwrap();
        let moved = dir.path().join("moved");
        fs::rename(&path, &moved).unwrap();
        fs::write(&path, "replacement").unwrap();
        assert!(source.rename(&target).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&moved, &path).unwrap();
        assert!(Source::open(&path).is_err());
        assert!(!target.exists());
        assert!(path.is_symlink());
    }
}
