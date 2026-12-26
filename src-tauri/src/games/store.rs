mod writer_lock;

use super::heartbeat;
use super::model::{
    new_id, unix_ms, Game, LibrarySnapshot, PersistedLibrary, PlaySession, PlaySessionKind,
    LIBRARY_VERSION, MAX_LIBRARY_JSON_BYTES, SNAPSHOT_VERSION,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use writer_lock::{LockError, WriterLock, LOCK_FILE};

const LIBRARY_FILE: &str = "game-library.json";
const BACKUP_FILE: &str = "game-library.json.bak";
pub(super) const RESERVED_FILES: &[&str] = &[
    LIBRARY_FILE,
    BACKUP_FILE,
    LOCK_FILE,
    heartbeat::FILE_NAME,
    "translation-cache.zh-CN.json",
];

#[derive(Debug)]
enum Access {
    Writable,
    ReadOnly(String),
    Unavailable { error: String, first_start: bool },
}

#[derive(Debug)]
pub(crate) struct GameStore {
    pub(crate) data_dir: PathBuf,
    pub(crate) managed_art_dir: PathBuf,
    store_path: PathBuf,
    backup_path: PathBuf,
    access: Access,
    _writer_lock: Option<WriterLock>,
    pub(crate) library: PersistedLibrary,
}

impl GameStore {
    pub(crate) fn open_candidates(candidates: Vec<PathBuf>) -> Result<Self, String> {
        // Prefer an existing library over creating a fresh one. The first app
        // may still be between locking the directory and writing its first JSON.
        let selected = candidates
            .iter()
            .position(|dir| Self::has_library(dir) || WriterLock::in_use(dir));
        let mut failures = Vec::new();
        for (index, directory) in candidates.into_iter().enumerate() {
            if selected.is_some_and(|preferred| preferred != index) {
                continue;
            }
            let result = match WriterLock::acquire(&directory) {
                Ok(lock) => Self::open_locked(directory.clone(), lock),
                Err(LockError::Busy(error)) => {
                    let first_start = !Self::has_library(&directory);
                    return Ok(Self::unavailable(directory, error, first_start));
                }
                Err(LockError::Io(error)) => Err(error),
            };
            match result {
                Ok(store) => return Ok(store),
                Err(error) if selected.is_some() || Self::has_library(&directory) => {
                    return Ok(Self::unavailable(directory, error, false));
                }
                Err(error) => failures.push(error),
            }
        }
        Err(format!("没有可写的游戏数据目录: {}", failures.join("；")))
    }

    // Access errors must not make an existing library look like a first run.
    fn has_library(data_dir: &Path) -> bool {
        [LIBRARY_FILE, BACKUP_FILE, heartbeat::FILE_NAME]
            .iter()
            .any(|name| {
                !matches!(fs::symlink_metadata(data_dir.join(name)), Err(error)
                if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory))
            })
    }

    fn unavailable(data_dir: PathBuf, error: String, first_start: bool) -> Self {
        Self {
            managed_art_dir: data_dir.join("game-art"),
            store_path: data_dir.join(LIBRARY_FILE),
            backup_path: data_dir.join(BACKUP_FILE),
            data_dir,
            access: Access::Unavailable { error, first_start },
            _writer_lock: None,
            library: PersistedLibrary::default(),
        }
    }

    pub(crate) fn open(data_dir: PathBuf) -> Result<Self, String> {
        let lock = WriterLock::acquire(&data_dir).map_err(LockError::message)?;
        Self::open_locked(data_dir, lock)
    }

    fn open_locked(data_dir: PathBuf, lock: WriterLock) -> Result<Self, String> {
        let store_path = data_dir.join(LIBRARY_FILE);
        let backup_path = data_dir.join(BACKUP_FILE);
        let (mut library, rebuild, damaged) = match load_library(&store_path)? {
            Loaded::Library(library) => (library, false, None),
            primary => {
                match load_library(&backup_path)? {
                    Loaded::Library(library) => {
                        let damaged = match primary {
                            Loaded::Corrupt { bytes, .. } => Some(bytes),
                            _ => None,
                        };
                        (library, true, damaged)
                    }
                    Loaded::Missing if matches!(primary, Loaded::Missing) => {
                        if Self::has_library(&data_dir) {
                            return Err("仅找到游戏心跳记录，请先检查并恢复游戏库主文件和备份。已保留原文件。".to_string());
                        }
                        (PersistedLibrary::default(), true, None)
                    }
                    backup => {
                        return Err(format!(
                            "游戏库无法读取，已保留原文件。主库{}，备份{}",
                            primary.problem(),
                            backup.problem()
                        ));
                    }
                }
            }
        };

        let managed_art_dir = data_dir.join("game-art");
        let mut access = if library.version != LIBRARY_VERSION {
            Access::ReadOnly(format!(
                "游戏库版本 {} 高于当前支持的版本 {}，已只读打开。请升级应用后再修改。",
                library.version, LIBRARY_VERSION
            ))
        } else if let Err(reason) = check_backup_rotation(&backup_path) {
            Access::ReadOnly(reason)
        } else {
            crate::ensure_writable_webview_dir(&data_dir)?;
            crate::ensure_writable_webview_dir(&managed_art_dir)?;
            Access::Writable
        };
        // Merge only unfinished sessions, before a single recovery commit. A
        // broken or future sidecar must not be replaced or silently discarded.
        if library.version == LIBRARY_VERSION {
            if let Err(error) = heartbeat::merge(&data_dir, &mut library) {
                access =
                    Access::ReadOnly(format!("{error}。游戏库只读，请检查心跳文件后重启应用。"));
            }
        }
        let recovered = recover_interrupted_sessions(&mut library, unix_ms());
        apply_aggregates(&mut library);

        let mut store = Self {
            data_dir,
            managed_art_dir,
            store_path,
            backup_path,
            access,
            _writer_lock: Some(lock),
            library,
        };
        if rebuild && matches!(store.access, Access::Writable) {
            // Never rotate an unreadable primary over the only good backup.
            // Preserve the damaged bytes before atomically replacing the primary.
            if let Some(bytes) = damaged {
                let path = store.store_path.with_extension(new_id("corrupt"));
                write_bytes(&path, &bytes)?;
                eprintln!(
                    "[YuaToolkit] 正在从备份恢复游戏库，损坏原件保留在 {}",
                    path.display()
                );
            }
            store.write_library(false)?;
        } else if recovered && matches!(store.access, Access::Writable) {
            store.save()?;
        } else if matches!(store.access, Access::Writable) {
            // The previous process may have stopped after a successful JSON
            // commit but before deleting the now-obsolete sidecar.
            store.cleanup_heartbeats();
        }
        Ok(store)
    }

    pub(crate) fn ensure_writable(&self) -> Result<(), String> {
        match &self.access {
            Access::Writable => check_version(self.library.version),
            Access::ReadOnly(error) | Access::Unavailable { error, .. } => Err(error.clone()),
        }
    }

    pub(crate) fn save(&mut self) -> Result<(), String> {
        self.write_library(true)
    }

    fn write_library(&mut self, rotate: bool) -> Result<(), String> {
        self.ensure_writable()?;
        apply_aggregates(&mut self.library);
        validate_library(&self.library)?;
        let bytes = encode_library(&self.library)?;
        if rotate {
            let previous = read_bytes(&self.store_path)?
                .ok_or_else(|| "原游戏库已移除，拒绝覆盖，请重新打开应用".to_string())?;
            // Even a supported handle must not downgrade a file replaced by a newer app.
            let header: VersionHeader = serde_json::from_slice(&previous)
                .map_err(|error| format!("原游戏库版本无法验证，拒绝覆盖: {error}"))?;
            check_version(header.version)?;
            check_backup_rotation(&self.backup_path)?;
            write_bytes(&self.backup_path, &previous)?;
        }
        write_bytes(&self.store_path, &bytes)?;
        self.cleanup_heartbeats();
        Ok(())
    }

    pub(crate) fn heartbeat_session(&mut self, session_id: &str, now: u64) -> Result<(), String> {
        self.ensure_writable()?;
        heartbeat::record(&self.data_dir, &mut self.library, session_id, now)
    }

    fn cleanup_heartbeats(&self) {
        // Cleanup happens after the commit. Returning Err would roll memory
        // back while leaving the newly committed library on disk.
        if let Err(error) = heartbeat::prune(&self.data_dir, &self.library) {
            eprintln!("[YuaToolkit] 游戏库已保存，清理心跳记录失败: {error}");
        }
    }

    pub(crate) fn snapshot(&mut self) -> Result<LibrarySnapshot, String> {
        if let Access::Unavailable { error, first_start } = &self.access {
            if !first_start && !Self::has_library(&self.data_dir) {
                return Err(error.clone());
            }
            *self = Self::open(self.data_dir.clone())?;
        }
        apply_aggregates(&mut self.library);
        let mut snapshot =
            snapshot_from_library(&self.library, &self.data_dir, &self.library.sessions);
        if let Access::ReadOnly(reason) = &self.access {
            snapshot.read_only_reason = Some(reason.clone());
        }
        Ok(snapshot)
    }

    pub(crate) fn find_game(&self, id: &str) -> Option<&Game> {
        self.library.games.iter().find(|game| game.id == id)
    }

    pub(crate) fn transaction<T>(
        &mut self,
        change: impl FnOnce(&mut PersistedLibrary) -> Result<T, String>,
    ) -> Result<T, String> {
        self.ensure_writable()?;
        let previous = self.library.clone();
        match change(&mut self.library).and_then(|result| self.save().map(|()| result)) {
            Ok(result) => Ok(result),
            Err(error) => {
                self.library = previous;
                Err(error)
            }
        }
    }

    pub(crate) fn find_game_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.library.games.iter_mut().find(|game| game.id == id)
    }

    pub(crate) fn find_session(&self, id: &str) -> Option<&PlaySession> {
        self.library
            .sessions
            .iter()
            .find(|session| session.id == id)
    }
}

pub(crate) fn snapshot_from_library(
    library: &PersistedLibrary,
    data_dir: &Path,
    sessions: &[PlaySession],
) -> LibrarySnapshot {
    let active_game_ids = sessions
        .iter()
        .filter(|session| session.kind == PlaySessionKind::Tracked && session.ended_at.is_none())
        .map(|session| session.game_id.clone())
        .collect();
    LibrarySnapshot {
        version: SNAPSHOT_VERSION,
        revision: 0,
        game_revisions: BTreeMap::new(),
        read_only_reason: None,
        games: library.games.clone(),
        sessions: library.sessions.clone(),
        active_game_ids,
        data_dir: data_dir.to_string_lossy().into_owned(),
    }
}

fn check_version(version: u32) -> Result<(), String> {
    if version != LIBRARY_VERSION {
        return Err(format!(
            "不支持的游戏库版本 {version}，当前版本为 {LIBRARY_VERSION}，拒绝覆盖原文件"
        ));
    }
    Ok(())
}

pub(crate) fn validate_library(library: &PersistedLibrary) -> Result<(), String> {
    check_version(library.version)?;
    validate_records(library)
}

// Reject invalid relationships before writing. Filtering duplicates or orphaned
// sessions here would make a successful transaction silently discard records.
fn validate_records(library: &PersistedLibrary) -> Result<(), String> {
    let mut game_ids = HashSet::new();
    for game in &library.games {
        if game.id.trim().is_empty() {
            return Err("游戏库中包含空游戏 ID".to_string());
        }
        if !game_ids.insert(game.id.as_str()) {
            return Err(format!("游戏库中包含重复游戏 ID: {}", game.id));
        }
        if game.tags.iter().any(|tag| tag.name.trim().is_empty()) {
            return Err(format!("游戏 {} 包含空白标签", game.id));
        }
    }

    let mut session_ids = HashSet::new();
    let mut active_games = HashSet::new();
    let mut active_sessions = HashSet::new();
    for session in &library.sessions {
        if session.id.trim().is_empty() {
            return Err("游戏库中包含空游玩记录 ID".to_string());
        }
        if !session_ids.insert(session.id.as_str()) {
            return Err(format!("游戏库中包含重复游玩记录 ID: {}", session.id));
        }
        if !game_ids.contains(session.game_id.as_str()) {
            return Err(format!(
                "游玩记录 {} 引用了不存在的游戏 {}",
                session.id, session.game_id
            ));
        }
        if let Some(ended_at) = session.ended_at {
            if ended_at < session.started_at {
                return Err(format!("游玩记录 {} 的结束时间早于开始时间", session.id));
            }
        } else {
            if session.kind != PlaySessionKind::Tracked {
                return Err(format!("手动游玩记录 {} 缺少结束时间", session.id));
            }
            if !active_games.insert(&session.game_id) {
                return Err(format!("游戏 {} 有多条未结束的游玩记录", session.game_id));
            }
            active_sessions.insert(&session.id);
        }
    }
    for id in library.heartbeats.keys() {
        if !active_sessions.contains(id) {
            return Err(format!("心跳 {} 未关联有效的游玩会话", id));
        }
    }
    Ok(())
}

pub(crate) fn recover_interrupted_sessions(library: &mut PersistedLibrary, now: u64) -> bool {
    let mut recovered = false;
    for session in &mut library.sessions {
        if session.kind == PlaySessionKind::Tracked && session.ended_at.is_none() {
            let heartbeat = library
                .heartbeats
                .get(&session.id)
                .copied()
                .unwrap_or(session.started_at)
                .max(
                    session
                        .started_at
                        .saturating_add(session.duration_seconds.saturating_mul(1_000)),
                )
                .clamp(session.started_at, now.max(session.started_at));
            session.ended_at = Some(heartbeat);
            session.duration_seconds = duration_seconds(session.started_at, heartbeat);
            session.interrupted = true;
            recovered = true;
        }
    }
    library.heartbeats.clear();
    recovered
}

pub(crate) fn apply_aggregates(library: &mut PersistedLibrary) {
    let mut totals = BTreeMap::<String, (u64, u64, Option<u64>)>::new();
    for session in &library.sessions {
        let entry = totals
            .entry(session.game_id.clone())
            .or_insert((0, 0, None));
        entry.0 = entry.0.saturating_add(session.duration_seconds);
        if session.kind == PlaySessionKind::Tracked {
            entry.1 = entry.1.saturating_add(1);
        }
        entry.2 = Some(
            entry
                .2
                .map(|last| last.max(session.started_at))
                .unwrap_or(session.started_at),
        );
    }

    for game in &mut library.games {
        let (total, launches, last_played_at) =
            totals.get(&game.id).copied().unwrap_or((0, 0, None));
        game.total_play_seconds = total;
        game.launch_count = launches;
        game.last_played_at = last_played_at;
        if game.added_at == 0 {
            game.added_at = game.updated_at.max(1);
        }
        if game.updated_at == 0 {
            game.updated_at = game.added_at;
        }
        if game.title.trim().is_empty() {
            game.title = Path::new(&game.executable)
                .file_stem()
                .and_then(|name| name.to_str())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("Untitled")
                .to_string();
        }
    }
}

pub(crate) fn duration_seconds(started_at: u64, ended_at: u64) -> u64 {
    ended_at.saturating_sub(started_at) / 1_000
}

#[derive(serde::Deserialize)]
struct VersionHeader {
    version: u32,
}

fn check_backup_rotation(path: &Path) -> Result<(), String> {
    let Some(bytes) = read_bytes(path).map_err(|error| {
        format!("自动备份暂时无法更新，游戏库只读。请检查文件后重启应用。{error}")
    })?
    else {
        return Ok(());
    };
    match serde_json::from_slice::<VersionHeader>(&bytes) {
        Ok(header) if header.version == LIBRARY_VERSION => Ok(()),
        Ok(header) => Err(format!(
            "自动备份版本 {} 不受支持，已只读打开游戏库。请升级应用，或移走该备份后重启应用。",
            header.version
        )),
        Err(error) if error.is_syntax() || error.is_eof() => Ok(()),
        Err(_) => Err("自动备份缺少有效版本字段，已只读打开游戏库，请检查备份后重启应用。".into()),
    }
}

enum Loaded {
    Missing,
    Library(PersistedLibrary),
    Corrupt { bytes: Vec<u8>, error: String },
}

impl Loaded {
    fn problem(&self) -> &str {
        match self {
            Self::Missing => "不存在",
            Self::Corrupt { error, .. } => error,
            Self::Library(_) => unreachable!("a readable library has no load error"),
        }
    }
}

fn load_library(path: &Path) -> Result<Loaded, String> {
    let Some(bytes) = read_bytes(path)? else {
        return Ok(Loaded::Missing);
    };
    let library = match serde_json::from_slice::<PersistedLibrary>(&bytes) {
        Ok(library) => library,
        Err(error) => {
            // Only syntactically damaged JSON is eligible for backup recovery.
            // Valid JSON with an unknown schema must never be replaced by a v1 backup.
            match serde_json::from_slice::<VersionHeader>(&bytes) {
                Ok(header) => check_version(header.version)?,
                Err(header) if header.is_syntax() || header.is_eof() => {
                    return Ok(Loaded::Corrupt {
                        bytes,
                        error: format!("解析失败: {error}"),
                    });
                }
                Err(_) => return Err(format!("{} 缺少有效版本字段，已保留原文件", path.display())),
            }
            return Err(format!(
                "游戏库 {} 内容无效，已保留原文件: {error}",
                path.display()
            ));
        }
    };
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(format!("游戏库 {} 格式无效，已保留原文件", path.display()));
    }
    if library.version < LIBRARY_VERSION {
        check_version(library.version)?;
    }
    validate_records(&library)?;
    Ok(Loaded::Library(library))
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
            {
                return Ok(None);
            }
            return Err(format!(
                "打开 {} 失败，已保留原路径: {error}",
                path.display()
            ));
        }
        Err(error) => return Err(format!("打开 {} 失败: {error}", path.display())),
    };
    let size = file
        .metadata()
        .map_err(|error| format!("读取 {} 的元数据失败: {error}", path.display()))?
        .len();
    let too_large = || {
        format!(
            "游戏库 {} 超过 {} MB 上限，已保留原文件",
            path.display(),
            MAX_LIBRARY_JSON_BYTES / (1024 * 1024)
        )
    };
    if size > MAX_LIBRARY_JSON_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_LIBRARY_JSON_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取 {} 失败: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_LIBRARY_JSON_BYTES {
        return Err(too_large());
    }
    Ok(Some(bytes))
}

// Limit actual escaped UTF-8 bytes, including the trailing newline on disk.
#[derive(Default)]
struct JsonBuffer(Vec<u8>);

impl Write for JsonBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_LIBRARY_JSON_BYTES as usize - self.0.len() {
            return Err(io::Error::other(format!(
                "超过 {} MB 上限，拒绝写入",
                MAX_LIBRARY_JSON_BYTES / (1024 * 1024)
            )));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn encode_library(library: &PersistedLibrary) -> Result<Vec<u8>, String> {
    // Retain v1's human-readable layout whenever it fits. Longer absolute image
    // paths after restore may use some of the whitespace budget instead.
    encode_library_layout(library, true).or_else(|_| encode_library_layout(library, false))
}

fn encode_library_layout(library: &PersistedLibrary, pretty: bool) -> Result<Vec<u8>, String> {
    let mut bytes = JsonBuffer::default();
    if pretty {
        serde_json::to_writer_pretty(&mut bytes, library)
    } else {
        serde_json::to_writer(&mut bytes, library)
    }
    .map_err(|error| format!("游戏库序列化失败: {error}"))?;
    bytes
        .write_all(b"\n")
        .map_err(|error| format!("游戏库{error}"))?;
    Ok(bytes.0)
}

pub(crate) fn encode_manifest(manifest: &impl serde::Serialize) -> Result<Vec<u8>, String> {
    let mut bytes = JsonBuffer::default();
    serde_json::to_writer(&mut bytes, manifest).map_err(|error| format!("备份清单{error}"))?;
    Ok(bytes.0)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write(path, |file| {
        file.write_all(bytes)
            .map_err(|error| format!("写入游戏库文件 {} 失败: {error}", path.display()))
    })
}

pub(crate) fn atomic_write(
    destination: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let temporary = destination.with_file_name(new_id(".tmp-file"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("创建临时文件 {} 失败: {error}", temporary.display()))?;
    let result = write(&mut file).and_then(|()| {
        file.sync_all()
            .map_err(|error| format!("同步文件 {} 失败: {error}", temporary.display()))
    });
    drop(file);
    let result = result.and_then(|()| replace_file(&temporary, destination));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    fn move_path(path: &Path) -> Result<Vec<u16>, String> {
        // Rust file I/O supports deep paths automatically. MoveFileExW needs
        // the extended form too, including when the target doesn't exist yet.
        let extended;
        let path = if !path.is_absolute() || path.as_os_str().len() >= 260 {
            let absolute =
                std::path::absolute(path).map_err(|e| format!("解析替换路径失败: {e}"))?;
            let parent = absolute.parent().ok_or("替换路径缺少父目录")?;
            extended = fs::canonicalize(parent)
                .map_err(|e| format!("解析替换目录 {} 失败: {e}", parent.display()))?
                .join(absolute.file_name().ok_or("替换路径缺少文件名")?);
            extended.as_path()
        } else {
            path
        };
        Ok(path.as_os_str().encode_wide().chain([0]).collect())
    }

    let source_wide = move_path(source)?;
    let destination_wide = move_path(destination)?;
    let result = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(format!(
            "替换文件 {} 失败: {}",
            destination.display(),
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    fs::rename(source, destination)
        .map_err(|error| format!("替换文件 {} 失败: {error}", destination.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::model::{new_id, GameStatus, GameTag};
    use crate::games::test_support::TestDir;

    fn game(id: &str, title: &str, path: &Path) -> Game {
        let mut game = Game::imported(
            title.to_string(),
            path.to_string_lossy().into_owned(),
            path.parent().unwrap().to_string_lossy().into_owned(),
        );
        game.id = id.to_string();
        game
    }

    #[test]
    fn two_handles_cannot_lose_an_edit_and_refresh_reopens_the_same_directory() {
        let temp = TestDir::new("lock-two-handles");
        let data = temp.path().join("data");
        let fallback = temp.path().join("unused");
        let mut writer = GameStore::open(data.clone()).unwrap();
        writer
            .library
            .games
            .push(game("g", "Before", &temp.path().join("game.exe")));
        writer.save().unwrap();
        assert!(GameStore::open(data.join("."))
            .unwrap_err()
            .contains("另一个实例"));
        let mut waiting = GameStore::open_candidates(vec![data.clone(), fallback.clone()]).unwrap();
        assert!(waiting.snapshot().unwrap_err().contains("另一个实例"));
        assert!(waiting
            .transaction::<()>(|_| panic!("second writer ran"))
            .is_err());
        writer
            .transaction(|library| {
                library.games[0].favorite = true;
                Ok(())
            })
            .unwrap();
        assert!(waiting.snapshot().is_err());
        drop(writer);
        assert!(waiting.snapshot().unwrap().games[0].favorite);
        waiting
            .transaction(|library| {
                library.games[0].title = "After".into();
                Ok(())
            })
            .unwrap();
        drop(waiting);
        let reopened = GameStore::open(data).unwrap();
        assert!(reopened.library.games[0].favorite);
        assert_eq!(reopened.library.games[0].title, "After");
        assert!(!fallback.exists());
    }

    #[test]
    fn first_start_contention_never_creates_a_fallback_or_loses_the_original_location() {
        let temp = TestDir::new("lock-first-start");
        let data = temp.path().join("first");
        let fallback = temp.path().join("fallback");
        let owner = WriterLock::acquire(&data).unwrap();
        let mut waiting = GameStore::open_candidates(vec![data.clone(), fallback.clone()]).unwrap();
        assert_eq!(waiting.data_dir, data);
        assert!(waiting.snapshot().unwrap_err().contains("另一个实例"));
        assert!(!data.join(LIBRARY_FILE).exists());
        assert!(!fallback.exists());
        drop(owner);
        assert!(waiting.snapshot().unwrap().games.is_empty());
        waiting.ensure_writable().unwrap();
        assert!(data.join(LIBRARY_FILE).exists());
        assert!(!fallback.exists());
    }

    #[test]
    fn cross_process_lock_releases_on_abrupt_exit_and_recovers_the_last_checkpoint() {
        use std::{
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        const CHILD: &str = "YUA_TOOLKIT_TEST_LIBRARY_LOCK_OWNER";
        if std::env::var_os(CHILD).is_some() {
            let root = std::env::current_dir().unwrap();
            let test_root =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("target/yua-toolkit-games-tests");
            assert_eq!(
                root.parent().unwrap().canonicalize().unwrap(),
                test_root.canonicalize().unwrap()
            );
            let mut owner = GameStore::open(root.join("data")).unwrap();
            owner
                .library
                .games
                .push(game("g", "Game", &root.join("game.exe")));
            owner.library.sessions.push(PlaySession {
                id: "session".into(),
                game_id: "g".into(),
                started_at: 1_000,
                ended_at: None,
                duration_seconds: 0,
                kind: PlaySessionKind::Tracked,
                interrupted: false,
            });
            owner.library.heartbeats.insert("session".into(), 1_000);
            owner.save().unwrap();
            owner.heartbeat_session("session", 24_000).unwrap();
            fs::write(root.join("ready"), b"ready").unwrap();
            let mut input = [0];
            let _ = io::stdin().read(&mut input);
            // Do not run GameStore/WriterLock destructors or close the session.
            std::process::exit(73);
        }

        let temp = TestDir::new("lock-two-processes");
        let data = temp.path().join("data");
        let fallback = temp.path().join("unused");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "games::store::tests::cross_process_lock_releases_on_abrupt_exit_and_recovers_the_last_checkpoint"])
            .env(CHILD, "1").current_dir(temp.path()).stdin(Stdio::piped()).stdout(Stdio::null())
            .spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while !temp.path().join("ready").exists() {
            assert!(
                child.try_wait().unwrap().is_none(),
                "lock owner exited before it was ready"
            );
            assert!(
                Instant::now() < deadline,
                "timed out waiting for the lock owner"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut waiting = GameStore::open_candidates(vec![data.clone(), fallback.clone()]).unwrap();
        assert!(waiting.snapshot().unwrap_err().contains("另一个实例"));
        assert!(data.join(heartbeat::FILE_NAME).exists());
        child.stdin.take().unwrap().write_all(&[1]).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(73));
        let recovered = waiting.snapshot().unwrap();
        assert!(recovered.sessions[0].interrupted);
        assert_eq!(recovered.sessions[0].ended_at, Some(24_000));
        assert_eq!(recovered.games[0].total_play_seconds, 23);
        assert!(recovered.active_game_ids.is_empty());
        assert!(!data.join(heartbeat::FILE_NAME).exists());
        assert!(!fallback.exists());
    }

    #[test]
    fn persistence_retains_games_and_sessions() {
        let temp = TestDir::new("store-persistence");
        let game_path = temp.path().join("game.exe");
        fs::write(&game_path, b"").unwrap();
        let mut store = GameStore::open(temp.path().join("app-data")).unwrap();
        store.library.games.push(game("g1", "Kept", &game_path));
        store.library.sessions.push(PlaySession {
            id: new_id("session"),
            game_id: "g1".to_string(),
            started_at: 1_000,
            ended_at: Some(61_000),
            duration_seconds: 60,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        });
        store.save().unwrap();

        drop(store);
        let reopened = GameStore::open(temp.path().join("app-data")).unwrap();
        assert_eq!(reopened.library.games.len(), 1);
        assert_eq!(reopened.library.games[0].total_play_seconds, 60);
        assert_eq!(reopened.library.sessions.len(), 1);
    }

    #[test]
    fn recovery_ends_at_last_heartbeat_not_restart_time() {
        let mut library = PersistedLibrary::default();
        library.games.push(game(
            "g1",
            "Recovered",
            Path::new("C:/Games/Recovered/game.exe"),
        ));
        library.sessions.push(PlaySession {
            id: "s1".to_string(),
            game_id: "g1".to_string(),
            started_at: 10_000,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        library.heartbeats.insert("s1".to_string(), 70_000);

        assert!(recover_interrupted_sessions(&mut library, 1_000_000));
        assert_eq!(library.sessions[0].ended_at, Some(70_000));
        assert_eq!(library.sessions[0].duration_seconds, 60);
        assert!(library.sessions[0].interrupted);
    }

    #[test]
    fn validation_rejects_duplicate_ids_and_orphans_instead_of_dropping_them() {
        let mut library = PersistedLibrary::default();
        library.games.push(game(
            "duplicate",
            "First",
            Path::new("C:/Games/First/game.exe"),
        ));
        library.games.push(game(
            "duplicate",
            "Second",
            Path::new("C:/Games/Second/game.exe"),
        ));
        library.sessions.push(PlaySession {
            id: "orphan".to_string(),
            game_id: "missing".to_string(),
            started_at: 1,
            ended_at: Some(2),
            duration_seconds: 0,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        });

        assert!(validate_library(&library)
            .unwrap_err()
            .contains("重复游戏 ID"));
        assert_eq!(library.games.len(), 2);
        library.games.pop();
        assert!(validate_library(&library)
            .unwrap_err()
            .contains("不存在的游戏"));
        assert_eq!(library.sessions.len(), 1);
    }

    #[test]
    fn tags_and_status_round_trip_in_camel_case_json() {
        let temp = TestDir::new("store-json");
        let game_path = temp.path().join("game.exe");
        fs::write(&game_path, b"").unwrap();
        let mut store = GameStore::open(temp.path().join("app-data")).unwrap();
        let mut item = game("g1", "Status", &game_path);
        item.status = GameStatus::Onhold;
        item.tags.push(GameTag {
            name: "ADV".to_string(),
            original: Some("アドベンチャー".to_string()),
            source: Some("vndb".to_string()),
        });
        store.library.games.push(item);
        store.save().unwrap();

        let json = fs::read_to_string(temp.path().join("app-data/game-library.json")).unwrap();
        assert!(json.contains("\"onhold\""));
        assert!(json.contains("\"original\""));
        assert!(json.contains("\"coverPath\""));
    }

    #[test]
    fn atomic_write_can_create_and_replace_art_in_a_deep_staging_directory() {
        let temp = TestDir::new("long-art-path");
        let directory = temp
            .path()
            .join("profile".repeat(16))
            .join("stage".repeat(20));
        fs::create_dir_all(&directory).unwrap();
        let destination = directory.join("game-cover-0123456789abcdef01234567.png");
        for content in [b"first", b"again"] {
            write_bytes(&destination, content).unwrap();
            assert_eq!(fs::read(&destination).unwrap(), content);
            assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        }
    }

    #[test]
    fn atomic_write_keeps_original_on_partial_write_failure_and_cleans_temporary() {
        let temp = TestDir::new("atomic-write-failure");
        let destination = temp.path().join("backup.yuagames");
        fs::write(&destination, b"original backup").unwrap();
        let result = atomic_write(&destination, |file| {
            file.write_all(b"partial replacement").unwrap();
            Err("simulated disk failure".into())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"original backup");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
        atomic_write(&destination, |file| {
            file.write_all(b"complete replacement")
                .map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"complete replacement");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_transaction_restores_games_records_and_heartbeats() {
        let temp = TestDir::new("transaction-failure");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        store
            .library
            .games
            .push(game("g1", "Existing", &temp.path().join("game.exe")));
        store.library.sessions.push(PlaySession {
            id: "s1".into(),
            game_id: "g1".into(),
            started_at: 1000,
            ended_at: Some(61_000),
            duration_seconds: 60,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        });
        store.library.heartbeats.insert("s1".into(), 61_000);
        let before = store.library.clone();
        store.store_path = temp.path().join("missing-parent/library.json");
        let result = store.transaction(|library| {
            library.games.clear();
            library.sessions.clear();
            library.heartbeats.clear();
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(store.library, before);
        let result: Result<(), String> = store.transaction(|library| {
            library.games.clear();
            Err("invalid operation".into())
        });
        assert!(result.is_err());
        assert_eq!(store.library, before);
    }

    #[test]
    fn oversized_save_is_rejected_before_touching_existing_files() {
        let temp = TestDir::new("store-size-limit");
        let data_dir = temp.path().join("data");
        let mut store = GameStore::open(data_dir.clone()).unwrap();
        let before = fs::read(data_dir.join("game-library.json")).unwrap();
        let mut item = game("g1", "Large", &temp.path().join("game.exe"));
        item.description = "x".repeat(super::super::model::MAX_LIBRARY_JSON_BYTES as usize);
        store.library.games.push(item);

        let error = store.save().unwrap_err();
        assert!(error.contains("超过"));
        assert_eq!(
            fs::read(data_dir.join("game-library.json")).unwrap(),
            before
        );
        assert!(!data_dir.join("game-library.json.bak").exists());
    }

    #[test]
    fn future_version_is_read_only_without_quarantining_original() {
        let temp = TestDir::new("store-unsupported-version");
        let data_dir = temp.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let path = data_dir.join("game-library.json");
        let bytes = br#"{"version":2,"games":[{"id":"g","title":"Future"}],"sessions":[],"heartbeats":{},"futureField":"keep"}"#;
        fs::write(&path, bytes).unwrap();
        let backup = data_dir.join(BACKUP_FILE);
        fs::write(&backup, br#"{"version":1}"#).unwrap();
        let mut store = GameStore::open(data_dir).unwrap();
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.version, SNAPSHOT_VERSION);
        assert_eq!(snapshot.games[0].title, "Future");
        assert!(snapshot.read_only_reason.unwrap().contains("只读"));
        assert!(store.save().unwrap_err().contains("只读"));
        assert!(store
            .transaction::<()>(|_| panic!("read-only transaction ran"))
            .is_err());
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(fs::read(backup).unwrap(), br#"{"version":1}"#);
    }

    #[test]
    fn protected_backup_survives_a_live_save_and_startup_session_recovery() {
        let temp = TestDir::new("store-protected-backup");
        let mut store = GameStore::open(temp.path().clone()).unwrap();
        store
            .library
            .games
            .push(game("g", "Game", &temp.path().join("game.exe")));
        store.library.sessions.push(PlaySession {
            id: "s".into(),
            game_id: "g".into(),
            started_at: 1_000,
            ended_at: None,
            duration_seconds: 20,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        store.save().unwrap();
        let original = fs::read(&store.store_path).unwrap();
        let future = br#"{"version":2,"futureData":"keep"}"#;
        fs::write(&store.backup_path, future).unwrap();
        assert!(store.save().unwrap_err().contains("自动备份版本"));
        drop(store);
        let mut reopened = GameStore::open(temp.path().clone()).unwrap();
        assert!(reopened.ensure_writable().is_err());
        let snapshot = reopened.snapshot().unwrap();
        assert!(snapshot.read_only_reason.unwrap().contains("自动备份版本"));
        assert!(snapshot.active_game_ids.is_empty());
        assert_eq!(snapshot.sessions[0].ended_at, Some(21_000));
        assert_eq!(snapshot.games[0].total_play_seconds, 20);
        assert_eq!(fs::read(&reopened.store_path).unwrap(), original);
        assert_eq!(fs::read(&reopened.backup_path).unwrap(), future);
    }

    #[test]
    fn unsupported_or_oversized_primary_never_falls_back_to_an_older_backup() {
        let temp = TestDir::new("store-protected-primary");
        let path = temp.path().join(LIBRARY_FILE);
        let backup = temp.path().join(BACKUP_FILE);
        let original_backup = br#"{"version":1,"games":[{"id":"g","title":"old"}]}"#;
        fs::write(&backup, original_backup).unwrap();
        for json in [
            r#"{"version":2,"games":{"future":true}}"#,
            r#"{"version":0,"games":[]}"#,
            r#"{"games":[]}"#,
            r#"{"version":1,"games":[{"id":"","title":"invalid"}]}"#,
        ] {
            fs::write(&path, json).unwrap();
            assert!(GameStore::open(temp.path().clone()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), json);
        }
        File::create(&path)
            .unwrap()
            .set_len(MAX_LIBRARY_JSON_BYTES + 1)
            .unwrap();
        let error = GameStore::open(temp.path().clone()).unwrap_err();
        assert!(error.contains("超过"));
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            MAX_LIBRARY_JSON_BYTES + 1
        );
        assert_eq!(fs::read(backup).unwrap(), original_backup);
    }

    #[test]
    fn damaged_primary_recovers_atomically_without_rotating_over_the_backup() {
        let temp = TestDir::new("store-repair");
        let path = temp.path().join(LIBRARY_FILE);
        let backup = temp.path().join(BACKUP_FILE);
        let good = br#"{"version":1,"games":[{"id":"g","title":"kept"}]}"#;
        fs::write(&backup, good).unwrap();
        fs::write(&path, b"{truncated").unwrap();
        let repaired = GameStore::open(temp.path().clone()).unwrap();
        assert_eq!(repaired.library.games[0].title, "kept");
        assert_eq!(fs::read(&backup).unwrap(), good);
        let damaged = fs::read_dir(temp.path())
            .unwrap()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().contains(".corrupt-"))
            .unwrap()
            .path();
        assert_eq!(fs::read(damaged).unwrap(), b"{truncated");
        drop(repaired);
        fs::remove_file(backup).unwrap();
        assert_eq!(
            GameStore::open(temp.path().clone()).unwrap().library.games[0].title,
            "kept"
        );
    }

    #[test]
    fn failed_transaction_does_not_rotate_or_rewrite_incompatible_data() {
        let temp = TestDir::new("store-transaction-guard");
        let mut store = GameStore::open(temp.path().clone()).unwrap();
        let original = store.library.clone();
        let original_bytes = fs::read(&store.store_path).unwrap();
        for change in [0, 1, 2] {
            assert!(store
                .transaction(|library| {
                    match change {
                        0 => library.version += 1,
                        1 => {
                            library.heartbeats.insert("missing".into(), 0);
                        }
                        _ => {
                            let item = game("g", "duplicate", &temp.path().join("game.exe"));
                            library.games.extend([item.clone(), item]);
                        }
                    }
                    Ok(())
                })
                .is_err());
            assert_eq!(store.library, original);
            assert_eq!(fs::read(&store.store_path).unwrap(), original_bytes);
        }
        let future = br#"{"version":2,"more":"preserved"}"#;
        fs::write(&store.store_path, future).unwrap();
        assert!(store.save().is_err());
        assert_eq!(fs::read(&store.store_path).unwrap(), future);
        assert!(!store.backup_path.exists());
    }
}
