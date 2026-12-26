use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::Path,
};

pub(super) const LOCK_FILE: &str = "game-library.lock";

#[derive(Debug)]
pub(super) enum LockError {
    Busy(String),
    Io(String),
}

impl LockError {
    pub(super) fn message(self) -> String {
        match self {
            Self::Busy(message) | Self::Io(message) => message,
        }
    }
}

// The JSON files are atomically replaced. Locking one of them would protect
// yesterday's file after the first rename. Never delete this separate file:
// the OS releases the lock when the final handle closes, including on a crash.
#[derive(Debug)]
pub(super) struct WriterLock {
    _file: File,
}

impl WriterLock {
    pub(super) fn acquire(directory: &Path) -> Result<Self, LockError> {
        fs::create_dir_all(directory).map_err(|error| {
            LockError::Io(format!(
                "创建游戏库目录 {} 失败: {error}",
                directory.display()
            ))
        })?;
        let path = directory.join(LOCK_FILE);
        let file = open_file(&path, true).map_err(|error| {
            LockError::Io(format!("打开游戏库锁文件 {} 失败: {error}", path.display()))
        })?;
        match file.try_lock() {
            Ok(()) => Ok(Self { _file: file }),
            Err(TryLockError::WouldBlock) => Err(LockError::Busy(format!(
                "游戏库 {} 正由另一个实例使用。请关闭该实例后重新读取。",
                directory.display()
            ))),
            Err(TryLockError::Error(error)) => Err(LockError::Io(format!(
                "锁定游戏库 {} 失败: {error}",
                directory.display()
            ))),
        }
    }

    // During the first startup the directory can have a live writer but no
    // JSON yet. An unlocked, leftover file alone is not an existing library.
    pub(super) fn in_use(directory: &Path) -> bool {
        let path = directory.join(LOCK_FILE);
        match open_file(&path, false) {
            Ok(file) => file.try_lock().is_err(),
            Err(error) => !matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ),
        }
    }
}

fn open_file(path: &Path, create: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create(create)
        .truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        // Do not allow a second process to unlink or replace the lock path.
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    options.open(path)
}
