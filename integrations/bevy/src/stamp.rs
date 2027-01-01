//! How a file looks from outside, so that nobody has to read it to know whether it is still the same.
use std::{fs::File, path::Path, time::SystemTime};

/// When a file was written, how long it is, and which one it is. Nothing if it is not there.
///
/// Copies often keep their dates. So a link can come to lead to another version whose files are exactly as old and as long. The
/// system still knows that they are others: it has a number for every file. That of a file that is gone can go to the next one, so
/// the time at which it was made counts as well.
///
/// It does not show if somebody writes over a file and gives it its old date again. Only reading all of them every time would tell.
pub(crate) type Stamp = Option<(SystemTime, u64, Which)>;

/// The file that this path leads to at this moment.
#[cfg(unix)]
pub(crate) fn at(path: &Path) -> Stamp {
    stamp(std::fs::metadata(path).ok()?)
}
/// The file that has been opened, wherever its path leads to by now.
#[cfg(unix)]
pub(crate) fn of(file: &File) -> Stamp {
    stamp(file.metadata().ok()?)
}
#[cfg(unix)]
type Which = (Option<SystemTime>, u64, u64);
#[cfg(unix)]
fn stamp(m: std::fs::Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    Some((m.modified().ok()?, m.len(), (m.created().ok(), m.dev(), m.ino())))
}

/// The file that this path leads to at this moment.
#[cfg(windows)]
pub(crate) fn at(path: &Path) -> Stamp {
    use std::os::windows::fs::OpenOptionsExt;
    // Only to ask about it, so this does not read, and works whatever somebody else does with the file. The flag is for folders
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    of(&File::options().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path).ok()?)
}
/// The file that has been opened, wherever its path leads to by now. So everything in here comes from the open file. If a part of it
/// came from the path, it could be about another file.
#[cfg(windows)]
pub(crate) fn of(file: &File) -> Stamp {
    let m = file.metadata().ok()?;
    Some((m.modified().ok()?, m.len(), (m.created().ok(), windows::number(file).ok_or_else(|| windows::place(file)))))
}
/// The volume and the number of the file on it. Where files have no numbers, the place where this one is.
#[cfg(windows)]
type Which = (Option<SystemTime>, Result<(u64, [u8; 16]), Option<Vec<u16>>>);

/// What Rust does not tell about an open file.
#[cfg(windows)]
mod windows {
    use std::fs::File;
    use std::os::windows::io::{AsRawHandle, RawHandle};

    /// `FILE_ID_INFO` in winbase.h.
    #[repr(C)]
    struct FileIdInfo {
        volume: u64,
        file: [u8; 16],
    }
    const FILE_ID_INFO: i32 = 18;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(file: RawHandle, what: i32, to: *mut FileIdInfo, size: u32) -> i32;
        fn GetFinalPathNameByHandleW(file: RawHandle, to: *mut u16, size: u32, how: u32) -> u32;
    }
    /// NTFS and ReFS have such numbers. FAT has none, and then it is zero, or there is an answer that is no number: all ones.
    pub(super) fn number(file: &File) -> Option<(u64, [u8; 16])> {
        let mut info = FileIdInfo { volume: 0, file: [0; 16] };
        let size = size_of::<FileIdInfo>() as u32;
        // SAFETY: the file is open for as long as this takes, and the size is that of what the answer goes into.
        let is_known =
            unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FILE_ID_INFO, &mut info, size) } != 0;
        (is_known && ![[0; 16], [0xff; 16]].contains(&info.file)).then_some((info.volume, info.file))
    }
    /// The path of the open file, with every link followed.
    pub(super) fn place(file: &File) -> Option<Vec<u16>> {
        let mut path = vec![0; 300];
        loop {
            // SAFETY: as above.
            let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, 0) };
            match n as usize {
                0 => return None,
                n if n < path.len() => {
                    path.truncate(n);
                    return Some(path);
                }
                // it says how much room it needs
                n => path.resize(n + 1, 0),
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        /// Two files that are open at the same time, and the first one once more. Both ways tell who is who.
        #[test]
        fn an_open_file_says_which_one_it_is() {
            let folder = std::env::temp_dir().join(format!("juke-stamp-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let open = |name: &str| {
                std::fs::write(folder.join(name), name).unwrap();
                File::open(folder.join(name)).unwrap()
            };
            let (one, two) = (open("one"), open("two"));
            let again = File::open(folder.join("one")).unwrap();
            assert!(number(&one).is_some() && number(&one) == number(&again) && number(&one) != number(&two));
            assert!(place(&one).is_some() && place(&one) == place(&again) && place(&one) != place(&two));
            // it has the same number wherever it is, and nobody else gets that while it is there
            std::fs::rename(folder.join("one"), folder.join("three")).unwrap();
            let three = File::open(folder.join("three")).unwrap();
            assert!(number(&three) == number(&one) && number(&open("one")) != number(&three));
            drop((one, two, again, three));
            std::fs::remove_dir_all(&folder).unwrap()
        }
    }
}
