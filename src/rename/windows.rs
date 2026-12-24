use std::{
    fs, io,
    mem::{offset_of, size_of},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo, FileRenameInfo, GetFileInformationByHandleEx,
    SetFileInformationByHandle,
};

pub(super) fn valid_name(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name.encode_utf16().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return false;
    }
    let device = name.split('.').next().unwrap().trim_end().to_uppercase();
    !matches!(
        device.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|prefix| {
        device
            .strip_prefix(prefix)
            .is_some_and(|n| n.chars().count() == 1 && "123456789\u{b9}\u{b2}\u{b3}".contains(n))
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct FileId {
    volume: u64,
    id: [u8; 16],
}

pub(super) struct Source {
    file: fs::File,
    pub(super) id: FileId,
}

impl Source {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        // Keep the same handle from preflight to rename, denying delete sharing.
        let file = fs::OpenOptions::new()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("Not a regular file"));
        }
        let mut info = FILE_ID_INFO::default();
        // The output buffer is the exact Win32 structure for FileIdInfo.
        if unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&raw mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let id = FileId {
            volume: info.VolumeSerialNumber,
            id: info.FileId.Identifier,
        };
        Ok(Self { file, id })
    }

    pub(super) fn rename(self, target: &Path) -> io::Result<()> {
        let name: Vec<_> = target.as_os_str().encode_wide().collect();
        let bytes = size_of_val(name.as_slice());
        let offset = offset_of!(FILE_RENAME_INFO, FileName);
        let size = size_of::<FILE_RENAME_INFO>() + bytes;
        // FILE_RENAME_INFO ends in a variable-length UTF-16 array. Use pointer-aligned
        // zeroed storage so RootDirectory is null and ReplaceIfExists stays false.
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        let ok = unsafe {
            (*info).FileNameLength = bytes as u32;
            let dest = buffer.as_mut_ptr().byte_add(offset).cast::<u16>();
            dest.copy_from_nonoverlapping(name.as_ptr(), name.len());
            SetFileInformationByHandle(
                self.file.as_raw_handle(),
                FileRenameInfo,
                info.cast(),
                size as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
