// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod games;
mod tools;

use games::{
    add_play_record, apply_game_metadata, delete_play_record, export_game_library,
    get_game_library, import_game_library, import_games, launch_game, pick_game_files,
    pick_game_folder, pick_game_image, remove_game, reveal_game, search_game_metadata,
    search_import_game_metadata, update_game,
};
use std::{
    fmt::Display,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

use tools::ToolRoot;

/// 收集工具根目录，按优先级排序：
/// 1. 用户目录（%APPDATA%/com.yuToolkit.app/tools）—— 用户自己丢的工具，可覆盖同名内置工具
/// 2. 应用资源目录（打包后随应用分发）
/// 3. 可执行文件同级 tools/
/// 4. 开发环境下回退到项目根目录的 tools/
fn tool_roots(app: &AppHandle) -> Vec<ToolRoot> {
    let resolver = app.path();
    let user_tools = resolver.app_data_dir().ok().map(|dir| dir.join("tools"));
    // v1 安装包中的 ../tools 会映射到资源目录的 _up_/tools。
    let resource_tools = resolver
        .resolve("../tools", tauri::path::BaseDirectory::Resource)
        .ok();
    let exe_tools = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.join("tools")));

    #[cfg(debug_assertions)]
    let dev_tools = Some(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tools"),
    );
    #[cfg(not(debug_assertions))]
    let dev_tools = None;

    tool_roots_from_candidates(user_tools, resource_tools, exe_tools, dev_tools)
}

fn tool_roots_from_candidates(
    user_tools: Option<PathBuf>,
    resource_tools: Option<PathBuf>,
    exe_tools: Option<PathBuf>,
    dev_tools: Option<PathBuf>,
) -> Vec<ToolRoot> {
    let mut roots = Vec::new();
    push_tool_root(&mut roots, user_tools, "user");
    push_tool_root(&mut roots, resource_tools, "builtin");
    push_tool_root(&mut roots, exe_tools, "builtin");
    push_tool_root(&mut roots, dev_tools, "builtin");
    roots
}

fn push_tool_root(roots: &mut Vec<ToolRoot>, path: Option<PathBuf>, source: &'static str) {
    let Some(path) = path else {
        return;
    };
    let key = path.canonicalize().unwrap_or_else(|_| path.clone());
    if roots.iter().any(|root| {
        root.path
            .canonicalize()
            .unwrap_or_else(|_| root.path.clone())
            == key
    }) {
        return;
    }
    roots.push(ToolRoot { path, source });
}

fn allow_icon_paths<'a, F, E>(paths: impl IntoIterator<Item = &'a str>, mut allow_file: F)
where
    F: FnMut(&Path) -> Result<(), E>,
    E: Display,
{
    for raw_path in paths {
        let path = Path::new(raw_path);
        if let Err(error) = allow_file(path) {
            eprintln!(
                "[YuaToolkit] 放行工具图标失败 {}: {}",
                path.display(),
                error
            );
        }
    }
}

#[tauri::command]
async fn list_tools(app: AppHandle) -> Result<Vec<tools::Tool>, String> {
    let roots = tool_roots(&app);
    let found = tauri::async_runtime::spawn_blocking(move || tools::scan(&roots))
        .await
        .map_err(|error| format!("扫描工具任务失败: {}", error))?;

    let scope = app.asset_protocol_scope();
    allow_icon_paths(
        found.iter().filter_map(|tool| tool.icon_path.as_deref()),
        |path| scope.allow_file(path),
    );
    Ok(found)
}

#[tauri::command]
async fn launch_tool(app: AppHandle, id: String, revision: String) -> Result<(), String> {
    let roots = tool_roots(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let tool = tools::resolve(&roots, &id, &revision)?;
        tools::launch(&tool)
    })
    .await
    .map_err(|error| format!("启动工具任务失败: {}", error))?
}

/// 打开工具所在文件夹（右键菜单用）
#[tauri::command]
async fn reveal_tool(app: AppHandle, id: String, revision: String) -> Result<(), String> {
    let roots = tool_roots(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let tool = tools::resolve(&roots, &id, &revision)?;
        tools::reveal(std::path::Path::new(&tool.dir))
    })
    .await
    .map_err(|error| format!("打开工具目录任务失败: {}", error))?
}

/// 打开用户工具目录，方便用户往里面添加工具
#[tauri::command]
async fn open_tools_dir(app: AppHandle) -> Result<(), String> {
    let target = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("tools"))
        .map_err(|error| format!("无法确定用户工具目录: {error}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&target).map_err(|e| format!("创建目录失败: {}", e))?;
        tools::reveal(&target)
    })
    .await
    .map_err(|error| format!("打开用户工具目录任务失败: {}", error))?
}

/// WebView2 需要往 `%LOCALAPPDATA%\<identifier>\EBWebView` 写数据。
/// Tauri 在创建窗口前会自己 create_dir_all 这个目录，一旦失败整个应用就会 panic，
/// 而错误信息只有一句 `Io(PermissionDenied)`，完全看不出是哪个路径出的问题。
/// 挑一个能真正写入的 WebView2 数据目录。
///
/// Tauri 默认会用 `%LOCALAPPDATA%\<identifier>`，并在建不了的时候直接 panic
/// （错误只有一句 `Io(PermissionDenied)`，看不出是哪个路径）。
/// 但有些机器/安全策略下，普通程序无权在 AppData 建目录，
/// 所以这里按顺序试几个位置，谁先建成功就用谁。
fn webview_data_candidates(
    identifier: &str,
    local_app_data: Option<&Path>,
    exe_dir: Option<&Path>,
    current_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if !identifier.is_empty() {
        if let Some(local_app_data) = local_app_data {
            candidates.push(local_app_data.join(identifier));
        }
    }
    if let Some(exe_dir) = exe_dir {
        candidates.push(exe_dir.join("webview-data"));
    }
    if let Some(current_dir) = current_dir {
        candidates.push(current_dir.join("webview-data"));
    }

    let mut unique = Vec::new();
    for candidate in candidates {
        if !unique.contains(&candidate) {
            unique.push(candidate);
        }
    }
    unique
}

fn resolve_webview_data_dir(identifier: &str) -> Result<PathBuf, String> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let current_dir = std::env::current_dir().ok();
    let candidates = webview_data_candidates(
        identifier,
        local_app_data.as_deref(),
        exe_dir.as_deref(),
        current_dir.as_deref(),
    );
    resolve_webview_data_dir_from_candidates(candidates)
}

fn resolve_webview_data_dir_from_candidates(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Result<PathBuf, String> {
    let mut failures = Vec::new();
    for dir in candidates {
        match ensure_writable_webview_dir(&dir) {
            Ok(()) => {
                println!("[YuaToolkit] WebView2 数据目录: {}", dir.display());
                return Ok(dir);
            }
            Err(error) => {
                println!("[YuaToolkit] 无法使用 WebView2 候选目录: {}", error);
                failures.push(error);
            }
        }
    }

    if failures.is_empty() {
        return Err("没有可用的 WebView2 数据目录候选".to_string());
    }
    Err(format!(
        "没有可写的 WebView2 数据目录:\n{}",
        failures.join("\n")
    ))
}

fn ensure_writable_webview_dir(dir: &Path) -> Result<(), String> {
    match fs::metadata(dir) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(format!("候选路径存在但不是目录: {}", dir.display()));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|error| path_error("创建目录", dir, error))?;
        }
        Err(error) => return Err(path_error("检查目录", dir, error)),
    }

    let metadata = fs::metadata(dir).map_err(|error| path_error("再次检查目录", dir, error))?;
    if !metadata.is_dir() {
        return Err(format!("候选路径不是目录: {}", dir.display()));
    }

    write_probe(dir)
}

fn write_probe(dir: &Path) -> Result<(), String> {
    static PROBE_COUNTER: AtomicU64 = AtomicU64::new(0);
    let sequence = PROBE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let probe_path = dir.join(format!(
        ".yua-toolkit-write-probe-{}-{}-{}",
        std::process::id(),
        timestamp,
        sequence
    ));

    let mut probe = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|error| path_error("创建写入探针", &probe_path, error))?;
    let write_result = probe
        .write_all(b"YuaToolkit WebView2 write probe\n")
        .and_then(|_| probe.sync_all());
    drop(probe);
    let cleanup_result = fs::remove_file(&probe_path);

    if let Err(error) = write_result {
        let _ = fs::remove_file(&probe_path);
        return Err(path_error("写入探针", &probe_path, error));
    }
    cleanup_result.map_err(|error| path_error("清理写入探针", &probe_path, error))
}

fn path_error(action: &str, path: &Path, error: std::io::Error) -> String {
    format!(
        "{} {} 失败: {} (os error {:?})",
        action,
        path.display(),
        error,
        error.raw_os_error()
    )
}

fn main() {
    let context = tauri::generate_context!();
    let data_dir = match resolve_webview_data_dir(&context.config().identifier) {
        Ok(dir) => Some(dir),
        Err(error) => {
            eprintln!("[YuaToolkit] WebView2 数据目录解析失败: {}", error);
            None
        }
    };

    tauri::Builder::default()
        .setup(move |app| {
            // 首次运行时创建用户工具目录（失败不致命，只是用户得自己建）
            if let Ok(dir) = app.path().app_data_dir() {
                if let Err(e) = std::fs::create_dir_all(dir.join("tools")) {
                    println!("[YuaToolkit] 用户工具目录创建失败（不影响启动）: {}", e);
                }
            }

            let app_handle = app.handle();
            let game_state = games::initialize(
                app_handle,
                data_dir.as_ref().map(|dir| dir.join("game-data")),
            )?;
            let managed_art_dir = game_state.managed_art_dir();
            app_handle
                .asset_protocol_scope()
                .allow_directory(&managed_art_dir, true)
                .map_err(|error| format!("允许访问游戏图片缓存失败: {error}"))?;
            app.manage(game_state);

            // 手动建窗口：配置里的 windows 数组已清空，
            // 这样才能把 WebView2 的数据目录指到我们挑好的位置。
            let mut builder = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("YuaToolkit")
            .inner_size(1200.0, 800.0)
            .min_inner_size(800.0, 600.0)
            .resizable(true);

            // 与 v1 的 https://tauri.localhost 同源，保留已写入的 localStorage 偏好。
            #[cfg(windows)]
            {
                builder = builder.use_https_scheme(true);
            }

            if let Some(dir) = &data_dir {
                builder = builder.data_directory(dir.clone());
            }

            if let Err(e) = builder.build() {
                println!("[YuaToolkit] 创建窗口失败: {}", e);
                return Err(Box::new(e) as Box<dyn std::error::Error>);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tools,
            launch_tool,
            reveal_tool,
            open_tools_dir,
            get_game_library,
            pick_game_files,
            pick_game_folder,
            import_games,
            update_game,
            remove_game,
            search_game_metadata,
            search_import_game_metadata,
            apply_game_metadata,
            pick_game_image,
            launch_game,
            reveal_game,
            add_play_record,
            delete_play_record,
            export_game_library,
            import_game_library
        ])
        .run(context)
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            let sequence = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target/yua-toolkit-tests")
                .join(format!("{}-{}-{}", name, std::process::id(), sequence));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn desktop_commands_only_allow_the_local_main_window() {
        use tauri::ipc::Origin;

        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let authority = context.runtime_authority_mut();
        let remote = Origin::Remote {
            url: "https://example.invalid/".parse().unwrap(),
        };
        let permissions: serde_json::Value =
            serde_json::from_str(include_str!("../permissions/workbench.json")).unwrap();
        for group in permissions["permission"].as_array().unwrap() {
            for command in group["commands"]["allow"].as_array().unwrap() {
                let name = command.as_str().unwrap();
                let allowed = |window, origin| {
                    authority
                        .resolve_access(name, window, window, origin)
                        .is_some()
                };
                assert!(allowed("main", &Origin::Local), "{name}");
                assert!(!allowed("other", &Origin::Local), "{name}");
                assert!(!allowed("main", &remote), "{name}");
            }
        }
        assert!(authority
            .resolve_access("plugin:window|create", "main", "main", &Origin::Local)
            .is_none());
    }

    #[test]
    fn resource_parent_path_maps_to_up_folder() {
        let mapped = tauri::utils::resources::resource_relpath(Path::new("../tools"));
        assert_eq!(mapped, PathBuf::from("_up_").join("tools"));
    }

    #[test]
    fn tool_roots_preserve_priority_and_sources() {
        let roots = tool_roots_from_candidates(
            Some(PathBuf::from("user-tools")),
            Some(PathBuf::from("resource-tools")),
            Some(PathBuf::from("exe-tools")),
            Some(PathBuf::from("dev-tools")),
        );

        assert_eq!(
            roots,
            vec![
                ToolRoot {
                    path: PathBuf::from("user-tools"),
                    source: "user",
                },
                ToolRoot {
                    path: PathBuf::from("resource-tools"),
                    source: "builtin",
                },
                ToolRoot {
                    path: PathBuf::from("exe-tools"),
                    source: "builtin",
                },
                ToolRoot {
                    path: PathBuf::from("dev-tools"),
                    source: "builtin",
                },
            ]
        );
    }

    #[test]
    fn tool_roots_keep_user_source_when_paths_duplicate() {
        let roots = tool_roots_from_candidates(
            Some(PathBuf::from("shared-tools")),
            Some(PathBuf::from("shared-tools")),
            None,
            None,
        );

        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].source, "user");
    }

    #[test]
    fn icon_registration_continues_after_error() {
        let calls = AtomicUsize::new(0);
        allow_icon_paths(["first.png", "broken.png", "last.png"], |path| {
            calls.fetch_add(1, Ordering::Relaxed);
            if path.file_name() == Some(std::ffi::OsStr::new("broken.png")) {
                Err("测试注册错误")
            } else {
                Ok(())
            }
        });

        assert_eq!(calls.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn webview_candidates_skip_file_and_probe_cleanup() {
        let test_dir = TestDir::new("webview-fallback");
        let file_candidate = test_dir.path.join("occupied");
        let writable_candidate = test_dir.path.join("portable").join("webview-data");
        fs::write(&file_candidate, b"keep-existing-file").unwrap();

        let resolved = resolve_webview_data_dir_from_candidates([
            file_candidate.clone(),
            writable_candidate.clone(),
        ])
        .unwrap();

        assert_eq!(resolved, writable_candidate);
        assert_eq!(fs::read(&file_candidate).unwrap(), b"keep-existing-file");
        assert_eq!(fs::read_dir(&resolved).unwrap().count(), 0);
    }

    #[test]
    fn webview_failure_identifies_invalid_candidate() {
        let test_dir = TestDir::new("webview-errors");
        let file_candidate = test_dir.path.join("occupied");
        fs::write(&file_candidate, b"keep").unwrap();

        let error = resolve_webview_data_dir_from_candidates([file_candidate.clone()]).unwrap_err();

        assert!(error.contains(&file_candidate.display().to_string()));
        assert!(error.contains("不是目录"));
        assert_eq!(fs::read(&file_candidate).unwrap(), b"keep");
    }
}
