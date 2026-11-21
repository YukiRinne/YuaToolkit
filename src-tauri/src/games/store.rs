use super::model::{
    new_id, unix_ms, Game, LibrarySnapshot, PersistedLibrary, PlaySession, PlaySessionKind,
    LIBRARY_VERSION,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

pub(crate) struct GameStore {
    pub(crate) data_dir: PathBuf,
    pub(crate) managed_art_dir: PathBuf,
    store_path: PathBuf,
    backup_path: PathBuf,
    pub(crate) library: PersistedLibrary,
}

impl GameStore {
    pub(crate) fn open(data_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&data_dir)
            .map_err(|error| format!("创建游戏库目录 {} 失败: {error}", data_dir.display()))?;
        crate::ensure_writable_webview_dir(&data_dir)?;
        let managed_art_dir = data_dir.join("game-art");
        fs::create_dir_all(&managed_art_dir).map_err(|error| {
            format!(
                "创建游戏图片缓存目录 {} 失败: {error}",
                managed_art_dir.display()
            )
        })?;
        crate::ensure_writable_webview_dir(&managed_art_dir)?;

        let store_path = data_dir.join("game-library.json");
        let backup_path = data_dir.join("game-library.json.bak");
        let mut library = match load_json::<PersistedLibrary>(&store_path) {
            Ok(library) => library,
            Err(primary_error) => match load_json::<PersistedLibrary>(&backup_path) {
                Ok(library) => {
                    eprintln!(
                        "[YuaToolkit] 游戏库主文件读取失败，已使用备份 {}: {}",
                        backup_path.display(),
                        primary_error
                    );
                    preserve_corrupt_file(&store_path);
                    library
                }
                Err(backup_error) => {
                    if store_path.exists() {
                        preserve_corrupt_file(&store_path);
                        eprintln!(
                            "[YuaToolkit] 游戏库主文件和备份都不可读，已保留损坏文件并创建空库: {}; {}",
                            primary_error, backup_error
                        );
                    }
                    PersistedLibrary::default()
                }
            },
        };

        normalize_library(&mut library);
        let recovered = recover_interrupted_sessions(&mut library, unix_ms());
        apply_aggregates(&mut library);

        let mut store = Self {
            data_dir,
            managed_art_dir,
            store_path,
            backup_path,
            library,
        };
        if recovered || !store.store_path.exists() {
            store.save()?;
        }
        Ok(store)
    }

    pub(crate) fn save(&mut self) -> Result<(), String> {
        self.library.version = LIBRARY_VERSION;
        normalize_library(&mut self.library);
        apply_aggregates(&mut self.library);

        if self.store_path.exists() {
            let _ = fs::copy(&self.store_path, &self.backup_path);
        }
        atomic_write(&self.store_path, |file| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, &self.library)
                .map_err(|error| format!("序列化游戏库失败: {error}"))?;
            writer
                .write_all(b"\n")
                .and_then(|_| writer.flush())
                .map_err(|error| format!("写入游戏库失败: {error}"))
        })
    }

    pub(crate) fn snapshot(&mut self) -> Result<LibrarySnapshot, String> {
        apply_aggregates(&mut self.library);
        Ok(snapshot_from_library(
            &self.library,
            &self.data_dir,
            &self.library.sessions,
        ))
    }

    pub(crate) fn find_game(&self, id: &str) -> Option<&Game> {
        self.library.games.iter().find(|game| game.id == id)
    }

    pub(crate) fn transaction<T>(
        &mut self,
        change: impl FnOnce(&mut PersistedLibrary) -> Result<T, String>,
    ) -> Result<T, String> {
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

    pub(crate) fn replace_library(&mut self, library: PersistedLibrary) {
        self.library = library;
        normalize_library(&mut self.library);
        apply_aggregates(&mut self.library);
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
        version: LIBRARY_VERSION,
        games: library.games.clone(),
        sessions: library.sessions.clone(),
        active_game_ids,
        data_dir: data_dir.to_string_lossy().into_owned(),
    }
}

pub(crate) fn normalize_library(library: &mut PersistedLibrary) {
    library.version = LIBRARY_VERSION;
    let mut game_ids = HashSet::new();
    library
        .games
        .retain(|game| !game.id.is_empty() && game_ids.insert(game.id.clone()));

    let mut session_ids = HashSet::new();
    library.sessions.retain(|session| {
        !session.id.is_empty()
            && game_ids.contains(&session.game_id)
            && session_ids.insert(session.id.clone())
    });
    library
        .heartbeats
        .retain(|session_id, _| session_ids.contains(session_id));
}

pub(crate) fn validate_library(library: &PersistedLibrary) -> Result<(), String> {
    let mut game_ids = HashSet::new();
    for game in &library.games {
        if game.id.trim().is_empty() {
            return Err("备份中包含空游戏 ID".to_string());
        }
        if !game_ids.insert(game.id.as_str()) {
            return Err(format!("备份中包含重复游戏 ID: {}", game.id));
        }
    }

    let mut session_ids = HashSet::new();
    for session in &library.sessions {
        if session.id.trim().is_empty() {
            return Err("备份中包含空游玩记录 ID".to_string());
        }
        if !session_ids.insert(session.id.as_str()) {
            return Err(format!("备份中包含重复游玩记录 ID: {}", session.id));
        }
        if !game_ids.contains(session.game_id.as_str()) {
            return Err(format!(
                "游玩记录 {} 引用了不存在的游戏 {}",
                session.id, session.game_id
            ));
        }
        if session.ended_at.is_none() {
            return Err(format!(
                "备份中仍有未结束的游玩记录 {}，请先结束游玩再备份",
                session.id
            ));
        }
        if let Some(ended_at) = session.ended_at {
            if ended_at < session.started_at {
                return Err(format!("游玩记录 {} 的结束时间早于开始时间", session.id));
            }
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
                .unwrap_or("Untitled")
                .to_string();
        }
    }
}

pub(crate) fn duration_seconds(started_at: u64, ended_at: u64) -> u64 {
    ended_at.saturating_sub(started_at) / 1_000
}

fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("读取 {} 的元数据失败: {error}", path.display()))?;
    if metadata.len() > 64 * 1024 * 1024 {
        return Err(format!("{} 过大，拒绝读取", path.display()));
    }
    let file =
        File::open(path).map_err(|error| format!("打开 {} 失败: {error}", path.display()))?;
    serde_json::from_reader(file).map_err(|error| format!("解析 {} 失败: {error}", path.display()))
}

fn preserve_corrupt_file(path: &Path) {
    if !path.exists() {
        return;
    }
    let target = path.with_extension(format!("corrupt-{}", unix_ms()));
    if let Err(error) = fs::rename(path, &target) {
        eprintln!(
            "[YuaToolkit] 保留损坏游戏库文件 {} 失败: {}",
            path.display(),
            error
        );
    }
}

pub(crate) fn atomic_write(
    destination: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let temporary = destination.with_extension(format!("tmp-{}", new_id("file")));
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
pub(crate) fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let source_wide: Vec<u16> = source
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let destination_wide: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let result = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            destination_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        let error = std::io::Error::last_os_error();
        let _ = fs::remove_file(source);
        Err(format!("替换游戏库文件失败: {error}"))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub(crate) fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    fs::rename(source, destination).map_err(|error| {
        let _ = fs::remove_file(source);
        format!("替换游戏库文件失败: {error}")
    })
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
    fn normalization_deduplicates_ids_and_orphans() {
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

        normalize_library(&mut library);
        assert_eq!(library.games.len(), 1);
        assert!(library.sessions.is_empty());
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
}
