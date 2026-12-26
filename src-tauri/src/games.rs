mod art;
mod backup;
mod changes;
mod heartbeat;
mod import;
mod localization;
mod metadata;
mod metadata_task;
mod model;
mod process;
mod queue;
mod revision;
mod service;
mod store;
mod tasks;

#[cfg(test)]
use metadata_task::apply_metadata_text;
pub use model::{
    GamePatch, ImportResult, LibrarySnapshot, MetadataCandidate, MetadataSearchResult,
};
pub use queue::GameState;
#[cfg(test)]
mod test_support;

use service::LibraryService;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

pub(crate) fn initialize(app: &AppHandle, fallback: Option<PathBuf>) -> Result<GameState, String> {
    let mut candidates: Vec<PathBuf> = app.path().app_data_dir().into_iter().collect();
    candidates.extend(fallback);
    GameState::start(store::GameStore::open_candidates(candidates)?)
}

async fn task<T: Send + 'static>(
    state: State<'_, GameState>,
    operation: impl FnOnce(GameState) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || operation(service))
        .await
        .map_err(|error| format!("游戏库任务失败: {error}"))?
}

#[tauri::command]
pub async fn get_game_library(
    state: State<'_, GameState>,
    since_revision: Option<u64>,
) -> Result<Option<LibrarySnapshot>, String> {
    task(state, move |service| {
        service.run(move |library| library.poll(since_revision))
    })
    .await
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
    task(state, move |service| service.import(paths, scan_folders)).await
}

#[tauri::command]
pub async fn update_game(
    state: State<'_, GameState>,
    id: String,
    patch: GamePatch,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| {
        let patch = changes::validate(patch)?;
        service.run(move |library| library.update(&id, patch))
    })
    .await
}

#[tauri::command]
pub async fn remove_game(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| {
        service.run(move |library| library.remove(&id))
    })
    .await
}

#[tauri::command]
pub async fn search_game_metadata(
    state: State<'_, GameState>,
    query: String,
    source: String,
    game_id: Option<String>,
) -> Result<MetadataSearchResult, String> {
    task(state, move |service| service.search(game_id, query, source)).await
}

#[tauri::command]
pub async fn search_import_game_metadata(
    state: State<'_, GameState>,
    id: String,
) -> Result<MetadataSearchResult, String> {
    task(state, move |service| service.search_import(id)).await
}

#[tauri::command]
pub async fn apply_game_metadata(
    state: State<'_, GameState>,
    id: String,
    candidate: MetadataCandidate,
    expected_revision: u64,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| {
        service.apply_metadata(id, expected_revision, candidate)
    })
    .await
}

#[tauri::command]
pub async fn pick_game_image(
    state: State<'_, GameState>,
    id: String,
    kind: String,
) -> Result<Option<LibrarySnapshot>, String> {
    task(state, move |service| {
        let title = if kind == "cover" {
            "选择游戏封面"
        } else {
            "选择游戏背景"
        };
        service.select_image(id, kind, || {
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
                .pick_file()
        })
    })
    .await
}

#[tauri::command]
pub async fn launch_game(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| process::launch(service, id)).await
}

#[tauri::command]
pub async fn reveal_game(state: State<'_, GameState>, id: String) -> Result<(), String> {
    task(state, move |service| {
        let game = id.clone();
        let executable = service.run(move |library| library.executable(&game))?;
        reveal_path(&process::reveal_target(&id, &executable)?)
    })
    .await
}

#[tauri::command]
pub async fn add_play_record(
    state: State<'_, GameState>,
    game_id: String,
    started_at: u64,
    duration_seconds: u64,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| {
        service.run(move |library| library.add_record(game_id, started_at, duration_seconds))
    })
    .await
}

#[tauri::command]
pub async fn delete_play_record(
    state: State<'_, GameState>,
    id: String,
) -> Result<LibrarySnapshot, String> {
    task(state, move |service| {
        service.run(move |library| library.delete_record(&id))
    })
    .await
}

#[tauri::command]
pub async fn export_game_library(state: State<'_, GameState>) -> Result<bool, String> {
    task(state, |service| {
        service.run(LibraryService::writable)?;
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出游戏库备份")
            .add_filter("YuaToolkit 游戏库备份", &["yuagames"])
            .set_file_name("yuagames-library.yuagames")
            .save_file()
        else {
            return Ok(false);
        };
        let plan = service.run(LibraryService::export)?;
        plan.write(&path)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn import_game_library(
    state: State<'_, GameState>,
) -> Result<Option<LibrarySnapshot>, String> {
    task(state, |service| {
        let (data_dir, revision) = service.run(LibraryService::begin_restore)?;
        let Some(path) = rfd::FileDialog::new()
            .set_title("恢复游戏库备份")
            .add_filter("YuaToolkit 游戏库备份", &["yuagames"])
            .pick_file()
        else {
            return Ok(None);
        };
        let prepared = backup::prepare_restore(&path, &data_dir)?;
        service
            .run(move |library| library.restore(revision, prepared))
            .map(Some)
    })
    .await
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
