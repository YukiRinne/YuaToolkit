use serde::{Deserialize, Serialize};
mod registry;
pub(crate) use registry::{resolve, scan, ToolRoot};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

/// tool.json 的反序列化结构。所有字段都可选，缺省时用合理默认值兜底。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ToolManifest {
    pub id: Option<String>,
    pub name: Option<String>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub icon: Option<String>,
    pub executable: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, rename = "runAsAdmin")]
    pub run_as_admin: bool,
    #[serde(default, rename = "workingDir")]
    pub working_dir: Option<String>,
    #[serde(default, rename = "localTemp")]
    pub local_temp: bool,
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// 传给前端的工具条目。
#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    pub id: String,
    /// Identifies this specific scan result, including the resolved executable.
    pub revision: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub version: String,
    /// 原始 icon 字段。可能是相对文件名，也可能是 emoji / 短文本。
    pub icon: String,
    /// icon 指向真实文件时的绝对路径（供前端用 asset 协议加载）。
    pub icon_path: Option<String>,
    pub executable: String,
    pub args: Vec<String>,
    pub run_as_admin: bool,
    pub working_dir: String,
    pub dir: String,
    /// "user" 或 "builtin"，用于在界面上区分来源。
    pub source: String,
    /// 可执行文件是否存在。不存在时前端显示为「未安装」。
    pub available: bool,
    /// 缺失的东西，便于给用户明确提示。
    pub missing: Vec<String>,
    /// 为普通启动的工具设置独立 TEMP/TMP；不作为界面数据返回。
    #[serde(skip)]
    local_temp: bool,
}

fn fallback_if_blank(value: Option<String>, fallback: &str) -> String {
    value
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn resolve_executable(dir: &Path, executable: &str) -> PathBuf {
    let path = PathBuf::from(executable);
    if path.is_absolute() {
        path
    } else {
        dir.join(path)
    }
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        std::fs::metadata(path)
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }

    #[cfg(not(unix))]
    {
        true
    }
}

fn parse_manifest(dir: &Path, source: &str) -> Option<Tool> {
    let manifest_path = dir.join("tool.json");
    let text = std::fs::read_to_string(&manifest_path).ok()?;
    let m: ToolManifest = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("[YuaToolkit] 解析失败 {}: {}", manifest_path.display(), e);
            return None;
        }
    };

    if m.enabled == Some(false) {
        return None;
    }

    let folder_name = dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let id = fallback_if_blank(m.id.clone(), &folder_name);
    let name = fallback_if_blank(m.name.clone(), &folder_name);
    let executable = m.executable.clone().unwrap_or_default();

    // 工作目录：默认就是工具自己的文件夹
    let working_dir = match m.working_dir.as_deref() {
        Some(w) if !w.trim().is_empty() && w != "." => {
            let p = PathBuf::from(w);
            if p.is_absolute() {
                p
            } else {
                dir.join(p)
            }
        }
        _ => dir.to_path_buf(),
    };

    let mut missing: Vec<String> = Vec::new();
    let exe_path = if executable.trim().is_empty() {
        missing.push("tool.json 未指定 executable".to_string());
        None
    } else {
        let full = resolve_executable(dir, &executable);
        if is_executable_file(&full) {
            Some(full)
        } else {
            missing.push(format!("程序文件不存在或不可执行: {}", executable));
            None
        }
    };

    if !working_dir.is_dir() {
        missing.push(format!("工作目录不存在: {}", working_dir.to_string_lossy()));
    }

    // icon 解析：优先当作工具目录下的文件名，找不到就当文本/emoji 用
    let (icon, icon_path) = match m.icon.as_deref() {
        Some(raw) if !raw.is_empty() => {
            let candidate = dir.join(raw);
            if candidate.is_file()
                && candidate
                    .canonicalize()
                    .is_ok_and(|icon| dir.canonicalize().is_ok_and(|root| icon.starts_with(root)))
            {
                (
                    raw.to_string(),
                    Some(candidate.to_string_lossy().to_string()),
                )
            } else {
                (raw.to_string(), None)
            }
        }
        _ => (String::new(), None),
    };

    Some(Tool {
        id,
        revision: String::new(),
        name,
        category: fallback_if_blank(m.category.clone(), "其他"),
        description: m.description.clone().unwrap_or_default(),
        version: m.version.clone().unwrap_or_default(),
        icon,
        icon_path,
        executable,
        args: m.args.clone(),
        run_as_admin: m.run_as_admin,
        working_dir: working_dir.to_string_lossy().to_string(),
        dir: dir.to_string_lossy().to_string(),
        source: source.to_string(),
        available: exe_path.is_some() && missing.is_empty(),
        missing,
        local_temp: m.local_temp,
    })
}

fn validate_launch(tool: &Tool) -> Result<(PathBuf, PathBuf), String> {
    if tool.executable.trim().is_empty() {
        return Err("tool.json 未指定 executable".to_string());
    }

    let dir = PathBuf::from(&tool.dir);
    let executable = resolve_executable(&dir, &tool.executable);
    if !is_executable_file(&executable) {
        return Err(format!(
            "程序文件不存在或不可执行: {}",
            executable.display()
        ));
    }

    let working_dir = PathBuf::from(&tool.working_dir);
    if !working_dir.is_dir() {
        return Err(format!("工作目录不存在: {}", working_dir.display()));
    }

    Ok((executable, working_dir))
}

fn spawn_detached(mut command: std::process::Command) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut child = command.spawn()?;

    #[cfg(not(windows))]
    {
        // 桌面应用通常不会主动 wait，后台线程负责回收 Unix 子进程。
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }

    #[cfg(windows)]
    {
        drop(child);
    }

    Ok(())
}

/// 启动工具进程。
pub fn launch(tool: &Tool) -> Result<(), String> {
    if !tool.available {
        return Err(tool
            .missing
            .first()
            .cloned()
            .unwrap_or_else(|| "工具不可用".to_string()));
    }

    let (exe, working_dir) = validate_launch(tool)?;

    if tool.local_temp && tool.run_as_admin {
        return Err("localTemp 仅支持普通启动，请关闭 runAsAdmin".to_string());
    }

    if tool.run_as_admin {
        #[cfg(windows)]
        {
            return windows_launch::launch_elevated(&exe, &working_dir, &tool.args);
        }
        #[cfg(not(windows))]
        {
            // 非 Windows 平台忽略提权标记，按普通方式启动
        }
    }

    let mut command = std::process::Command::new(&exe);
    command.args(&tool.args).current_dir(&working_dir);

    if tool.local_temp {
        let local_temp = Path::new(&tool.dir).join(".runtime-temp");
        let local_temp = if local_temp.is_absolute() {
            local_temp
        } else {
            std::env::current_dir()
                .map_err(|error| format!("无法解析工具临时目录: {}", error))?
                .join(local_temp)
        };
        std::fs::create_dir_all(&local_temp)
            .map_err(|error| format!("无法创建工具临时目录 {}: {}", local_temp.display(), error))?;
        command.env("TEMP", &local_temp).env("TMP", &local_temp);
    }

    spawn_detached(command).map_err(|e| format!("启动失败: {}", e))?;

    Ok(())
}

/// 在文件管理器中打开某个路径。
pub fn reveal(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("路径不存在: {}", path.display()));
    }
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("explorer");
        command.arg(path);
        spawn_detached(command).map_err(|e| format!("打开目录失败: {}", e))
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("open");
        command.arg(path);
        spawn_detached(command).map_err(|e| format!("打开目录失败: {}", e))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(path);
        spawn_detached(command).map_err(|e| format!("打开目录失败: {}", e))
    }
}

#[cfg(windows)]
mod windows_launch {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, SetLastError, HANDLE, RPC_E_CHANGED_MODE};
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        SHELLEXECUTEINFOW_0,
    };

    const SW_SHOWNORMAL: i32 = 1;
    const ERROR_CANCELLED: i32 = 1223;
    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;

    struct ComApartment {
        should_uninitialize: bool,
    }

    impl ComApartment {
        fn initialize() -> Result<Self, String> {
            let result = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED) };
            match result {
                S_OK | S_FALSE => Ok(Self {
                    should_uninitialize: true,
                }),
                // 当前线程已经以 MTA 初始化时仍然满足 ShellExecuteEx 的 COM 要求。
                RPC_E_CHANGED_MODE => Ok(Self {
                    should_uninitialize: false,
                }),
                _ => Err(format!(
                    "提权启动失败: COM 初始化错误 0x{:08X}",
                    result as u32
                )),
            }
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            if self.should_uninitialize {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct OwnedProcessHandle(HANDLE);

    impl Drop for OwnedProcessHandle {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    fn wide_nul(value: &OsStr, label: &str) -> Result<Vec<u16>, String> {
        let mut wide = value.encode_wide().collect::<Vec<_>>();
        if wide.contains(&0) {
            return Err(format!("{}包含 NUL 字符", label));
        }
        wide.push(0);
        Ok(wide)
    }

    fn push_backslashes(output: &mut String, count: usize) {
        for _ in 0..count {
            output.push('\\');
        }
    }

    fn quote_argument(argument: &str) -> Result<String, String> {
        if argument.contains('\0') {
            return Err("启动参数包含 NUL 字符".to_string());
        }
        if argument.is_empty() {
            return Ok("\"\"".to_string());
        }
        if !argument
            .chars()
            .any(|ch| ch == '"' || ch.is_ascii_whitespace())
        {
            return Ok(argument.to_string());
        }

        let mut quoted = String::with_capacity(argument.len() + 2);
        quoted.push('"');
        let mut backslashes = 0;
        for ch in argument.chars() {
            match ch {
                '\\' => {
                    quoted.push('\\');
                    backslashes += 1;
                }
                '"' => {
                    push_backslashes(&mut quoted, backslashes + 1);
                    quoted.push('"');
                    backslashes = 0;
                }
                _ => {
                    quoted.push(ch);
                    backslashes = 0;
                }
            }
        }
        push_backslashes(&mut quoted, backslashes);
        quoted.push('"');
        Ok(quoted)
    }

    fn command_line(arguments: &[String]) -> Result<String, String> {
        arguments
            .iter()
            .map(|argument| quote_argument(argument))
            .collect::<Result<Vec<_>, _>>()
            .map(|arguments| arguments.join(" "))
    }

    fn format_launch_error(error: io::Error) -> String {
        match error.raw_os_error() {
            Some(ERROR_CANCELLED) => "已取消管理员权限请求".to_string(),
            Some(0) | None => "提权启动失败: 系统未返回错误详情".to_string(),
            _ => format!("提权启动失败: {}", error),
        }
    }

    pub(super) fn launch_elevated(
        executable: &Path,
        working_dir: &Path,
        arguments: &[String],
    ) -> Result<(), String> {
        let executable = wide_nul(executable.as_os_str(), "程序路径")?;
        let working_dir = wide_nul(working_dir.as_os_str(), "工作目录")?;
        let verb = "runas\0".encode_utf16().collect::<Vec<_>>();
        let parameters = if arguments.is_empty() {
            None
        } else {
            Some(wide_nul(OsStr::new(&command_line(arguments)?), "启动参数")?)
        };

        let _com = ComApartment::initialize()?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: 0,
            lpVerb: verb.as_ptr(),
            lpFile: executable.as_ptr(),
            lpParameters: parameters
                .as_ref()
                .map_or(std::ptr::null(), |parameters| parameters.as_ptr()),
            lpDirectory: working_dir.as_ptr(),
            nShow: SW_SHOWNORMAL,
            hInstApp: 0,
            lpIDList: std::ptr::null_mut(),
            lpClass: std::ptr::null(),
            hkeyClass: 0,
            dwHotKey: 0,
            Anonymous: SHELLEXECUTEINFOW_0 { hIcon: 0 },
            hProcess: 0,
        };

        unsafe { SetLastError(0) };
        let launched = unsafe { ShellExecuteExW(&mut info) };
        if launched == 0 {
            return Err(format_launch_error(io::Error::last_os_error()));
        }

        // NOCLOSEPROCESS 返回由调用方拥有的句柄，RAII 确保成功路径也会回收。
        drop(OwnedProcessHandle(info.hProcess));

        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_argument_quoting_preserves_boundaries() {
            let arguments = vec![
                "plain".to_string(),
                "two words".to_string(),
                "C:\\Program Files\\Tool\\".to_string(),
                "quote\"inside".to_string(),
                String::new(),
            ];

            assert_eq!(
                command_line(&arguments).unwrap(),
                "plain \"two words\" \"C:\\Program Files\\Tool\\\\\" \"quote\\\"inside\" \"\""
            );
        }

        #[test]
        fn windows_argument_editor_rejects_nul() {
            assert!(quote_argument("bad\0argument").is_err());
            assert!(wide_nul(OsStr::new("bad\0path"), "程序路径").is_err());
        }

        #[test]
        fn uac_cancel_has_actionable_error() {
            let error = io::Error::from_raw_os_error(ERROR_CANCELLED);
            assert_eq!(format_launch_error(error), "已取消管理员权限请求");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let unique = format!(
                "yua-toolkit-tools-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed)
            );
            let system_path = std::env::temp_dir().join(&unique);
            let path = match fs::create_dir_all(&system_path) {
                Ok(()) => system_path,
                Err(_) => {
                    let fallback_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("target/test-temp")
                        .join(unique);
                    fs::create_dir_all(&fallback_path).unwrap();
                    fallback_path
                }
            };
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn scan(roots: &[PathBuf]) -> Vec<Tool> {
        super::scan(&test_roots(roots))
    }

    fn test_roots(roots: &[PathBuf]) -> Vec<ToolRoot> {
        roots
            .iter()
            .enumerate()
            .map(|(i, path)| ToolRoot {
                path: path.clone(),
                source: if i == 0 { "user" } else { "builtin" },
            })
            .collect()
    }

    fn make_tool(root: &Path, folder: &str, manifest: &str, files: &[&str]) -> PathBuf {
        let tool_dir = root.join(folder);
        fs::create_dir_all(&tool_dir).unwrap();
        fs::write(tool_dir.join("tool.json"), manifest).unwrap();
        for file in files {
            let path = tool_dir.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, b"test").unwrap();
            #[cfg(unix)]
            {
                let path = tool_dir.join(file);
                let mut permissions = fs::metadata(&path).unwrap().permissions();
                permissions.set_mode(0o755);
                fs::set_permissions(path, permissions).unwrap();
            }
        }
        tool_dir
    }

    #[test]
    fn scan_uses_defaults_and_validates_working_directory() {
        let temp = TempDir::new();
        let tools = temp.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        make_tool(
            &tools,
            "默认 工具",
            r#"{
                "id": "",
                "name": "   ",
                "category": "   ",
                "executable": "   ",
                "workingDir": "missing work",
                "args": ["keep this together"]
            }"#,
            &[],
        );

        let scanned = scan(&[tools]);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].id, "默认 工具");
        assert_eq!(scanned[0].name, "默认 工具");
        assert_eq!(scanned[0].category, "其他");
        assert!(!scanned[0].available);
        assert_eq!(scanned[0].missing[0], "tool.json 未指定 executable");
        assert!(scanned[0]
            .missing
            .iter()
            .any(|message| message.starts_with("工作目录不存在:")));

        let error = launch(&scanned[0]).unwrap_err();
        assert_eq!(error, "tool.json 未指定 executable");
    }

    #[test]
    fn scan_resolves_relative_program_and_working_directory() {
        let temp = TempDir::new();
        let tools = temp.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        let tool_dir = make_tool(
            &tools,
            "normal",
            r#"{
                "id": "normal",
                "name": "Normal",
                "executable": "bin/my tool",
                "workingDir": "work dir"
            }"#,
            &["bin/my tool", "work dir/placeholder"],
        );

        let scanned = scan(&[tools]);
        assert_eq!(scanned.len(), 1);
        assert!(scanned[0].available, "{:?}", scanned[0].missing);
        assert_eq!(
            scanned[0].working_dir,
            tool_dir.join("work dir").display().to_string()
        );
    }

    #[test]
    fn local_temp_reports_blocking_file_without_overwriting_it() {
        let temp = TempDir::new();
        let tool_dir = make_tool(
            temp.path(),
            "local-temp-tool",
            r#"{"executable":"app", "localTemp":true}"#,
            &["app"],
        );
        let blocking_file = tool_dir.join(".runtime-temp");
        fs::write(&blocking_file, b"keep-existing-file").unwrap();
        let tool = parse_manifest(&tool_dir, "builtin").unwrap();
        assert!(tool.available);
        let error = launch(&tool).unwrap_err();
        assert!(error.contains("无法创建工具临时目录"), "{}", error);
        assert_eq!(fs::read(blocking_file).unwrap(), b"keep-existing-file");
    }

    #[test]
    fn scan_breaks_same_root_duplicate_ids_deterministically() {
        let temp = TempDir::new();
        let tools = temp.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        make_tool(
            &tools,
            "z-later",
            r#"{"id":"duplicate","name":"Later","executable":"app"}"#,
            &["app"],
        );
        make_tool(
            &tools,
            "a-first",
            r#"{"id":"duplicate","name":"First","executable":"app"}"#,
            &["app"],
        );

        let roots = test_roots(&[tools]);
        let scanned = super::scan(&roots);
        let selected = resolve(&roots, "duplicate", &scanned[0].revision).unwrap();
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].name, "First");
        assert!(scanned[0].dir.ends_with("a-first"));
        assert_eq!(selected.dir, scanned[0].dir);
    }

    #[test]
    fn scan_keeps_earlier_root_as_duplicate_winner() {
        let temp = TempDir::new();
        let user_tools = temp.path().join("user-tools");
        let builtin_tools = temp.path().join("builtin-tools");
        fs::create_dir_all(&user_tools).unwrap();
        fs::create_dir_all(&builtin_tools).unwrap();
        make_tool(
            &user_tools,
            "user-copy",
            r#"{"id":"shared","name":"User","executable":"app"}"#,
            &["app"],
        );
        make_tool(
            &builtin_tools,
            "builtin-copy",
            r#"{"id":"shared","name":"Builtin","executable":"app"}"#,
            &["app"],
        );

        let roots = test_roots(&[user_tools, builtin_tools]);
        let scanned = super::scan(&roots);
        let selected = resolve(&roots, "shared", &scanned[0].revision).unwrap();
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].name, "User");
        assert_eq!(scanned[0].source, "user");
        assert_eq!(selected.dir, scanned[0].dir);
        assert_eq!(selected.source, scanned[0].source);
    }

    #[test]
    fn an_existing_card_never_switches_to_a_new_user_override_or_back() {
        let temp = TempDir::new();
        let user = temp.path().join("user");
        let builtin = temp.path().join("builtin");
        let manifest = r#"{"id":"same","version":"1.0","executable":"app"}"#;
        make_tool(&builtin, "sample", manifest, &["app"]);
        let roots = test_roots(&[user.clone(), builtin]);
        let old = super::scan(&roots).remove(0);
        assert_eq!(old.source, "builtin");
        let added = make_tool(&user, "sample", manifest, &["app"]);
        assert!(resolve(&roots, &old.id, &old.revision)
            .unwrap_err()
            .contains("重新扫描"));
        let new = super::scan(&roots).remove(0);
        assert_eq!(new.source, "user");
        assert_ne!(old.revision, new.revision);
        assert_eq!(
            resolve(&roots, &new.id, &new.revision).unwrap().dir,
            added.to_string_lossy()
        );
        fs::remove_file(added.join("tool.json")).unwrap();
        assert!(resolve(&roots, &new.id, &new.revision).is_err());
    }

    #[test]
    fn card_revision_covers_content_options_version_and_missing_files() {
        let temp = TempDir::new();
        let roots = vec![ToolRoot {
            path: temp.path().to_owned(),
            source: "builtin",
        }];
        let manifest = r#"{"id":"sample","executable":"app","version":"1"}"#;
        let dir = make_tool(temp.path(), "sample", manifest, &["app"]);
        let sample = super::scan(&roots).remove(0);
        assert_eq!(sample.source, "builtin");
        assert_eq!(sample.revision.len(), 64);
        assert!(resolve(&roots, &sample.id, "").is_err());
        for extra in [
            r#""version":"2""#,
            r#""args":["changed"]"#,
            r#""localTemp":true"#,
            r#""runAsAdmin":true"#,
        ] {
            fs::write(
                dir.join("tool.json"),
                manifest.replace(r#""version":"1""#, extra),
            )
            .unwrap();
            assert!(resolve(&roots, &sample.id, &sample.revision).is_err());
        }
        fs::write(dir.join("tool.json"), manifest).unwrap();
        assert!(resolve(&roots, &sample.id, &sample.revision).is_ok());
        fs::write(dir.join("app"), b"swap").unwrap();
        assert!(resolve(&roots, &sample.id, &sample.revision).is_err());
        fs::remove_file(dir.join("app")).unwrap();
        assert!(resolve(&roots, &sample.id, &sample.revision).is_err());
    }

    #[test]
    fn only_icons_within_the_registered_tool_directory_are_authorized() {
        let temp = TempDir::new();
        fs::write(temp.path().join("other.png"), b"not a tool icon").unwrap();
        make_tool(
            temp.path(),
            "sample",
            r#"{"executable":"app","icon":"../other.png"}"#,
            &["app"],
        );
        assert!(scan(&[temp.path().to_owned()])[0].icon_path.is_none());
    }

    #[test]
    fn launch_revalidates_working_directory_even_if_available_is_stale() {
        let temp = TempDir::new();
        let tools = temp.path().join("tools");
        fs::create_dir_all(&tools).unwrap();
        let tool_dir = make_tool(
            &tools,
            "stale",
            r#"{"id":"stale","name":"Stale","executable":"app","workingDir":"gone"}"#,
            &["app"],
        );

        let mut tool = scan(&[tools]).pop().unwrap();
        tool.available = true;
        tool.missing.clear();
        tool.working_dir = tool_dir.join("gone").display().to_string();
        let error = launch(&tool).unwrap_err();
        assert!(error.starts_with("工作目录不存在:"));
    }
}
