use super::{
    import,
    model::{Game, GamePatch},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Perform filesystem lookups before entering the write queue. Each executable
/// is canonicalized once per import instead of once per possible pair.
pub(super) fn filter_duplicates(
    mut scan: import::ImportScan,
    existing: Vec<String>,
) -> import::ImportScan {
    let mut seen: HashSet<_> = existing
        .into_iter()
        .filter(|path| !path.is_empty())
        .map(|path| import::path_key(Path::new(&path)))
        .collect();
    let before = scan.games.len();
    scan.games
        .retain(|game| seen.insert(import::path_key(Path::new(&game.executable))));
    scan.skipped += before - scan.games.len();
    scan
}

pub(super) fn validate(mut patch: GamePatch) -> Result<GamePatch, String> {
    if let Some(title) = patch.title {
        if title.trim().is_empty() {
            return Err("游戏标题不能为空".to_string());
        }
        patch.title = Some(title.trim().to_string());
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
            patch.executable = Some(canonical.to_string_lossy().into_owned());
            if patch.working_dir.is_none() {
                patch.working_dir = Some(
                    canonical
                        .parent()
                        .unwrap_or_else(|| Path::new(""))
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        } else {
            patch.executable = Some(String::new());
        }
    }
    if let Some(working_dir) = patch.working_dir {
        let working_dir = working_dir.trim();
        if !working_dir.is_empty() && !Path::new(working_dir).is_dir() {
            return Err(format!("游戏工作目录不存在: {working_dir}"));
        }
        patch.working_dir = Some(working_dir.to_string());
    }

    Ok(patch)
}

pub(super) fn apply(game: &mut Game, patch: GamePatch) {
    if let Some(title) = patch.title {
        game.title = title;
    }
    if let Some(title) = patch.original_title {
        game.original_title = title.trim().to_string();
    }
    if let Some(executable) = patch.executable {
        game.executable = executable;
    }
    if let Some(directory) = patch.working_dir {
        game.working_dir = directory;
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
}

pub(super) fn manual_record_end(
    started_at: u64,
    duration_seconds: u64,
    now: u64,
) -> Result<u64, String> {
    let ended_at = started_at
        .checked_add(
            duration_seconds
                .checked_mul(1_000)
                .ok_or_else(|| "游玩记录时间超出范围".to_string())?,
        )
        .ok_or_else(|| "游玩记录时间超出范围".to_string())?;
    let tolerance = 5 * 60 * 1_000;
    if started_at > now.saturating_add(tolerance) || ended_at > now.saturating_add(tolerance) {
        return Err("游玩记录不能结束在未来".to_string());
    }
    Ok(ended_at)
}
