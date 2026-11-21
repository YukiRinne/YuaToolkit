use super::{
    art::validate_image_file,
    model::{new_id, PersistedLibrary, LIBRARY_VERSION},
    store::{apply_aggregates, atomic_write, normalize_library, validate_library, GameStore},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Component, Path, PathBuf},
};
use zip::{
    read::ZipArchive,
    write::{SimpleFileOptions, ZipWriter},
    CompressionMethod,
};

const MAX_BACKUP_ENTRIES: usize = 10_000;
const MAX_BACKUP_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BACKUP_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

struct TempDirGuard {
    path: PathBuf,
    keep: bool,
}

impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, keep: false }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    format: String,
    version: u32,
    library: PersistedLibrary,
    art_files: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct PreparedRestore {
    pub(crate) library: PersistedLibrary,
    pub(crate) art_dir: PathBuf,
    temp_root: PathBuf,
}

impl Drop for PreparedRestore {
    fn drop(&mut self) {
        if self.temp_root.exists() {
            let _ = fs::remove_dir_all(&self.temp_root);
        }
    }
}

pub(crate) fn export_backup(store: &GameStore, destination: &Path) -> Result<(), String> {
    if store
        .library
        .sessions
        .iter()
        .any(|session| session.ended_at.is_none())
    {
        return Err("有游戏会话正在进行，结束游玩后才能导出备份".to_string());
    }
    let destination_key = backup_path_key(destination)?;
    if destination_key.starts_with(backup_path_key(&store.managed_art_dir)?)
        || destination_key == backup_path_key(&store.data_dir.join("game-library.json"))?
        || destination_key == backup_path_key(&store.data_dir.join("game-library.json.bak"))?
    {
        return Err("备份文件不能覆盖游戏库数据文件或受管理的图片缓存".to_string());
    }

    let mut library = store.library.clone();
    library.heartbeats.clear();
    let mut art_files = Vec::new();
    for game in &mut library.games {
        game.cover_path = backup_art_path(&store.managed_art_dir, &game.cover_path)?;
        game.background_path = backup_art_path(&store.managed_art_dir, &game.background_path)?;
        for reference in [&game.cover_path, &game.background_path] {
            let name = game_art_reference(reference)?;
            if !name.is_empty() {
                art_files.push(name.to_string());
            }
        }
    }
    art_files.sort();
    art_files.dedup();

    let manifest = BackupManifest {
        format: "yua-toolkit-game-library".to_string(),
        version: LIBRARY_VERSION,
        library,
        art_files,
    };
    atomic_write(destination, |archive_file| {
        let mut archive = ZipWriter::new(archive_file);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(0o600);
        archive
            .start_file("library.json", options)
            .map_err(|error| format!("创建备份清单失败: {error}"))?;
        serde_json::to_writer_pretty(&mut archive, &manifest)
            .map_err(|error| format!("写入备份清单失败: {error}"))?;

        for name in &manifest.art_files {
            let source = store.managed_art_dir.join(name);
            archive
                .start_file(format!("art/{name}"), options)
                .map_err(|error| format!("创建图片备份条目 {name} 失败: {error}"))?;
            let mut file = File::open(&source)
                .map_err(|error| format!("打开待备份图片 {} 失败: {error}", source.display()))?;
            std::io::copy(&mut file, &mut archive)
                .map_err(|error| format!("写入图片备份 {} 失败: {error}", source.display()))?;
        }
        archive
            .finish()
            .map_err(|error| format!("完成备份文件失败: {error}"))?;
        Ok(())
    })
}

pub(crate) fn prepare_restore(
    archive_path: &Path,
    data_dir: &Path,
) -> Result<PreparedRestore, String> {
    let file = File::open(archive_path)
        .map_err(|error| format!("打开备份文件 {} 失败: {error}", archive_path.display()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|error| format!("备份文件格式无效: {error}"))?;
    if archive.len() > MAX_BACKUP_ENTRIES {
        return Err("备份条目数量过多，拒绝导入".to_string());
    }

    let temp_root = data_dir.join(new_id(".restore"));
    fs::create_dir(&temp_root)
        .map_err(|error| format!("创建恢复临时目录 {} 失败: {error}", temp_root.display()))?;
    let mut cleanup = TempDirGuard::new(temp_root.clone());
    let art_dir = temp_root.join("game-art");
    fs::create_dir(&art_dir)
        .map_err(|error| format!("创建恢复临时目录 {} 失败: {error}", art_dir.display()))?;
    let mut names = std::collections::HashSet::new();
    let mut total_size = 0_u64;
    let mut manifest_bytes = None;
    let mut extracted = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("读取备份条目 {index} 失败: {error}"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!("备份中包含不安全路径: {}", entry.name()));
        };
        let name = entry.name().to_string();
        if name.ends_with('/') {
            continue;
        }
        // Backups must also be safe to restore on a case-insensitive filesystem.
        if !names.insert(name.to_lowercase()) {
            return Err(format!("备份中包含重复条目: {name}"));
        }
        total_size = total_size.saturating_add(entry.size());
        if total_size > MAX_BACKUP_TOTAL_BYTES {
            return Err("备份解压后超过 2 GB 上限，拒绝导入".to_string());
        }

        if enclosed == Path::new("library.json") {
            manifest_bytes = Some(read_entry_limited(&mut entry, MAX_BACKUP_MANIFEST_BYTES)?);
            continue;
        }
        let components: Vec<_> = enclosed.components().collect();
        if components.len() != 2
            || components[0] != Component::Normal("art".as_ref())
            || !matches!(components[1], Component::Normal(_))
        {
            return Err(format!("备份中包含未知条目: {name}"));
        }
        let file_name = safe_file_name(&enclosed)?;
        let destination = art_dir.join(&file_name);
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| format!("创建恢复图片 {} 失败: {error}", destination.display()))?;
        let copied = std::io::copy(&mut entry.by_ref().take(64 * 1024 * 1024 + 1), &mut output)
            .map_err(|error| format!("解压图片 {name} 失败: {error}"))?;
        output
            .sync_all()
            .map_err(|error| format!("同步恢复图片 {name} 失败: {error}"))?;
        if copied > 64 * 1024 * 1024 {
            return Err(format!("备份图片 {name} 超过 64 MB 上限"));
        }
        validate_image_file(&destination)?;
        extracted.push(file_name);
    }

    let manifest_bytes = manifest_bytes.ok_or_else(|| "备份中缺少 library.json".to_string())?;
    let mut manifest: BackupManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| format!("备份清单解析失败: {error}"))?;
    if manifest.format != "yua-toolkit-game-library" {
        return Err("备份格式标识不匹配".to_string());
    }
    if manifest.version != LIBRARY_VERSION || manifest.library.version != LIBRARY_VERSION {
        return Err(format!("不支持的备份版本: {}", manifest.library.version));
    }
    validate_library(&manifest.library)?;
    manifest.art_files.sort();
    manifest.art_files.dedup();
    extracted.sort();
    if manifest.art_files != extracted {
        return Err("备份图片清单与实际内容不一致".to_string());
    }

    for game in &mut manifest.library.games {
        game.cover_path = restore_art_path(game_art_reference(&game.cover_path)?, &art_dir)?;
        game.background_path =
            restore_art_path(game_art_reference(&game.background_path)?, &art_dir)?;
    }
    normalize_library(&mut manifest.library);
    apply_aggregates(&mut manifest.library);
    cleanup.keep = true;
    Ok(PreparedRestore {
        library: manifest.library,
        art_dir,
        temp_root,
    })
}

pub(crate) fn commit_restore(
    store: &mut GameStore,
    prepared: PreparedRestore,
) -> Result<(), String> {
    if !store.library.heartbeats.is_empty()
        || store
            .library
            .sessions
            .iter()
            .any(|session| session.ended_at.is_none())
    {
        return Err("有游戏会话正在进行，结束游玩后才能恢复备份".to_string());
    }

    let mut restored_library = prepared.library.clone();
    for game in &mut restored_library.games {
        for path in [&mut game.cover_path, &mut game.background_path] {
            if !path.is_empty() {
                let name = Path::new(path)
                    .file_name()
                    .ok_or_else(|| "恢复图片文件名无效".to_string())?;
                *path = store
                    .managed_art_dir
                    .join(name)
                    .to_string_lossy()
                    .into_owned();
            }
        }
    }
    let previous_library = store.library.clone();
    let old_art_dir = store.data_dir.join(new_id(".game-art-old"));
    let had_old_art = store.managed_art_dir.exists();
    if had_old_art {
        fs::rename(&store.managed_art_dir, &old_art_dir).map_err(|error| {
            format!(
                "暂存当前图片缓存 {} 失败: {error}",
                store.managed_art_dir.display()
            )
        })?;
    }
    if let Err(error) = fs::rename(&prepared.art_dir, &store.managed_art_dir) {
        if had_old_art {
            if let Err(rollback) = fs::rename(&old_art_dir, &store.managed_art_dir) {
                return Err(format!("应用备份图片缓存失败: {error}；恢复原图片缓存失败: {rollback}，旧缓存保留在 {}", old_art_dir.display()));
            }
        }
        return Err(format!("应用备份图片缓存失败: {error}"));
    }
    store.replace_library(restored_library);
    if let Err(error) = store.save() {
        store.library = previous_library;
        let rollback = fs::remove_dir_all(&store.managed_art_dir).and_then(|()| {
            if had_old_art {
                fs::rename(&old_art_dir, &store.managed_art_dir)
            } else {
                Ok(())
            }
        });
        if let Err(rollback) = rollback {
            return Err(format!(
                "写入恢复后的游戏库失败: {error}；恢复原图片缓存失败: {rollback}，旧缓存保留在 {}",
                old_art_dir.display()
            ));
        }
        return Err(format!("写入恢复后的游戏库失败，已保留原库: {error}"));
    }
    if had_old_art {
        if let Err(error) = fs::remove_dir_all(&old_art_dir) {
            eprintln!(
                "[YuaToolkit] 备份恢复成功，但清理旧图片缓存 {} 失败: {}",
                old_art_dir.display(),
                error
            );
        }
    }
    Ok(())
}

fn backup_art_path(managed_dir: &Path, value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Ok(String::new());
    }
    let path = Path::new(value);
    let managed = managed_dir
        .canonicalize()
        .unwrap_or_else(|_| managed_dir.to_path_buf());
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("检查美术图片 {} 失败: {error}", path.display()))?;
    if !canonical.starts_with(&managed) {
        return Err(format!(
            "游戏库引用了缓存目录之外的图片，无法完整备份: {}",
            path.display()
        ));
    }
    validate_image_file(&canonical)?;
    Ok(format!("managed/{}", safe_file_name(&canonical)?))
}

fn backup_path_key(path: &Path) -> Result<PathBuf, String> {
    let resolved = match path.canonicalize() {
        Ok(resolved) => resolved,
        Err(_) => {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let parent = parent
                .canonicalize()
                .map_err(|error| format!("检查备份路径 {} 失败: {error}", path.display()))?;
            parent.join(
                path.file_name()
                    .ok_or_else(|| "备份文件名无效".to_string())?,
            )
        }
    };
    #[cfg(windows)]
    return Ok(PathBuf::from(resolved.to_string_lossy().to_lowercase()));
    #[cfg(not(windows))]
    Ok(resolved)
}

fn game_art_reference(value: &str) -> Result<&str, String> {
    if value.is_empty() {
        return Ok("");
    }
    let name = value
        .strip_prefix("managed/")
        .filter(|name| is_safe_art_name(name))
        .ok_or_else(|| format!("备份中的图片引用无效: {value}"))?;
    Ok(name)
}

fn restore_art_path(name: &str, art_dir: &Path) -> Result<String, String> {
    if name.is_empty() {
        return Ok(String::new());
    }
    let candidate = art_dir.join(name);
    if !candidate.is_file() {
        return Err(format!("备份缺少游戏引用的图片: {name}"));
    }
    validate_image_file(&candidate)?;
    Ok(candidate.to_string_lossy().into_owned())
}

fn safe_file_name(path: &Path) -> Result<String, String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_safe_art_name(name))
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("图片文件名无效: {}", path.display()))
}

fn is_safe_art_name(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

fn read_entry_limited<T: Read>(entry: &mut T, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = entry
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取备份清单失败: {error}"))?;
    if read as u64 > limit {
        return Err("备份清单超过大小上限".to_string());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::test_support::TestDir;
    use crate::games::{
        art::ArtManager,
        model::{new_id, Game, PlaySession, PlaySessionKind},
    };

    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0x00];

    #[test]
    fn backup_round_trip_restores_managed_images_offline() {
        let temp = TestDir::new("backup-round-trip");
        let first_data = temp.path().join("first-data");
        let mut store = GameStore::open(first_data.clone()).unwrap();
        let art = ArtManager::new(store.managed_art_dir.clone());
        let cover = art.cache_bytes(JPEG, "g1", "cover").unwrap();
        let exe = temp.path().join("game.exe");
        fs::write(&exe, b"exe").unwrap();
        let mut game = Game::imported(
            "Offline".to_string(),
            exe.to_string_lossy().into_owned(),
            temp.path().to_string_lossy().into_owned(),
        );
        game.id = "g1".to_string();
        game.cover_path = cover;
        store.library.games.push(game);
        store.library.sessions.push(PlaySession {
            id: new_id("session"),
            game_id: "g1".to_string(),
            started_at: 10_000,
            ended_at: Some(70_000),
            duration_seconds: 60,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        });
        store.save().unwrap();

        let backup = temp.path().join("library.yuagames");
        export_backup(&store, &backup).unwrap();
        let second_data = temp.path().join("second-data");
        fs::create_dir_all(&second_data).unwrap();
        let prepared = prepare_restore(&backup, &second_data).unwrap();
        let restored_cover = prepared.library.games[0].cover_path.clone();
        assert!(restored_cover.starts_with(second_data.to_string_lossy().as_ref()));
        assert_eq!(fs::read(&restored_cover).unwrap(), JPEG);
        assert_eq!(prepared.library.sessions[0].duration_seconds, 60);
        let mut restored = GameStore::open(second_data.clone()).unwrap();
        commit_restore(&mut restored, prepared).unwrap();
        let committed_path = &restored.library.games[0].cover_path;
        assert!(Path::new(committed_path).starts_with(&restored.managed_art_dir));
        assert!(!committed_path.contains(".restore-"));
        assert_eq!(fs::read(committed_path).unwrap(), JPEG);
        let reopened = GameStore::open(second_data).unwrap();
        assert_eq!(
            fs::read(&reopened.library.games[0].cover_path).unwrap(),
            JPEG
        );
    }

    #[test]
    fn corrupt_backup_is_rejected_before_commit() {
        let temp = TestDir::new("backup-corrupt");
        let bad_backup = temp.path().join("bad.yuagames");
        fs::write(&bad_backup, b"not a zip").unwrap();
        let error = prepare_restore(&bad_backup, temp.path()).unwrap_err();
        assert!(error.contains("格式无效"));
        let mut store = GameStore::open(temp.path().join("existing-data")).unwrap();
        let exe = temp.path().join("existing.exe");
        fs::write(&exe, b"exe").unwrap();
        store.library.games.push(Game::imported(
            "Existing".to_string(),
            exe.to_string_lossy().into_owned(),
            temp.path().to_string_lossy().into_owned(),
        ));
        store.save().unwrap();
        assert!(prepare_restore(&bad_backup, temp.path()).is_err());
        let reopened = GameStore::open(temp.path().join("existing-data")).unwrap();
        assert_eq!(reopened.library.games[0].title, "Existing");
    }

    #[test]
    fn export_rejects_active_session() {
        let temp = TestDir::new("backup-active");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        let exe = temp.path().join("game.exe");
        fs::write(&exe, b"exe").unwrap();
        store.library.games.push(Game::imported(
            "Active".to_string(),
            exe.to_string_lossy().into_owned(),
            temp.path().to_string_lossy().into_owned(),
        ));
        let game_id = store.library.games[0].id.clone();
        store.library.sessions.push(PlaySession {
            id: new_id("session"),
            game_id,
            started_at: 1,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        let error = export_backup(&store, &temp.path().join("blocked.yuagames")).unwrap_err();
        assert!(error.contains("正在进行"));
    }

    #[test]
    fn backup_ignores_unused_and_incomplete_cache_files_and_deduplicates_references() {
        let temp = TestDir::new("backup-references");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        let art = ArtManager::new(store.managed_art_dir.clone());
        let cover = art.cache_bytes(JPEG, "g1", "cover").unwrap();
        art.cache_bytes(JPEG, "unused", "cover").unwrap();
        fs::write(
            store.managed_art_dir.join(".interrupted.tmp"),
            b"partial image",
        )
        .unwrap();
        let mut game = Game::imported("Existing".into(), "game.exe".into(), String::new());
        game.cover_path = cover.clone();
        game.background_path = cover;
        store.library.games.push(game);
        let backup = temp.path().join("library.yuagames");
        export_backup(&store, &backup).unwrap();
        let archive = ZipArchive::new(File::open(&backup).unwrap()).unwrap();
        assert_eq!(archive.len(), 2);
        let restored = prepare_restore(&backup, temp.path()).unwrap();
        assert_eq!(
            restored.library.games[0].cover_path,
            restored.library.games[0].background_path
        );
    }

    #[test]
    fn export_protects_library_and_art_through_path_aliases() {
        let temp = TestDir::new("backup-protected-paths");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        store.save().unwrap();
        let library_path = store.data_dir.join("game-library.json");
        let before = fs::read(&library_path).unwrap();
        fs::create_dir(store.data_dir.join("sub")).unwrap();
        let mut targets = vec![
            store.data_dir.join("sub/../game-library.json"),
            store.data_dir.join("sub/../game-library.json.bak"),
            store.data_dir.join("sub/../game-art/backup.yuagames"),
        ];
        #[cfg(windows)]
        targets.extend([
            store.data_dir.join("GAME-LIBRARY.JSON"),
            store.data_dir.join("GAME-LIBRARY.JSON.BAK"),
            store.data_dir.join("GAME-ART/backup.yuagames"),
        ]);
        for target in targets {
            assert!(export_backup(&store, &target)
                .unwrap_err()
                .contains("不能覆盖"));
        }
        assert_eq!(fs::read(library_path).unwrap(), before);
        assert_eq!(fs::read_dir(&store.managed_art_dir).unwrap().count(), 0);
    }

    #[test]
    fn restore_rejects_case_collisions_and_cleans_staging() {
        let temp = TestDir::new("backup-case-collision");
        let path = temp.path().join("collision.yuagames");
        let mut archive = ZipWriter::new(File::create(&path).unwrap());
        for name in ["art/cover.jpg", "art/COVER.JPG"] {
            archive
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut archive, JPEG).unwrap();
        }
        archive.finish().unwrap();
        let error = prepare_restore(&path, temp.path()).unwrap_err();
        assert!(error.contains("重复条目"));
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    }

    #[test]
    fn backup_references_reject_windows_path_aliases() {
        for name in [
            "..",
            "cover.jpg:stream",
            "cover.jpg.",
            "cover.jpg ",
            "NUL.jpg",
            "COM1.png",
            "LPT9.webp",
            "foo/bar.jpg",
            "foo\\bar.jpg",
        ] {
            assert!(
                game_art_reference(&format!("managed/{name}")).is_err(),
                "{name}"
            );
        }
        assert_eq!(
            game_art_reference("managed/封面-cover.jpg").unwrap(),
            "封面-cover.jpg"
        );
    }

    #[test]
    fn failed_restore_save_rolls_back_library_and_images() {
        let temp = TestDir::new("restore-save-failure");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        let art = ArtManager::new(store.managed_art_dir.clone());
        let original_cover = art.cache_bytes(JPEG, "g1", "cover").unwrap();
        let new_cover = art
            .cache_bytes(&[JPEG, b"new"].concat(), "g1", "cover")
            .unwrap();
        let mut game = Game::imported("Backed up".into(), "game.exe".into(), String::new());
        game.cover_path = new_cover;
        store.library.games.push(game);
        let backup = temp.path().join("library.yuagames");
        export_backup(&store, &backup).unwrap();
        store.library.games[0].title = "Original".into();
        store.library.games[0].cover_path = original_cover.clone();
        store.save().unwrap();
        let prepared = prepare_restore(&backup, &store.data_dir).unwrap();
        let library_path = store.data_dir.join("game-library.json");
        fs::remove_file(&library_path).unwrap();
        fs::create_dir(&library_path).unwrap();
        assert!(commit_restore(&mut store, prepared)
            .unwrap_err()
            .contains("已保留原库"));
        assert_eq!(store.library.games[0].title, "Original");
        assert_eq!(store.library.games[0].cover_path, original_cover);
        assert_eq!(fs::read(&store.library.games[0].cover_path).unwrap(), JPEG);
        assert!(fs::read_dir(&store.data_dir)
            .unwrap()
            .flatten()
            .all(|entry| !entry
                .file_name()
                .to_string_lossy()
                .starts_with(".game-art-old")));
    }
}
