use super::{model::unix_ms, GameState, LibrarySnapshot};
#[cfg(not(windows))]
use std::process::{Child, Command, Stdio};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_secs(2);

pub(crate) struct TrackedChild {
    #[cfg(not(windows))]
    child: Child,
    #[cfg(windows)]
    job: windows_job::JobHandle,
}

impl TrackedChild {
    pub(crate) fn spawn(executable: &Path, working_dir: &Path) -> Result<Self, String> {
        validate_executable(executable)?;
        let working_dir = if working_dir.as_os_str().is_empty() {
            executable.parent().unwrap_or_else(|| Path::new("."))
        } else {
            working_dir
        };
        if !working_dir.is_dir() {
            return Err(format!("游戏工作目录不存在: {}", working_dir.display()));
        }

        #[cfg(windows)]
        return windows_job::JobHandle::spawn(
            &super::import::launch_path(executable),
            &super::import::launch_path(working_dir),
        )
        .map(|job| Self { job });

        #[cfg(not(windows))]
        let child = Command::new(executable)
            .current_dir(working_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                format!(
                    "启动游戏失败 {}（工作目录 {}）: {error}",
                    executable.display(),
                    working_dir.display()
                )
            })?;

        #[cfg(not(windows))]
        Ok(Self { child })
    }

    fn is_running(&mut self) -> Result<bool, String> {
        #[cfg(windows)]
        return self.job.is_finished().map(|finished| !finished);

        #[cfg(not(windows))]
        self.child
            .try_wait()
            .map(|status| status.is_none())
            .map_err(|error| format!("查询游戏进程状态失败: {error}"))
    }

    #[cfg(test)]
    fn wait(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        {
            while !self.job.is_finished()? {
                thread::sleep(Duration::from_millis(20));
            }
            Ok(())
        }
        #[cfg(not(windows))]
        self.child
            .wait()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// Start the monitor thread before creating the child. Failure to create a
/// monitor can therefore never leave an untracked launched process.
pub(super) fn launch(state: GameState, id: String) -> Result<LibrarySnapshot, String> {
    let (ready, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("game-monitor".into())
        .spawn(move || {
            let reserved = id.clone();
            let launch = match state.run(move |service| service.reserve_launch(&reserved)) {
                Ok(launch) => launch,
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return;
                }
            };
            let session_id = launch.session_id;
            let mut child = match TrackedChild::spawn(&launch.executable, &launch.directory) {
                Ok(child) => child,
                Err(error) => {
                    let _ = state.run(move |service| {
                        service.cancel_launch(&id, &session_id);
                        Ok(())
                    });
                    let _ = ready.send(Err(error));
                    return;
                }
            };
            let started = unix_ms();
            let game = id.clone();
            let session = session_id.clone();
            let response = state.run(move |service| service.started(&game, session, started));
            // Keep tracking even if the caller navigated away, or the initial
            // persistence failed after the process was already running.
            let _ = ready.send(response);
            let mut last_heartbeat = Instant::now();
            let interrupted = loop {
                thread::sleep(POLL_INTERVAL);
                match child.is_running() {
                    Ok(true) if last_heartbeat.elapsed() >= HEARTBEAT_INTERVAL => {
                        let session = session_id.clone();
                        if let Err(error) =
                            state.run(move |service| service.heartbeat(&session, unix_ms()))
                        {
                            eprintln!("[YuaToolkit] 持久化游戏会话心跳失败 {session_id}: {error}");
                        }
                        last_heartbeat = Instant::now();
                    }
                    Ok(true) => (),
                    Ok(false) => break false,
                    Err(error) => {
                        eprintln!("[YuaToolkit] 跟踪游戏进程失败 {id}: {error}");
                        break true;
                    }
                }
            };
            if let Err(error) = finish_session(&state, id, session_id, interrupted, || {
                thread::sleep(POLL_INTERVAL)
            }) {
                eprintln!("[YuaToolkit] 结束游戏会话失败: {error}");
            }
        })
        .map_err(|error| format!("创建游戏进程监控线程失败: {error}"))?;
    result
        .recv()
        .map_err(|_| "启动游戏时监控线程退出".to_string())?
}

pub(super) fn finish_session(
    state: &GameState,
    game_id: String,
    session_id: String,
    interrupted: bool,
    wait_before_retry: impl FnOnce(),
) -> Result<(), String> {
    let pending = state.run(move |service| service.finish(&game_id, &session_id, interrupted))?;
    if let Some(pending) = pending {
        wait_before_retry();
        state.run(move |service| service.retry_finish(&pending))?;
    }
    Ok(())
}

pub(crate) fn reveal_target(game_id: &str, executable: &Path) -> Result<PathBuf, String> {
    if executable.as_os_str().is_empty() {
        return Err(format!("游戏 {game_id} 尚未设置可执行文件"));
    }
    if !executable.is_file() {
        return Err(format!("游戏文件不存在: {}", executable.display()));
    }
    if !executable
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err("游戏可执行文件不是受支持的 EXE".to_string());
    }
    #[cfg(windows)]
    return Ok(super::import::launch_path(executable));
    #[cfg(not(windows))]
    Ok(executable.to_path_buf())
}

fn validate_executable(executable: &Path) -> Result<(), String> {
    if executable.as_os_str().is_empty() {
        return Err("游戏尚未设置可执行文件".to_string());
    }
    let extension = executable
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("bat")
        || extension.eq_ignore_ascii_case("cmd")
        || extension.eq_ignore_ascii_case("lnk")
    {
        return Err(format!(
            "出于进程跟踪安全考虑，仅支持 EXE；不能可靠跟踪 .{extension} 的完整进程生命周期"
        ));
    }
    if !extension.eq_ignore_ascii_case("exe") {
        return Err(format!("不支持的可执行文件类型: .{extension}"));
    }
    if !executable.is_file() {
        return Err(format!("游戏可执行文件不存在: {}", executable.display()));
    }
    Ok(())
}

#[cfg(windows)]
mod windows_job {
    use std::{mem, os::windows::ffi::OsStrExt, path::Path};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
                QueryInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            },
            Threading::{
                CreateProcessW, ResumeThread, TerminateProcess, CREATE_SUSPENDED,
                PROCESS_INFORMATION, STARTUPINFOW,
            },
        },
    };

    pub(super) struct JobHandle(HANDLE);

    impl JobHandle {
        pub(super) fn spawn(executable: &Path, working_dir: &Path) -> Result<Self, String> {
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job == 0 {
                return Err(format!(
                    "CreateJobObjectW 失败: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let handle = Self(job);
            let executable_wide: Vec<_> = executable
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            let directory_wide: Vec<_> = working_dir
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            let mut startup: STARTUPINFOW = unsafe { mem::zeroed() };
            startup.cb = mem::size_of::<STARTUPINFOW>() as u32;
            let mut process: PROCESS_INFORMATION = unsafe { mem::zeroed() };
            // Suspend before assigning the job so even an immediate launcher child inherits it.
            let created = unsafe {
                CreateProcessW(
                    executable_wide.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    CREATE_SUSPENDED,
                    std::ptr::null(),
                    directory_wide.as_ptr(),
                    &startup,
                    &mut process,
                )
            };
            if created == 0 {
                return Err(format!(
                    "启动游戏失败 {}: {}",
                    executable.display(),
                    std::io::Error::last_os_error()
                ));
            }
            let assigned = unsafe { AssignProcessToJobObject(handle.0, process.hProcess) };
            let mut failure = (assigned == 0).then(std::io::Error::last_os_error);
            if failure.is_none() && unsafe { ResumeThread(process.hThread) } == u32::MAX {
                failure = Some(std::io::Error::last_os_error());
            }
            if failure.is_some() {
                unsafe {
                    TerminateProcess(process.hProcess, 1);
                }
            }
            unsafe {
                CloseHandle(process.hThread);
                CloseHandle(process.hProcess);
            }
            match failure {
                Some(error) => Err(format!("初始化游戏进程跟踪失败: {error}")),
                None => Ok(handle),
            }
        }

        pub(super) fn is_finished(&self) -> Result<bool, String> {
            let mut accounting: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { mem::zeroed() };
            let result = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    &mut accounting as *mut _ as *mut _,
                    mem::size_of_val(&accounting) as u32,
                    std::ptr::null_mut(),
                )
            };
            if result == 0 {
                Err(format!(
                    "QueryInformationJobObject 失败: {}",
                    std::io::Error::last_os_error()
                ))
            } else {
                Ok(accounting.ActiveProcesses == 0)
            }
        }
    }

    impl Drop for JobHandle {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_batch_and_shortcut_launches_without_spawning() {
        for extension in ["bat", "cmd", "lnk"] {
            let path = PathBuf::from(format!("game.{extension}"));
            let error = validate_executable(&path).unwrap_err();
            assert!(error.contains("仅支持 EXE"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn supported_executable_can_be_spawned_and_reaped() {
        let where_exe = PathBuf::from(r"C:\Windows\System32\where.exe");
        if !where_exe.is_file() {
            return;
        }
        let mut child = TrackedChild::spawn(&where_exe, &std::env::temp_dir()).unwrap();
        child.wait().unwrap();
    }
}
