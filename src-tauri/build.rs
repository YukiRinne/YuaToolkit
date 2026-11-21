use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    // Rebuild native resources when branding icons or Tauri config change.
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-env-changed=TAURI_CONFIG");
    println!("cargo:rerun-if-env-changed=STATIC_VCRUNTIME");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let mobile = target_os == "ios" || target_os == "android";
    cfg_alias("desktop", !mobile);
    cfg_alias("mobile", mobile);

    let custom_protocol = env::var("CARGO_FEATURE_CUSTOM_PROTOCOL").as_deref() == Ok("1");
    cfg_alias("dev", !custom_protocol);

    if target_os == "windows" {
        build_windows_resources();
    }
}

fn cfg_alias(alias: &str, enabled: bool) {
    println!("cargo:rustc-check-cfg=cfg({alias})");
    if enabled {
        println!("cargo:rustc-cfg={alias}");
    }
}

/// Compile Windows version info, app icon, and Common Controls manifest using std + rc.exe.
/// Avoids tauri-build/vswhom-sys COM imports in build-script-build.exe that fail DLL init
/// (0xc0000142) before main() in certain Windows host/console environments.
fn build_windows_resources() {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is not set"));
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let (major, minor, patch) = parse_version_parts(&version);

    let icon_rel = Path::new("icons/icon.ico");
    assert!(
        icon_rel.exists(),
        "icons/icon.ico not found; required for Windows resources"
    );
    let icon_abs = fs::canonicalize(icon_rel).unwrap_or_else(|_| icon_rel.to_path_buf());
    let icon_escaped = escape_rc_string(&icon_abs.to_string_lossy());

    let rc_content = format!(
        r#"#pragma code_page(65001)
1 VERSIONINFO
FILEFLAGSMASK 0x3f
FILESUBTYPE 0x0
FILEFLAGS 0x0
FILEVERSION {major}, {minor}, {patch}, 0
PRODUCTVERSION {major}, {minor}, {patch}, 0
FILEOS 0x40004
FILETYPE 0x1
{{
BLOCK "StringFileInfo"
{{
BLOCK "000004b0"
{{
VALUE "ProductName", "YuaToolkit"
VALUE "FileVersion", "{version_escaped}"
VALUE "ProductVersion", "{version_escaped}"
VALUE "FileDescription", "YuaToolkit"
}}
}}
BLOCK "VarFileInfo" {{
VALUE "Translation", 0x0, 0x04b0
}}
}}
32512 ICON "{icon_escaped}"
1 24
{{
" <assembly xmlns=""urn:schemas-microsoft-com:asm.v1"" manifestVersion=""1.0""> "
" <dependency> "
" <dependentAssembly> "
" <assemblyIdentity "
" type=""win32"" "
" name=""Microsoft.Windows.Common-Controls"" "
" version=""6.0.0.0"" "
" processorArchitecture=""*"" "
" publicKeyToken=""6595b64144ccf1df"" "
" language=""*"" "
" /> "
" </dependentAssembly> "
" </dependency> "
" </assembly> "
}}
"#,
        version_escaped = escape_rc_string(&version),
    );

    let rc_path = out_dir.join("resource.rc");
    let res_lib_path = out_dir.join("resource.lib");
    let icon_mtime = fs::metadata(icon_rel).and_then(|m| m.modified()).ok();
    let res_mtime = fs::metadata(&res_lib_path).and_then(|m| m.modified()).ok();
    let rc_unchanged = fs::read_to_string(&rc_path).ok().as_deref() == Some(rc_content.as_str());
    let up_to_date = rc_unchanged
        && res_lib_path.is_file()
        && match (icon_mtime, res_mtime) {
            (Some(i), Some(r)) => r >= i,
            _ => res_mtime.is_some(),
        };

    if !up_to_date {
        fs::write(&rc_path, &rc_content).expect("failed to write resource.rc");

        let rc_exe = find_rc_exe().unwrap_or_else(|| PathBuf::from("rc.exe"));
        let mut cmd = Command::new(&rc_exe);
        if let Some(rc_dir) = rc_exe.parent() {
            let current_path = env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![rc_dir.to_path_buf()];
            paths.extend(env::split_paths(&current_path));
            if let Ok(joined) = env::join_paths(paths) {
                cmd.env("PATH", joined);
            }
        }
        let status = cmd
            .args(["/fo"])
            .arg(&res_lib_path)
            .arg("/I")
            .arg(&out_dir)
            .arg(&rc_path)
            .status()
            .unwrap_or_else(|err| panic!("failed to run {}: {err}", rc_exe.display()));
        assert!(status.success(), "rc.exe failed with status {status}");
    }

    println!("cargo:rustc-link-arg-bins={}", res_lib_path.display());

    if env::var("STATIC_VCRUNTIME").as_deref() == Ok("true") {
        configure_static_vcruntime(&out_dir);
    }
}

fn parse_version_parts(version: &str) -> (u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

fn escape_rc_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\"\""),
            _ => out.push(ch),
        }
    }
    out
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(paths) = env::var("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let arch_dir = match env::var("HOST").unwrap_or_default().as_str() {
        s if s.starts_with("x86_64") => "x64",
        s if s.starts_with("aarch64") => "arm64",
        _ => "x86",
    };

    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        let bin_root = Path::new(root);
        let Ok(entries) = fs::read_dir(bin_root) else {
            continue;
        };
        let mut candidates: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.is_dir())
            .filter_map(|dir| {
                let candidate = dir.join(arch_dir).join("rc.exe");
                candidate.is_file().then_some(candidate)
            })
            .collect();
        candidates.sort();
        if let Some(latest) = candidates.pop() {
            return Some(latest);
        }
    }

    None
}

fn configure_static_vcruntime(out_dir: &Path) {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let machine: Option<&[u8]> = match arch.as_str() {
        "x86_64" => Some(&[0x64, 0x86]),
        "x86" => Some(&[0x4C, 0x01]),
        _ => None,
    };

    if let Some(machine_bytes) = machine {
        let empty_obj_tail: &[u8] = &[
            1, 0, 94, 3, 96, 98, 60, 0, 0, 0, 1, 0, 0, 0, 0, 0, 132, 1, 46, 100, 114, 101, 99, 116,
            118, 101, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 10, 16, 0, 46, 100, 114, 101, 99, 116, 118, 101, 0, 0, 0, 0, 1, 0, 0, 0, 3,
            0, 4, 0, 0, 0,
        ];
        let msvcrt_path = out_dir.join("msvcrt.lib");
        if let Ok(mut f) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(msvcrt_path)
        {
            let _ = f.write_all(machine_bytes);
            let _ = f.write_all(empty_obj_tail);
        }
        println!("cargo:rustc-link-search=native={}", out_dir.display());
    }

    println!("cargo:rustc-link-arg=/NODEFAULTLIB:libvcruntimed.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:vcruntime.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:vcruntimed.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:libcmtd.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:msvcrt.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:msvcrtd.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:libucrt.lib");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:libucrtd.lib");
    println!("cargo:rustc-link-arg=/DEFAULTLIB:libcmt.lib");
    println!("cargo:rustc-link-arg=/DEFAULTLIB:libvcruntime.lib");
    println!("cargo:rustc-link-arg=/DEFAULTLIB:ucrt.lib");
}
