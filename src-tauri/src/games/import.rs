use super::model::Game;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};
use walkdir::{DirEntry, WalkDir};

const EXCLUDED_COMPONENTS: &[&str] = &[
    "redist",
    "redistributable",
    "directx",
    "_commonredist",
    "installer",
    "installers",
];

const EXCLUDED_STEMS: &[&str] = &[
    "unins000",
    "uninstall",
    "uninst",
    "setup",
    "install",
    "vc_redist",
    "vcredist",
    "dxsetup",
    "directx",
    "unitycrashhandler",
    "crashhandler",
    "crashreport",
    "createdump",
    "update",
    "updater",
];

const GENERIC_GAME_STEMS: &[&str] = &[
    "game",
    "start",
    "launch",
    "launcher",
    "play",
    "run",
    "application",
];

#[derive(Debug, Default)]
pub(crate) struct ImportScan {
    pub(crate) games: Vec<Game>,
    pub(crate) skipped: usize,
}

pub(crate) fn discover_games(paths: &[String], scan_folders: bool) -> ImportScan {
    let mut result = ImportScan::default();
    let mut candidates = BTreeMap::<PathBuf, Candidate>::new();
    let mut visited_files = HashSet::new();

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        if path.is_file() {
            if is_executable(&path) {
                if !add_candidate(&mut candidates, &mut visited_files, &path, false) {
                    result.skipped += 1;
                }
            } else {
                result.skipped += 1;
            }
        } else if path.is_dir() && scan_folders {
            scan_directory(&path, &mut candidates, &mut visited_files, &mut result);
        } else {
            result.skipped += 1;
        }
    }

    result.games = candidates
        .into_values()
        .map(|candidate| {
            Game::imported(
                title_for(&candidate.path),
                candidate.path.to_string_lossy().into_owned(),
                candidate
                    .path
                    .parent()
                    .unwrap_or(&candidate.path)
                    .to_string_lossy()
                    .into_owned(),
            )
        })
        .collect();
    result
}

pub(crate) fn is_same_executable(left: &str, right: &str) -> bool {
    path_key(Path::new(left)) == path_key(Path::new(right))
}

pub(crate) fn metadata_queries(game: &Game) -> Vec<String> {
    let folder = Path::new(&game.working_dir)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let stem = Path::new(&game.executable)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let mut queries = Vec::new();
    let engine_names = [
        "advhd",
        "siglusengine",
        "reallive",
        "malie",
        "bgi",
        "krkr",
        "system",
    ];
    for name in [&game.title, folder, stem] {
        let query = clean_metadata_query(name);
        let lower = query.to_ascii_lowercase();
        if query.chars().count() < 2
            || GENERIC_GAME_STEMS.contains(&lower.as_str())
            || engine_names.contains(&lower.as_str())
            || matches!(lower.as_str(), "games" | "galgame" | "bin" | "data")
        {
            continue;
        }
        if !queries
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&query))
        {
            queries.push(query);
        }
    }
    queries
}

fn clean_metadata_query(name: &str) -> String {
    let mut result = String::new();
    let mut group = String::new();
    let mut closing = None;
    for character in name.chars() {
        if let Some(close) = closing {
            group.push(character);
            if character == close {
                let lower = group.to_ascii_lowercase();
                let noise = [
                    "汉化",
                    "中文",
                    "免安装",
                    "补丁",
                    "硬盘",
                    "解压",
                    "steam版",
                    "破解版",
                    "64bit",
                    "32bit",
                    "x64",
                    "x86",
                ];
                if !noise.iter().any(|word| lower.contains(word))
                    && !lower
                        .trim_matches(|c: char| !c.is_alphanumeric())
                        .starts_with("v1.")
                {
                    result.push_str(&group);
                } else {
                    result.push(' ');
                }
                group.clear();
                closing = None;
            }
        } else {
            closing = match character {
                '[' => Some(']'),
                '【' => Some('】'),
                '(' => Some(')'),
                '（' => Some('）'),
                _ => None,
            };
            if closing.is_some() {
                group.push(character);
            } else {
                result.push(if character == '_' { ' ' } else { character });
            }
        }
    }
    result.push_str(&group);
    result
        .split_whitespace()
        .filter(|word| {
            let lower = word.to_ascii_lowercase();
            !matches!(
                lower.as_str(),
                "x64" | "x86" | "64bit" | "32bit" | "chs" | "cht"
            ) && !(lower.starts_with('v')
                && lower[1..].contains('.')
                && lower[1..].chars().all(|c| c.is_ascii_digit() || c == '.'))
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

fn scan_directory(
    root: &Path,
    candidates: &mut BTreeMap<PathBuf, Candidate>,
    visited_files: &mut HashSet<String>,
    result: &mut ImportScan,
) {
    let walker = WalkDir::new(root)
        .follow_links(false)
        .max_depth(12)
        .into_iter()
        .filter_entry(is_visible_directory);
    for entry in walker {
        let Ok(entry) = entry else {
            result.skipped += 1;
            continue;
        };
        if !entry.file_type().is_file() || !is_executable(entry.path()) {
            continue;
        }
        if !add_candidate(candidates, visited_files, entry.path(), true) {
            result.skipped += 1;
        }
    }
}

fn is_visible_directory(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return true;
    }
    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
    !matches!(
        name.as_str(),
        "system" | "syswow64" | "winsxs" | "windows" | "node_modules"
    ) && !EXCLUDED_COMPONENTS.contains(&name.as_str())
}

fn add_candidate(
    candidates: &mut BTreeMap<PathBuf, Candidate>,
    visited_files: &mut HashSet<String>,
    path: &Path,
    group_by_folder: bool,
) -> bool {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    let stem_lower = stem.to_ascii_lowercase();
    if EXCLUDED_STEMS
        .iter()
        .any(|excluded| stem_lower.starts_with(excluded))
        || path.components().any(|component| match component {
            Component::Normal(name) => {
                let name = name.to_string_lossy().to_ascii_lowercase();
                EXCLUDED_COMPONENTS.contains(&name.as_str())
            }
            _ => false,
        })
    {
        return false;
    }

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let key = path_key(&canonical);
    if !visited_files.insert(key) {
        return false;
    }
    let candidate = Candidate {
        score: candidate_score(&canonical, &stem_lower),
        path: canonical,
    };
    let parent = if group_by_folder {
        candidate
            .path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf()
    } else {
        candidate.path.clone()
    };
    match candidates.get(&parent) {
        Some(existing) if existing.score >= candidate.score => false,
        _ => {
            candidates.insert(parent, candidate);
            true
        }
    }
}

fn candidate_score(path: &Path, stem_lower: &str) -> i64 {
    let mut score = 0_i64;
    if GENERIC_GAME_STEMS.contains(&stem_lower) {
        score += 40;
    }
    if let Some(parent_name) = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
    {
        let parent = parent_name.to_ascii_lowercase();
        if stem_lower.contains(&parent) || parent.contains(stem_lower) {
            score += 30;
        }
    }
    score += fs::metadata(path)
        .map(|metadata| (metadata.len() / (512 * 1024)).min(200) as i64)
        .unwrap_or(0);
    score
}

fn title_for(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Untitled")
        .trim();
    let stem_lower = stem.to_ascii_lowercase();
    let title = if GENERIC_GAME_STEMS.contains(&stem_lower.as_str()) {
        path.parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or(stem)
    } else {
        stem
    };
    title.trim().to_string()
}

fn is_executable(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
}

pub(super) fn path_key(path: &Path) -> String {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let stripped = strip_verbatim_prefix(&canonical);
    let text = stripped.to_string_lossy();
    if cfg!(windows) {
        text.replace('/', "\\").to_ascii_lowercase()
    } else {
        text.into_owned()
    }
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(disk) = text.strip_prefix(r"\\?\") {
        if disk.as_bytes().get(1..3) == Some(b":\\") && disk.as_bytes()[0].is_ascii_alphabetic() {
            return PathBuf::from(disk);
        }
    }
    path.to_path_buf()
}

#[cfg(windows)]
pub(super) fn launch_path(path: &Path) -> PathBuf {
    use std::os::windows::ffi::OsStrExt;
    // Older runtimes reject verbatim executable paths and working directories.
    // Never change the Windows spelling if it would direct us to another file.
    let plain = strip_verbatim_prefix(path);
    if plain != path
        && plain.as_os_str().encode_wide().count() < 260
        && fs::canonicalize(&plain).is_ok_and(|resolved| resolved == path)
    {
        return plain;
    }
    path.to_owned()
}

#[derive(Debug)]
struct Candidate {
    path: PathBuf,
    score: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::test_support::TestDir;

    #[test]
    fn verbatim_unc_keeps_its_server_and_device_paths_are_not_rewritten() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\game.exe")),
            Path::new(r"\\server\share\game.exe")
        );
        let device = Path::new(r"\\?\Volume{abc}\game.exe");
        assert_eq!(strip_verbatim_prefix(device), device);
    }

    #[cfg(windows)]
    #[test]
    fn legacy_launch_uses_normal_paths_only_for_the_same_file_and_directory() {
        let temp = TestDir::new("legacy-launch");
        let exe = temp.path().join("game with spaces.exe");
        fs::write(&exe, b"fixture").unwrap();
        for path in [temp.path(), &exe] {
            let canonical = fs::canonicalize(path).unwrap();
            let plain = launch_path(&canonical);
            assert_eq!(plain, strip_verbatim_prefix(&canonical));
            assert_eq!(fs::canonicalize(plain).unwrap(), canonical);
        }
        let missing = fs::canonicalize(temp.path()).unwrap().join("missing.exe");
        assert_eq!(launch_path(&missing), missing);
    }

    #[test]
    fn metadata_queries_remove_package_noise_but_keep_editions() {
        let game = Game::imported(
            "【汉化版】ATRI_My Dear Moments [v1.0] x64".into(),
            "game.exe".into(),
            "ATRI".into(),
        );
        assert_eq!(metadata_queries(&game)[0], "ATRI My Dear Moments");
        assert_eq!(
            clean_metadata_query("Clannad (Side Stories) v2.0"),
            "Clannad (Side Stories)"
        );
        let game = Game::imported("AdvHD".into(), "AdvHD.exe".into(), "Summer Pockets".into());
        assert_eq!(metadata_queries(&game), vec!["Summer Pockets"]);
    }

    #[test]
    fn folder_scan_excludes_installers_and_selects_one_main_candidate() {
        let temp = TestDir::new("import-folder");
        let game_dir = temp.path().join("Muv-Luv");
        fs::create_dir_all(game_dir.join("redist")).unwrap();
        fs::write(game_dir.join("game.exe"), vec![0_u8; 2 * 1024 * 1024]).unwrap();
        fs::write(game_dir.join("helper.exe"), vec![0_u8; 128 * 1024]).unwrap();
        fs::write(game_dir.join("setup.exe"), b"setup").unwrap();
        fs::write(game_dir.join("redist/dxsetup.exe"), b"setup").unwrap();

        let scan = discover_games(&[temp.path().to_string_lossy().into_owned()], true);
        assert_eq!(scan.games.len(), 1);
        assert_eq!(scan.games[0].title, "Muv-Luv");
        assert!(scan.games[0].executable.ends_with("game.exe"));
    }

    #[test]
    fn duplicate_paths_are_skipped_case_insensitively_on_windows() {
        let temp = TestDir::new("import-duplicate");
        let exe = temp.path().join("game.exe");
        fs::write(&exe, b"exe").unwrap();
        let path = exe.to_string_lossy().into_owned();
        let scan = discover_games(&[path.clone(), path], false);
        assert_eq!(scan.games.len(), 1);
        assert_eq!(scan.skipped, 1);
    }

    #[test]
    fn non_executables_are_not_imported() {
        let temp = TestDir::new("import-script");
        let script = temp.path().join("start.bat");
        fs::write(&script, b"echo unsafe").unwrap();
        let scan = discover_games(&[script.to_string_lossy().into_owned()], false);
        assert!(scan.games.is_empty());
        assert_eq!(scan.skipped, 1);
    }

    #[test]
    fn explicitly_selected_executables_in_one_folder_are_all_retained() {
        let temp = TestDir::new("import-explicit-files");
        let paths: Vec<String> = ["chapter-one.exe", "chapter-two.exe"]
            .into_iter()
            .map(|name| {
                let path = temp.path().join(name);
                fs::write(&path, b"exe").unwrap();
                path.to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(discover_games(&paths, false).games.len(), 2);
    }
}
