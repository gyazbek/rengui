use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    ops::Range,
    path::Path,
};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{FileId, Source, valid_name};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use unix::{FileId, Source, valid_name};

fn name_key(name: &str) -> String {
    if cfg!(target_os = "linux") {
        name.to_owned()
    } else {
        name.to_uppercase()
    }
}

#[derive(Default)]
pub struct Folder {
    pub files: Vec<File>,
    occupied: HashSet<String>,
}

pub struct File {
    pub name: String,
    pub checked: bool,
    pub matches: Vec<Range<usize>>,
    pub target: Option<String>,
    pub issue: Option<&'static str>,
}

pub fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

impl Folder {
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut folder = Self::default();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "Non-Unicode filename in folder")
            })?;
            folder.occupied.insert(name_key(&name));
            if entry.file_type()?.is_file() {
                folder.files.push(File {
                    name,
                    checked: true,
                    matches: Vec::new(),
                    target: None,
                    issue: None,
                });
            }
        }
        folder.files.sort_by_cached_key(|f| f.name.to_uppercase());
        Ok(folder)
    }

    pub fn preview(&mut self, find: &str, replacement: &str) -> Result<(), regex::Error> {
        for file in &mut self.files {
            file.matches.clear();
            file.target = None;
            file.issue = None;
        }
        if find.is_empty() {
            return Ok(());
        }
        let pattern = find
            .split('*')
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(".*");
        let pattern = Regex::new(&pattern)?;
        let mut targets = HashMap::new();
        for (i, file) in self.files.iter_mut().enumerate() {
            if !file.checked {
                continue;
            }
            let base = stem(&file.name);
            let mut new = String::new();
            let mut last = 0;
            for m in pattern.find_iter(base).filter(|m| !m.is_empty()) {
                new.push_str(&base[last..m.start()]);
                new.push_str(replacement);
                file.matches.push(m.range());
                last = m.end();
            }
            if file.matches.is_empty() {
                continue;
            }
            new.push_str(&base[last..]);
            let empty = new.is_empty();
            new.push_str(&file.name[base.len()..]);
            if new == file.name {
                file.matches.clear();
                continue;
            }
            let key = name_key(&new);
            file.issue = if empty {
                Some("Empty name")
            } else if !valid_name(&new) {
                Some("Invalid filename")
            } else if self.occupied.contains(&key) && key != name_key(&file.name) {
                Some("Already exists")
            } else {
                None
            };
            file.target = Some(new);
            targets.entry(key).or_insert_with(Vec::new).push(i);
        }
        for group in targets.values().filter(|group| group.len() > 1) {
            for &i in group {
                self.files[i].issue = Some("Duplicate target");
            }
        }
        Ok(())
    }

    pub fn changes(&self) -> Vec<Change> {
        self.files
            .iter()
            .filter_map(|file| {
                let target = file.target.as_ref()?;
                Some(Change {
                    from: file.name.clone(),
                    to: target.clone(),
                    identity: None,
                })
            })
            .collect()
    }
}

pub struct Change {
    pub from: String,
    pub to: String,
    identity: Option<FileId>,
}

impl Change {
    pub fn reverse(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
            identity: self.identity,
        }
    }

    fn open_source(&mut self, folder: &Path) -> io::Result<Source> {
        let source = Source::open(&folder.join(&self.from))?;
        if self.identity.is_some_and(|id| id != source.id) {
            return Err(io::Error::other("Cannot undo: the file has been replaced"));
        }
        self.identity = Some(source.id);
        Ok(source)
    }
}

pub fn apply(folder: &Path, changes: &mut [Change]) -> Result<(), (usize, String)> {
    let folder = folder.canonicalize().map_err(|e| (0, e.to_string()))?;
    let mut sources = Vec::with_capacity(changes.len());
    for change in changes.iter_mut() {
        let Change { from, to, .. } = &*change;
        if !valid_name(from) || !valid_name(to) {
            return Err((0, format!("Invalid filename: {from} -> {to}")));
        }
        if name_key(from) != name_key(to) {
            match fs::symlink_metadata(folder.join(to)) {
                Ok(_) => return Err((0, format!("{to} already exists"))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err((0, format!("{to}: {e}"))),
            }
        }
        sources.push(
            change
                .open_source(&folder)
                .map_err(|e| (0, format!("{}: {e}", change.from)))?,
        );
    }
    for (i, (source, change)) in sources.into_iter().zip(changes).enumerate() {
        source
            .rename(&folder.join(&change.to))
            .map_err(|e| (i, format!("{} -> {}: {e}", change.from, change.to)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_matches_variable_segments_but_never_the_extension() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "song 1 - recorded time 12-22 by phil.wav",
            "song 2 - recorded time 12-28 by jennis.wav",
        ] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        let mut folder = Folder::read(dir.path()).unwrap();
        folder.preview(" by *", "").unwrap();
        assert_eq!(
            folder.files[0].target.as_deref(),
            Some("song 1 - recorded time 12-22.wav")
        );
        assert_eq!(
            folder.files[1].target.as_deref(),
            Some("song 2 - recorded time 12-28.wav")
        );
        folder.preview(" - recorded time * by *", "").unwrap();
        assert_eq!(folder.files[0].target.as_deref(), Some("song 1.wav"));
        assert_eq!(folder.files[1].target.as_deref(), Some("song 2.wav"));
        folder.preview("wav", "mp3").unwrap();
        assert!(folder.changes().is_empty());
    }

    #[test]
    fn preview_flags_conflicts_and_respects_exclusions() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["song by A.wav", "song by B.wav"] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        fs::create_dir(dir.path().join("song old.wav")).unwrap();
        let mut folder = Folder::read(dir.path()).unwrap();
        assert_eq!(folder.files.len(), 2);
        folder.preview(" by *", "").unwrap();
        assert!(folder.files.iter().all(|f| f.issue.is_some()));
        folder.files[1].checked = false;
        folder.preview(" by *", "").unwrap();
        assert!(folder.files[0].issue.is_none());
        assert_eq!(folder.changes().len(), 1);
        for replacement in ["song old", "", "../other"] {
            folder.preview("*", replacement).unwrap();
            assert!(folder.files[0].issue.is_some(), "{replacement:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_blocks_device_names_separators_and_case_collisions() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("song.wav"), "").unwrap();
        fs::create_dir(dir.path().join("SONG OLD.wav")).unwrap();
        let mut folder = Folder::read(dir.path()).unwrap();
        for replacement in ["song old", "NUL", "..\\other", "bad:name"] {
            folder.preview("*", replacement).unwrap();
            assert!(folder.files[0].issue.is_some(), "{replacement:?}");
        }
    }

    #[test]
    fn move_refuses_a_target_created_after_preflight() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("original");
        let to = dir.path().join("target");
        fs::write(&from, "first").unwrap();
        let source = Source::open(&from).unwrap();
        fs::write(&to, "second").unwrap();
        assert!(source.rename(&to).is_err());
        assert_eq!(fs::read(&from).unwrap(), b"first");
        assert_eq!(fs::read(&to).unwrap(), b"second");
    }

    #[cfg(unix)]
    #[test]
    fn unix_timestamp_rename_keeps_the_extension_and_is_reversible() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let original = "Nightfall - recorded 12:22.wav";
        fs::write(path.join(original), "audio").unwrap();
        let mut folder = Folder::read(path).unwrap();
        folder.preview(" - recorded *", "").unwrap();
        assert!(folder.files[0].issue.is_none());
        let mut changes = folder.changes();
        apply(path, &mut changes).unwrap();
        assert_eq!(fs::read(path.join("Nightfall.wav")).unwrap(), b"audio");
        apply(path, &mut [changes.pop().unwrap().reverse()]).unwrap();
        assert_eq!(fs::read(path.join(original)).unwrap(), b"audio");
    }

    #[test]
    fn preflight_catches_late_collision_before_any_files_move() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a_old", "b_old"] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        let mut folder = Folder::read(dir.path()).unwrap();
        folder.preview("_old", "").unwrap();
        fs::write(dir.path().join("b"), "keep").unwrap();
        assert_eq!(apply(dir.path(), &mut folder.changes()).unwrap_err().0, 0);
        assert!(dir.path().join("a_old").exists());
        assert_eq!(fs::read_to_string(dir.path().join("b")).unwrap(), "keep");
    }

    #[test]
    fn undo_rejects_replacement_before_moving_any_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        for name in ["a_old.wav", "b_old.wav"] {
            fs::write(path.join(name), "original").unwrap();
        }
        let mut folder = Folder::read(path).unwrap();
        folder.preview("_old", "").unwrap();
        let mut changes = folder.changes();
        apply(path, &mut changes).unwrap();
        let mut undo: Vec<_> = changes.into_iter().map(Change::reverse).collect();
        fs::rename(path.join("b.wav"), path.join("moved.wav")).unwrap();
        fs::write(path.join("b.wav"), "replacement").unwrap();

        let (done, message) = apply(path, &mut undo).unwrap_err();
        assert_eq!(done, 0);
        assert!(message.contains("replaced"), "{message}");
        assert!(path.join("a.wav").exists());
        assert_eq!(
            fs::read_to_string(path.join("b.wav")).unwrap(),
            "replacement"
        );
    }
}
