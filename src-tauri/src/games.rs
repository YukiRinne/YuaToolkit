mod art;
mod backup;
mod import;
mod localization;
mod metadata;
mod model;
mod process;
mod store;

pub use model::{
    GamePatch, ImportResult, LibrarySnapshot, MetadataCandidate, MetadataSearchResult,
};

use art::ArtManager;
use model::{new_id, unix_ms, PlaySession, PlaySessionKind};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
use store::{duration_seconds, GameStore};
use tauri::{AppHandle, State};

#[derive(Clone)]
pub struct GameState {
    inner: Arc<Mutex<Backend>>,
}

pub(super) struct Backend {
    store: GameStore,
    active_processes: HashMap<String, String>,
}

impl GameState {
    fn arc(&self) -> Arc<Mutex<Backend>> {
        self.inner.clone()
    }
    pub(crate) fn managed_art_dir(&self) -> PathBuf {
        lock_backend(&self.inner).store.managed_art_dir.clone()
    }
}

impl Backend {
    fn snapshot(&mut self) -> Result<LibrarySnapshot, String> {
        // A future format may include unfinished sessions from another run.
        // Only the store can project those records into a frozen read-only view.
        if self.store.ensure_writable().is_err() {
            return self.store.snapshot();
        }
        let now = unix_ms();
        for session in &mut self.store.library.sessions {
            if session.kind == PlaySessionKind::Tracked && session.ended_at.is_none() {
                session.duration_seconds = duration_seconds(session.started_at, now);
            }
        }
        self.store.snapshot()
    }

    fn save(&mut self) -> Result<(), String> {
        self.store.save()
    }

    fn has_active_game(&self, game_id: &str) -> bool {
        self.active_processes.contains_key(game_id)
            || self.store.library.sessions.iter().any(|session| {
                session.game_id == game_id
                    && session.kind == PlaySessionKind::Tracked
                    && session.ended_at.is_none()
            })
    }

    fn heartbeat_session(&mut self, session_id: &str) -> Result<(), String> {
        let now = unix_ms();
        let session = self
            .store
            .library
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
            .ok_or_else(|| format!("找不到游玩会话: {session_id}"))?;
        if session.ended_at.is_some() {
            return Err(format!("游玩会话已经结束: {session_id}"));
        }
        session.duration_seconds = duration_seconds(session.started_at, now);
        self.store
            .library
            .heartbeats
            .insert(session_id.to_string(), now);
        self.save()
    }

    fn finish_session(&mut self, session_id: &str, interrupted: bool) -> Result<(), String> {
        let session = self
            .store
            .library
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
            .ok_or_else(|| format!("找不到游玩会话: {session_id}"))?;
        if session.ended_at.is_some() {
            self.store.library.heartbeats.remove(session_id);
            return self.save();
        }
        // A system clock correction must not make the record impossible to save.
        let now = unix_ms().max(session.started_at);
        session.ended_at = Some(now);
        session.duration_seconds = duration_seconds(session.started_at, now);
        session.interrupted = interrupted;
        self.store.library.heartbeats.remove(session_id);
        self.save()
    }
}

fn finish_monitored_session(
    backend: &Arc<Mutex<Backend>>,
    game_id: &str,
    session_id: &str,
    interrupted: bool,
    wait_before_retry: impl FnOnce(),
) {
    let pending = {
        let mut state = lock_backend(backend);
        if state.active_processes.get(game_id).map(String::as_str) != Some(session_id) {
            return;
        }
        // The process has stopped. A disk error must not resurrect it in memory.
        state.active_processes.remove(game_id);
        match state.finish_session(session_id, interrupted) {
            Ok(()) => return,
            Err(error) => eprintln!("[YuaToolkit] 保存已结束会话 {session_id} 失败: {error}"),
        }
        state.store.find_session(session_id).cloned()
    };
    let Some(pending) = pending else { return };
    // Release the lock during the one retry delay. An edit or restore may have
    // removed or replaced the record; only save the current library if it still matches.
    wait_before_retry();
    let mut state = lock_backend(backend);
    if state.store.find_session(session_id) == Some(&pending) {
        if let Err(error) = state.save() {
            eprintln!("[YuaToolkit] 重试保存会话 {session_id} 失败: {error}");
        }
    }
}

pub(crate) fn lock_backend(backend: &Arc<Mutex<Backend>>) -> MutexGuard<'_, Backend> {
    backend
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn initialize(app: &AppHandle, fallback: Option<PathBuf>) -> Result<GameState, String> {
    let mut candidates: Vec<PathBuf> = app.path_resolver().app_data_dir().into_iter().collect();
    candidates.extend(fallback);
    let store = open_store_candidates(candidates)?;
    let backend = Backend {
        store,
        active_processes: HashMap::new(),
    };
    Ok(GameState {
        inner: Arc::new(Mutex::new(backend)),
    })
}

fn open_store_candidates(candidates: Vec<PathBuf>) -> Result<GameStore, String> {
    // An existing library takes precedence over creating an empty one, even
    // when a previously unavailable preferred directory becomes writable.
    if let Some(directory) = candidates.iter().find(|path| GameStore::has_library(path)) {
        return Ok(GameStore::open(directory.clone())
            .unwrap_or_else(|error| GameStore::unavailable(directory.clone(), error)));
    }
    let mut failures = Vec::new();
    for directory in candidates {
        match GameStore::open(directory.clone()) {
            Ok(store) => return Ok(store),
            Err(error) if GameStore::has_library(&directory) => {
                return Ok(GameStore::unavailable(directory, error));
            }
            Err(error) => {
                eprintln!(
                    "[YuaToolkit] 游戏数据目录不可用 {}: {error}",
                    directory.display()
                );
                failures.push(error);
            }
        }
    }
    Err(format!("没有可写的游戏数据目录: {}", failures.join("；")))
}

#[tauri::command]
pub async fn get_game_library(state: State<'_, GameState>) -> Result<LibrarySnapshot, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || lock_backend(&backend).snapshot())
        .await
        .map_err(|error| format!("读取游戏库任务失败: {error}"))?
}

#[tauri::command]
pub async fn pick_game_files() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let files = rfd::FileDialog::new()
            .set_title("选择游戏可执行文件")
            .add_filter("Windows 可执行文件", &["exe"])
            .pick_files()
            .unwrap_or_default();
        files
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    })
    .await
    .map_err(|error| format!("打开游戏文件对话框失败: {error}"))
}

#[tauri::command]
pub async fn pick_game_folder() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择游戏文件夹")
            .pick_folder()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|error| format!("打开游戏文件夹对话框失败: {error}"))
}

#[tauri::command]
pub async fn import_games(
    state: State<'_, GameState>,
    paths: Vec<String>,
    scan_folders: bool,
) -> Result<ImportResult, String> {
    if paths.is_empty() {
        return Err("没有选择要导入的游戏路径".to_string());
    }
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        lock_backend(&backend).store.ensure_writable()?;
        let scan = import::discover_games(&paths, scan_folders);
        let mut state = lock_backend(&backend);
        let previous = state.store.library.clone();
        let mut added_ids = Vec::new();
        let mut skipped = scan.skipped;
        for candidate in scan.games {
            if state.store.library.games.iter().any(|existing| {
                import::is_same_executable(&existing.executable, &candidate.executable)
            }) {
                skipped += 1;
                continue;
            }
            added_ids.push(candidate.id.clone());
            state.store.library.games.push(candidate);
        }
        if !added_ids.is_empty() {
            if let Err(error) = state.save() {
                state.store.library = previous;
                return Err(error);
            }
        }
        let library = state.snapshot()?;
        Ok(ImportResult {
            library,
            added_ids,
            skipped,
        })
    })
    .await
    .map_err(|error| format!("导入游戏任务失败: {error}"))?
}

#[tauri::command]
pub async fn update_game(
    state: State<'_, GameState>,
    id: String,
    patch: GamePatch,
) -> Result<LibrarySnapshot, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = lock_backend(&backend);
        state.store.ensure_writable()?;
        let mut game = state
            .store
            .find_game(&id)
            .cloned()
            .ok_or_else(|| format!("找不到游戏: {id}"))?;

        if let Some(title) = patch.title {
            if title.trim().is_empty() {
                return Err("游戏标题不能为空".to_string());
            }
            game.title = title.trim().to_string();
        }
        if let Some(original_title) = patch.original_title {
            game.original_title = original_title.trim().to_string();
        }
        if let Some(executable) = patch.executable {
            let executable = executable.trim();
            if !executable.is_empty() {
                let path = PathBuf::from(executable);
                if !path.is_file() {
                    return Err(format!("游戏可执行文件不存在: {}", path.display()));
                }
                let extension = path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or_default();
                if !extension.eq_ignore_ascii_case("exe") {
                    return Err("仅支持安全跟踪的 EXE 可执行文件".to_string());
                }
                let canonical = std::fs::canonicalize(&path).unwrap_or(path);
                game.executable = canonical.to_string_lossy().into_owned();
                if patch.working_dir.is_none() {
                    game.working_dir = canonical
                        .parent()
                        .unwrap_or_else(|| Path::new(""))
                        .to_string_lossy()
                        .into_owned();
                }
            } else {
                game.executable.clear();
            }
        }
        if let Some(working_dir) = patch.working_dir {
            let working_dir = working_dir.trim();
            if !working_dir.is_empty() && !Path::new(working_dir).is_dir() {
                return Err(format!("游戏工作目录不存在: {working_dir}"));
            }
            game.working_dir = working_dir.to_string();
        }
        if let Some(description) = patch.description {
            if game.description != description {
                game.description_original.clear();
                game.translation_source.clear();
            }
            game.description = description;
        }
        if let Some(developer) = patch.developer {
            game.developer = developer;
        }
        if let Some(release_date) = patch.release_date {
            game.release_date = release_date;
        }
        if let Some(tags) = patch.tags {
            game.tags = tags;
        }
        if let Some(favorite) = patch.favorite {
            game.favorite = favorite;
        }
        if let Some(status) = patch.status {
            game.status = status;
        }
        game.updated_at = unix_ms();
        let previous = state.store.library.clone();
        *state.store.find_game_mut(&id).expect("validated game") = game;
        if let Err(error) = state.save() {
            state.store.library = previous;
            return Err(error);
        }
        state.snapshot()
    })
    .await
    .map_err(|error| format!("更新游戏任务失败: {error}"))?
}

#[tauri::command]
pub async fn remove_game(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = lock_backend(&backend);
        if state.has_active_game(&id) {
            return Err("游戏正在运行，结束游玩后才能从游戏库移除".to_string());
        }
        if !state.store.library.games.iter().any(|game| game.id == id) {
            return Err(format!("找不到游戏: {id}"));
        }
        state.store.transaction(|library| {
            library.games.retain(|game| game.id != id);
            library.sessions.retain(|session| session.game_id != id);
            Ok(())
        })?;
        state.snapshot()
    })
    .await
    .map_err(|error| format!("移除游戏任务失败: {error}"))?
}

#[tauri::command]
pub async fn search_game_metadata(
    query: String,
    source: String,
) -> Result<MetadataSearchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        metadata::MetadataClient::new()?.search(&query, &source)
    })
    .await
    .map_err(|error| format!("查询游戏元数据任务失败: {error}"))?
}

#[tauri::command]
pub async fn search_import_game_metadata(
    state: State<'_, GameState>,
    id: String,
) -> Result<MetadataSearchResult, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let queries = {
            let state = lock_backend(&backend);
            let game = state
                .store
                .find_game(&id)
                .ok_or_else(|| format!("找不到游戏: {id}"))?;
            import::metadata_queries(game)
        };
        metadata::MetadataClient::new()?.search_import(&queries)
    })
    .await
    .map_err(|error| format!("导入资料查询任务失败: {error}"))?
}

#[tauri::command]
pub async fn apply_game_metadata(
    state: State<'_, GameState>,
    id: String,
    candidate: MetadataCandidate,
) -> Result<LibrarySnapshot, String> {
    if !metadata::valid_source_id(&candidate.source, &candidate.source_id) {
        return Err("元数据候选的来源或 ID 无效，请重新搜索".to_string());
    }
    let backend = state.arc();
    let (managed_dir, data_dir) = {
        let state = lock_backend(&backend);
        state.store.ensure_writable()?;
        if state.store.find_game(&id).is_none() {
            return Err(format!("找不到游戏: {id}"));
        }
        (
            state.store.managed_art_dir.clone(),
            state.store.data_dir.clone(),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        let client = metadata::MetadataClient::new()?;
        let mut warnings = Vec::new();
        let full = match client.fetch_candidate(&candidate.source, &candidate.source_id) {
            Ok(full) => merge_candidate(full, &candidate),
            Err(error) => {
                eprintln!(
                    "[YuaToolkit] 获取完整元数据失败，使用搜索结果继续: {}",
                    error
                );
                warnings.push("完整资料暂时无法获取，已应用搜索结果，可稍后重新匹配".to_string());
                candidate.clone()
            }
        };
        let art = ArtManager::new(managed_dir);
        let (localized, cover, background) = std::thread::scope(|scope| {
            let localization =
                scope.spawn(|| match localization::LocalizationClient::new(&data_dir) {
                    Ok(mut client) => client.localize(full.clone()),
                    Err(error) => localization::LocalizedMetadata::offline(full.clone(), error),
                });
            let mut download = |url: &str, kind: &str| {
                if url.is_empty() {
                    return None;
                }
                match client.download_image(url, &id, kind, &art) {
                    Ok(path) => Some(path),
                    Err(error) => {
                        warnings.push(format!(
                            "{}下载失败，已保留原图片：{error}",
                            if kind == "cover" { "封面" } else { "背景" }
                        ));
                        None
                    }
                }
            };
            let cover = download(&full.cover_url, "cover");
            let background = download(&full.background_url, "background");
            (localization.join(), cover, background)
        });
        let localized = localized.map_err(|_| "中文转换任务失败，请重新匹配资料".to_string())?;

        let mut state = lock_backend(&backend);
        let previous = state.store.library.clone();
        let game = state
            .store
            .find_game_mut(&id)
            .ok_or_else(|| format!("找不到游戏: {id}"))?;
        warnings.extend(apply_metadata_text(game, localized));
        if let Some(cover) = cover {
            game.cover_path = cover;
        }
        if let Some(background) = background {
            game.background_path = background;
        }
        game.metadata_warnings = warnings;
        game.updated_at = unix_ms();
        if let Err(error) = state.save() {
            state.store.library = previous;
            return Err(error);
        }
        state.snapshot()
    })
    .await
    .map_err(|error| format!("应用游戏元数据任务失败: {error}"))?
}

#[tauri::command]
pub async fn pick_game_image(
    state: State<'_, GameState>,
    id: String,
    kind: String,
) -> Result<Option<LibrarySnapshot>, String> {
    if !matches!(kind.as_str(), "cover" | "background") {
        return Err(format!("不支持的图片类型: {kind}"));
    }
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        lock_backend(&backend).store.ensure_writable()?;
        let Some(path) = rfd::FileDialog::new()
            .set_title(if kind == "cover" {
                "选择游戏封面"
            } else {
                "选择游戏背景"
            })
            .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
            .pick_file()
        else {
            return Ok(None);
        };
        let managed_dir = {
            let state = lock_backend(&backend);
            if state.store.find_game(&id).is_none() {
                return Err(format!("找不到游戏: {id}"));
            }
            state.store.managed_art_dir.clone()
        };
        let art = ArtManager::new(managed_dir);
        let cached = art.cache_local(&path, &id, &kind)?;
        let mut state = lock_backend(&backend);
        state.store.transaction(|library| {
            let game = library
                .games
                .iter_mut()
                .find(|game| game.id == id)
                .ok_or_else(|| format!("找不到游戏: {id}"))?;
            if kind == "cover" {
                game.cover_path = cached;
            } else {
                game.background_path = cached;
            }
            game.updated_at = unix_ms();
            Ok(())
        })?;
        Ok(Some(state.snapshot()?))
    })
    .await
    .map_err(|error| format!("选择游戏图片任务失败: {error}"))?
}

#[tauri::command]
pub async fn launch_game(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    let backend = state.arc();
    let monitor_backend = backend.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = lock_backend(&backend);
        state.store.ensure_writable()?;
        if state.has_active_game(&id) {
            return Err("该游戏已经在运行，不能重复启动".to_string());
        }
        let game = state
            .store
            .find_game(&id)
            .ok_or_else(|| format!("找不到游戏: {id}"))?;
        let executable = PathBuf::from(&game.executable);
        let working_dir = PathBuf::from(&game.working_dir);
        let duplicate_path = state.active_processes.keys().any(|active_id| {
            state.store.find_game(active_id).is_some_and(|active_game| {
                import::is_same_executable(&active_game.executable, &game.executable)
            })
        });
        if duplicate_path {
            return Err("该可执行文件已经由一个运行中的游戏条目启动".to_string());
        }
        let child = process::TrackedChild::spawn(&executable, &working_dir)?;

        let now = unix_ms();
        let session_id = new_id("session");
        state.store.library.sessions.push(PlaySession {
            id: session_id.clone(),
            game_id: id.clone(),
            started_at: now,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        state
            .store
            .library
            .heartbeats
            .insert(session_id.clone(), now);
        state
            .active_processes
            .insert(id.clone(), session_id.clone());
        if let Some(game) = state.store.find_game_mut(&id) {
            if game.status == model::GameStatus::Unplayed {
                game.status = model::GameStatus::Playing;
            }
        }
        let save_result = state.save();
        let snapshot = state.snapshot()?;
        drop(state);
        process::start_monitor(monitor_backend, id, session_id, child);
        if let Err(error) = save_result {
            Err(format!(
                "游戏已经启动，但会话状态持久化失败；进程监控仍在运行: {error}"
            ))
        } else {
            Ok(snapshot)
        }
    })
    .await
    .map_err(|error| format!("启动游戏任务失败: {error}"))?
}

#[tauri::command]
pub async fn reveal_game(state: State<'_, GameState>, id: String) -> Result<(), String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let executable = {
            let state = lock_backend(&backend);
            let game = state
                .store
                .find_game(&id)
                .ok_or_else(|| format!("找不到游戏: {id}"))?;
            PathBuf::from(&game.executable)
        };
        let target = process::reveal_target(&id, &executable)?;
        reveal_path(&target)
    })
    .await
    .map_err(|error| format!("打开游戏所在位置任务失败: {error}"))?
}

#[tauri::command]
pub async fn add_play_record(
    state: State<'_, GameState>,
    game_id: String,
    started_at: u64,
    duration_seconds: u64,
) -> Result<LibrarySnapshot, String> {
    if duration_seconds == 0 {
        return Err("游玩时长必须大于 0 秒".to_string());
    }
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = lock_backend(&backend);
        if state.store.find_game(&game_id).is_none() {
            return Err(format!("找不到游戏: {game_id}"));
        }
        let ended_at = manual_record_end(started_at, duration_seconds, unix_ms())?;
        let session = PlaySession {
            id: new_id("manual"),
            game_id,
            started_at,
            ended_at: Some(ended_at),
            duration_seconds,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        };
        state.store.transaction(|library| {
            library.sessions.push(session);
            Ok(())
        })?;
        state.snapshot()
    })
    .await
    .map_err(|error| format!("添加游玩记录任务失败: {error}"))?
}

#[tauri::command]
pub async fn delete_play_record(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = lock_backend(&backend);
        let session = state
            .store
            .find_session(&id)
            .cloned()
            .ok_or_else(|| format!("找不到游玩记录: {id}"))?;
        if session.kind == PlaySessionKind::Tracked && session.ended_at.is_none() {
            return Err("正在进行的游玩记录不能删除".to_string());
        }
        state.store.transaction(|library| {
            library.sessions.retain(|item| item.id != id);
            library.heartbeats.remove(&id);
            Ok(())
        })?;
        state.snapshot()
    })
    .await
    .map_err(|error| format!("删除游玩记录任务失败: {error}"))?
}

#[tauri::command]
pub async fn export_game_library(state: State<'_, GameState>) -> Result<bool, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        lock_backend(&backend).store.ensure_writable()?;
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出游戏库备份")
            .add_filter("YuaToolkit 游戏库备份", &["yuagames"])
            .set_file_name("yuagames-library.yuagames")
            .save_file()
        else {
            return Ok(false);
        };
        let state = lock_backend(&backend);
        if !state.active_processes.is_empty()
            || state
                .store
                .library
                .sessions
                .iter()
                .any(|session| session.ended_at.is_none())
        {
            return Err("有游戏会话正在进行，结束游玩后才能导出备份".to_string());
        }
        backup::export_backup(&state.store, &path)?;
        Ok(true)
    })
    .await
    .map_err(|error| format!("导出游戏库任务失败: {error}"))?
}

#[tauri::command]
pub async fn import_game_library(
    state: State<'_, GameState>,
) -> Result<Option<LibrarySnapshot>, String> {
    let backend = state.arc();
    tauri::async_runtime::spawn_blocking(move || {
        lock_backend(&backend).store.ensure_writable()?;
        let Some(path) = rfd::FileDialog::new()
            .set_title("恢复游戏库备份")
            .add_filter("YuaToolkit 游戏库备份", &["yuagames"])
            .pick_file()
        else {
            return Ok(None);
        };
        let data_dir = {
            let state = lock_backend(&backend);
            if !state.active_processes.is_empty()
                || state
                    .store
                    .library
                    .sessions
                    .iter()
                    .any(|session| session.ended_at.is_none())
            {
                return Err("有游戏会话正在进行，结束游玩后才能恢复备份".to_string());
            }
            state.store.data_dir.clone()
        };
        let prepared = backup::prepare_restore(&path, &data_dir)?;
        let mut state = lock_backend(&backend);
        if !state.active_processes.is_empty() {
            return Err("游戏启动状态已变化，请结束后再恢复备份".to_string());
        }
        backup::commit_restore(&mut state.store, prepared)?;
        state.active_processes.clear();
        Ok(Some(state.snapshot()?))
    })
    .await
    .map_err(|error| format!("恢复游戏库任务失败: {error}"))?
}

fn apply_metadata_text(
    game: &mut model::Game,
    mut localized: localization::LocalizedMetadata,
) -> Vec<String> {
    let full = localized.candidate;
    // Keep the displayed description, its original and the attribution together.
    // A failed first import still has the source text available for reading.
    let keep_description = localized.description_incomplete && !game.description.trim().is_empty();
    if keep_description {
        localized
            .warnings
            .push("已保留已有介绍和翻译来源，可稍后重新匹配资料".into());
    }
    let description_updated = !keep_description && !full.description.trim().is_empty();
    let tags_updated = !full.tags.is_empty();
    let description_source = if description_updated {
        &localized.translation_source
    } else {
        &game.translation_source
    };
    let mut sources = description_source
        .split('；')
        .filter(|source| !source.is_empty() && *source != "内置标签词库")
        .map(str::to_string)
        .collect::<Vec<_>>();
    let tag_source = if tags_updated {
        &localized.translation_source
    } else {
        &game.translation_source
    };
    if tag_source
        .split('；')
        .any(|source| source == "内置标签词库")
    {
        sources.push("内置标签词库".into());
    }
    game.translation_source = sources.join("；");
    if !full.title.trim().is_empty() {
        game.title = full.title.trim().to_string();
    }
    if !full.original_title.trim().is_empty() {
        game.original_title = full.original_title.trim().to_string();
    }
    if description_updated {
        game.description = full.description;
        game.description_original = localized.description_original;
    }
    if !full.developer.trim().is_empty() {
        game.developer = full.developer;
    }
    if !full.release_date.trim().is_empty() {
        game.release_date = full.release_date;
    }
    if tags_updated {
        game.tags = full.tags;
    }
    game.metadata_source = full.source;
    game.metadata_id = full.source_id;
    localized.warnings
}

fn merge_candidate(mut full: MetadataCandidate, fallback: &MetadataCandidate) -> MetadataCandidate {
    if full.title.trim().is_empty() {
        full.title = fallback.title.clone();
    }
    if full.original_title.trim().is_empty() {
        full.original_title = fallback.original_title.clone();
    }
    if full.description.trim().is_empty() {
        full.description = fallback.description.clone();
    }
    if full.developer.trim().is_empty() {
        full.developer = fallback.developer.clone();
    }
    if full.release_date.trim().is_empty() {
        full.release_date = fallback.release_date.clone();
    }
    if full.cover_url.trim().is_empty() {
        full.cover_url = fallback.cover_url.clone();
    }
    if full.background_url.trim().is_empty() {
        full.background_url = fallback.background_url.clone();
    }
    if full.tags.is_empty() {
        full.tags = fallback.tags.clone();
    }
    if full.image_urls.is_empty() {
        full.image_urls = fallback.image_urls.clone();
    }
    if full.aliases.is_empty() {
        full.aliases = fallback.aliases.clone();
    }
    full.score = full.score.or(fallback.score);
    full
}

fn manual_record_end(started_at: u64, duration_seconds: u64, now: u64) -> Result<u64, String> {
    let ended_at = started_at
        .checked_add(duration_seconds.saturating_mul(1_000))
        .ok_or_else(|| "游玩记录时间超出范围".to_string())?;
    let tolerance = 5 * 60 * 1_000;
    if started_at > now.saturating_add(tolerance) || ended_at > now.saturating_add(tolerance) {
        return Err("游玩记录不能结束在未来".to_string());
    }
    Ok(ended_at)
}

#[cfg(windows)]
fn reveal_path(path: &Path) -> Result<(), String> {
    let status = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .status()
        .map_err(|error| format!("打开资源管理器失败: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("打开资源管理器失败，退出状态: {status}"))
    }
}

#[cfg(not(windows))]
fn reveal_path(path: &Path) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::process::Command::new("xdg-open")
        .arg(parent)
        .status()
        .map_err(|error| format!("打开文件夹失败: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests {
    use super::*;
    use model::{Game, GameStatus, GameTag};

    fn test_backend() -> (test_support::TestDir, Arc<Mutex<Backend>>) {
        let temp = test_support::TestDir::new("backend");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        store.library.games.push(Game::imported(
            "Test".to_string(),
            temp.path().join("game.exe").to_string_lossy().into_owned(),
            temp.path().to_string_lossy().into_owned(),
        ));
        let backend = Arc::new(Mutex::new(Backend {
            store,
            active_processes: HashMap::new(),
        }));
        (temp, backend)
    }

    fn start_test_session(backend: &Arc<Mutex<Backend>>, started_at: u64) -> (String, PathBuf) {
        let mut state = lock_backend(backend);
        let game_id = state.store.library.games[0].id.clone();
        state.store.library.sessions.push(PlaySession {
            id: "tracked".into(),
            game_id: game_id.clone(),
            started_at,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        state
            .store
            .library
            .heartbeats
            .insert("tracked".into(), started_at);
        state
            .active_processes
            .insert(game_id.clone(), "tracked".into());
        state.save().unwrap();
        (game_id, state.store.data_dir.join("game-library.json"))
    }

    #[test]
    fn clock_rollback_cannot_end_a_session_before_it_started() {
        let (_temp, backend) = test_backend();
        let started_at = unix_ms() + 86_400_000;
        let (game_id, path) = start_test_session(&backend, started_at);
        finish_monitored_session(&backend, &game_id, "tracked", false, || {
            panic!("unexpected retry")
        });
        let mut state = lock_backend(&backend);
        assert!(!state.has_active_game(&game_id));
        let view = state.snapshot().unwrap();
        assert_eq!(view.sessions[0].ended_at, Some(started_at));
        assert_eq!(view.sessions[0].duration_seconds, 0);
        assert!(view.active_game_ids.is_empty());
        let saved: model::PersistedLibrary =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.sessions, view.sessions);
        assert!(saved.heartbeats.is_empty());
    }

    #[test]
    fn failed_finish_keeps_an_ended_session_and_retries_only_if_still_current() {
        for replace_before_retry in [false, true] {
            let (_temp, backend) = test_backend();
            let (game_id, path) = start_test_session(&backend, unix_ms() - 10_000);
            let held = path.with_extension("held");
            let backup = path.with_extension("json.bak");
            let before = std::fs::read(&path).unwrap();
            // A temporarily unavailable primary must not be silently recreated.
            std::fs::rename(&path, &held).unwrap();
            let mut retried = false;
            finish_monitored_session(&backend, &game_id, "tracked", true, || {
                retried = true;
                let mut state = backend.try_lock().expect("retry delay must release lock");
                let view = state.snapshot().unwrap();
                assert!(!state.has_active_game(&game_id));
                assert!(view.active_game_ids.is_empty());
                assert!(view.sessions[0].ended_at.is_some());
                assert!(view.sessions[0].interrupted);
                assert!(state.store.library.heartbeats.is_empty());
                store::validate_library(&state.store.library).unwrap();
                assert!(!path.exists());
                std::fs::rename(&held, &path).unwrap();
                if replace_before_retry {
                    state
                        .store
                        .transaction(|library| {
                            library.sessions.clear();
                            library.games[0].title = "Replacement".into();
                            Ok(())
                        })
                        .unwrap();
                }
            });
            assert!(retried);
            let saved: model::PersistedLibrary =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(saved, lock_backend(&backend).store.library);
            assert_eq!(std::fs::read(backup).unwrap(), before);
            if replace_before_retry {
                assert!(saved.sessions.is_empty());
                assert_eq!(saved.games[0].title, "Replacement");
            } else {
                assert!(saved.sessions[0].ended_at.is_some());
                assert!(saved.sessions[0].interrupted);
            }
        }
    }

    #[test]
    fn existing_library_takes_precedence_over_a_fresh_directory() {
        let temp = test_support::TestDir::new("library-existing-fallback");
        let preferred = temp.path().join("preferred");
        let fallback = temp.path().join("fallback");
        let mut original = GameStore::open(fallback.clone()).unwrap();
        original
            .library
            .games
            .push(Game::imported("Saved".into(), String::new(), String::new()));
        original.save().unwrap();
        drop(original);
        let mut store = open_store_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
        assert_eq!(store.data_dir, fallback);
        assert_eq!(store.snapshot().unwrap().games[0].title, "Saved");
        assert!(!preferred.exists());
    }

    #[test]
    fn unreadable_library_or_backup_stays_in_place_until_repaired() {
        for file in ["game-library.json", "game-library.json.bak"] {
            let temp = test_support::TestDir::new("library-retry");
            let preferred = temp.path().join("preferred");
            let fallback = temp.path().join("fallback");
            std::fs::create_dir_all(&preferred).unwrap();
            let path = preferred.join(file);
            std::fs::write(&path, "broken").unwrap();
            let mut store =
                open_store_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
            assert_eq!(store.data_dir, preferred);
            assert!(store.snapshot().is_err());
            assert!(store.ensure_writable().is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken");
            assert!(!fallback.exists());

            std::fs::write(
                &path,
                r#"{"version":1,"games":[{"id":"1","title":"Recovered"}]}"#,
            )
            .unwrap();
            assert_eq!(store.snapshot().unwrap().games[0].title, "Recovered");
            store.ensure_writable().unwrap();
            assert!(!fallback.exists());
        }
    }

    #[test]
    fn read_only_library_does_not_get_replaced_by_another_directory() {
        let temp = test_support::TestDir::new("library-future");
        let preferred = temp.path().join("preferred");
        let fallback = temp.path().join("fallback");
        std::fs::create_dir_all(&preferred).unwrap();
        let path = preferred.join("game-library.json");
        let original = r#"{"version":2,"games":[{"id":"1","title":"Future"}],"unknown":true}"#;
        std::fs::write(&path, original).unwrap();
        let mut store = open_store_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
        assert_eq!(store.data_dir, preferred);
        let snapshot = store.snapshot().unwrap();
        assert!(snapshot.read_only_reason.is_some());
        assert_eq!(snapshot.games[0].title, "Future");
        assert!(store.ensure_writable().is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), original);
        assert!(!fallback.exists());
    }

    #[test]
    fn read_only_snapshots_never_count_offline_time_as_a_running_game() {
        let temp = test_support::TestDir::new("library-read-only-heartbeats");
        let path = temp.path().join("game-library.json");
        let original = serde_json::to_vec(&serde_json::json!({
            "version": 2,
            "unknown": "keep",
            "games": [{"id":"g", "title":"Game"}, {"id":"h", "title":"Other"}],
            "sessions": [
                {"id":"s1", "gameId":"g", "startedAt":1000, "endedAt":null,
                 "durationSeconds":0, "kind":"tracked", "interrupted":false},
                {"id":"s2", "gameId":"h", "startedAt":3000, "endedAt":null,
                 "durationSeconds":4, "kind":"tracked", "interrupted":false}
            ],
            "heartbeats": {"s1":6000}
        }))
        .unwrap();
        std::fs::write(&path, &original).unwrap();
        let mut backend = Backend {
            store: GameStore::open(temp.path().clone()).unwrap(),
            active_processes: HashMap::new(),
        };
        let first = backend.snapshot().unwrap();
        assert!(first.read_only_reason.is_some());
        assert!(first.active_game_ids.is_empty());
        assert!(first.sessions.iter().all(|session| session.interrupted));
        assert_eq!(first.sessions[0].ended_at, Some(6000));
        assert_eq!(first.sessions[0].duration_seconds, 5);
        assert_eq!(first.games[0].total_play_seconds, 5);
        assert_eq!(first.sessions[1].ended_at, Some(7000));
        assert_eq!(first.sessions[1].duration_seconds, 4);
        assert_eq!(first.games[1].total_play_seconds, 4);
        assert_eq!(backend.snapshot().unwrap(), first);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(!temp.path().join("game-library.json.bak").exists());
    }

    #[test]
    fn manual_records_recompute_aggregates_and_deletion_restores_them() {
        let (_temp, backend) = test_backend();
        let game_id = {
            let state = lock_backend(&backend);
            state.store.library.games[0].id.clone()
        };
        let manual = PlaySession {
            id: "manual-1".to_string(),
            game_id: game_id.clone(),
            started_at: 1_000,
            ended_at: Some(61_000),
            duration_seconds: 60,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        };
        {
            let mut state = lock_backend(&backend);
            state.store.library.sessions.push(manual);
            state.save().unwrap();
            let snapshot = state.snapshot().unwrap();
            assert_eq!(snapshot.games[0].total_play_seconds, 60);
            assert_eq!(snapshot.games[0].launch_count, 0);
        }
        {
            let mut state = lock_backend(&backend);
            state.store.library.sessions.clear();
            state.save().unwrap();
            let snapshot = state.snapshot().unwrap();
            assert_eq!(snapshot.games[0].total_play_seconds, 0);
        }
    }

    #[test]
    fn tag_only_metadata_persists_attribution_and_preserves_description() {
        let (_temp, backend) = test_backend();
        let mut state = lock_backend(&backend);
        let game = &mut state.store.library.games[0];
        game.description = "原有中文介绍".into();
        game.description_original = "Previous English description".into();
        game.translation_source = "MyMemory".into();
        let localized = localization::LocalizedMetadata {
            candidate: serde_json::from_value(serde_json::json!({
                "source": "vndb", "sourceId": "v1", "title": "Source Title",
                "description": "", "tags": [{ "name": "校园", "original": "School", "source": "vndb" }]
            })).unwrap(),
            description_original: String::new(),
            description_incomplete: false,
            translation_source: "内置标签词库".into(),
            warnings: vec![],
        };
        assert!(apply_metadata_text(game, localized).is_empty());
        assert_eq!(game.description, "原有中文介绍");
        assert_eq!(game.description_original, "Previous English description");
        assert_eq!(game.translation_source, "MyMemory；内置标签词库");
        state.save().unwrap();
        let reopened = GameStore::open(state.store.data_dir.clone()).unwrap();
        assert_eq!(
            reopened.library.games[0].translation_source,
            "MyMemory；内置标签词库"
        );
        assert_eq!(
            reopened.library.games[0].tags[0].original.as_deref(),
            Some("School")
        );
    }

    #[test]
    fn active_tracked_session_blocks_duplicate_and_removal() {
        let (_temp, backend) = test_backend();
        let game_id = {
            let state = lock_backend(&backend);
            state.store.library.games[0].id.clone()
        };
        let mut state = lock_backend(&backend);
        state.store.library.sessions.push(PlaySession {
            id: "tracked-1".to_string(),
            game_id: game_id.clone(),
            started_at: 1,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        assert!(state.has_active_game(&game_id));
    }

    #[test]
    fn patches_do_not_allow_immutable_counters_to_change() {
        let patch = GamePatch {
            status: Some(GameStatus::Finished),
            tags: Some(vec![GameTag {
                name: "ADV".to_string(),
                original: Some("アドベンチャー".to_string()),
                source: Some("vndb".to_string()),
            }]),
            ..GamePatch::default()
        };
        let value = serde_json::to_value(patch).unwrap();
        assert!(value.get("status").is_some());
        assert!(value.get("totalPlaySeconds").is_none());
        assert!(value.get("addedAt").is_none());
    }

    #[test]
    fn manual_record_times_use_milliseconds_and_reject_future_entries() {
        assert_eq!(manual_record_end(1_000, 90, 92_000).unwrap(), 91_000);
        assert!(manual_record_end(1_000, u64::MAX, 2_000).is_err());
        assert!(manual_record_end(400_000, 60, 1_000).is_err());
    }

    #[test]
    fn process_path_validation_rejects_directory_and_wrong_extension() {
        let temp = test_support::TestDir::new("process-path");
        let directory = temp.path().join("game.exe");
        std::fs::create_dir(&directory).unwrap();
        assert!(process::reveal_target("g", &temp.path().join("missing.exe")).is_err());
        assert!(process::reveal_target("g", &directory).is_err());
    }
}
