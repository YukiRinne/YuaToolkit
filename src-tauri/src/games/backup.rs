use super::{
    art::{sniff_image_extension, validate_image_file},
    model::{new_id, PersistedLibrary, MAX_LIBRARY_JSON_BYTES},
    store::{
        apply_aggregates, atomic_write, encode_library, encode_manifest, validate_library,
        GameStore, RESERVED_FILES,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
use zip::{
    read::ZipArchive,
    write::{SimpleFileOptions, ZipWriter},
    CompressionMethod,
};

const BACKUP_VERSION: u32 = 1;
const MAX_BACKUP_ENTRIES: usize = 10_000;
const MAX_BACKUP_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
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
    #[serde(deserialize_with = "read_backup_library")]
    library: PersistedLibrary,
    art_files: Vec<String>,
}

// Live v1 files can omit historical fields. A restore replaces the entire
// library, so the archive must explicitly supply both collections, even if [].
fn read_backup_library<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<PersistedLibrary, D::Error> {
    #[derive(Deserialize)]
    struct BackupLibrary {
        version: u32,
        games: Vec<super::model::Game>,
        sessions: Vec<super::model::PlaySession>,
        #[serde(default)]
        heartbeats: std::collections::BTreeMap<String, u64>,
    }
    let data = BackupLibrary::deserialize(deserializer)?;
    Ok(PersistedLibrary {
        version: data.version,
        games: data.games,
        sessions: data.sessions,
        heartbeats: data.heartbeats,
    })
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

pub(super) struct ExportPlan {
    data_dir: PathBuf,
    managed_art_dir: PathBuf,
    library: PersistedLibrary,
}

impl ExportPlan {
    // Copy one committed view on the writer queue. Managed images have immutable
    // names, so checking and compressing the referenced files can run off-queue.
    pub(super) fn capture(store: &GameStore) -> Result<Self, String> {
        store.ensure_writable()?;
        if store
            .library
            .sessions
            .iter()
            .any(|session| session.ended_at.is_none())
        {
            return Err("有游戏会话正在进行，结束游玩后才能导出备份".to_string());
        }
        Ok(Self {
            data_dir: store.data_dir.clone(),
            managed_art_dir: store.managed_art_dir.clone(),
            library: store.library.clone(),
        })
    }

    pub(super) fn write(self, destination: &Path) -> Result<(), String> {
        validate_library(&self.library)?;
        let destination_key = backup_path_key(destination)?;
        if destination_key.starts_with(backup_path_key(&self.managed_art_dir)?) {
            return Err("备份文件不能覆盖游戏库数据文件或受管理的图片缓存".to_string());
        }
        for name in RESERVED_FILES {
            if destination_key == backup_path_key(&self.data_dir.join(name))? {
                return Err(format!("备份文件不能覆盖游戏库数据文件 {name}"));
            }
        }

        let mut library = self.library;
        let mut art_files = Vec::new();
        for game in &mut library.games {
            game.cover_path = backup_art_path(&self.managed_art_dir, &game.cover_path)?;
            game.background_path = backup_art_path(&self.managed_art_dir, &game.background_path)?;
            for reference in [&game.cover_path, &game.background_path] {
                let name = game_art_reference(reference)?;
                if !name.is_empty() {
                    art_files.push(name.to_string());
                }
            }
        }
        art_files.sort();
        art_files.dedup();
        validate_art_files(&art_files)?;

        let mut manifest = BackupManifest {
            format: "yua-toolkit-game-library".to_string(),
            version: BACKUP_VERSION,
            library,
            art_files,
        };
        let manifest_bytes = encode_manifest(&manifest)?;
        // A compact manifest may fit even when the expanded absolute paths do not.
        validate_restored_size(&mut manifest.library, &self.managed_art_dir)?;
        atomic_write(destination, |archive_file| {
            let mut archive = ZipWriter::new(archive_file);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .unix_permissions(0o600);
            archive
                .start_file("library.json", options)
                .map_err(|error| format!("创建备份清单失败: {error}"))?;
            archive
                .write_all(&manifest_bytes)
                .map_err(|error| format!("写入备份清单失败: {error}"))?;

            let mut total = manifest_bytes.len() as u64;
            for name in &manifest.art_files {
                let source = self.managed_art_dir.join(name);
                let mut file = File::open(&source).map_err(|error| {
                    format!("打开待备份图片 {} 失败: {error}", source.display())
                })?;
                let size = file
                    .metadata()
                    .map_err(|error| {
                        format!("读取待备份图片 {} 的信息失败: {error}", source.display())
                    })?
                    .len();
                if size == 0 || size > MAX_BACKUP_IMAGE_BYTES {
                    return Err(format!("待备份图片大小无效: {name}"));
                }
                total = checked_total(total, size)?;
                let mut header = [0u8; 16];
                let prefix = &mut header[..size.min(16) as usize];
                file.read_exact(prefix)
                    .map_err(|error| format!("读取图片 {name} 失败: {error}"))?;
                if sniff_image_extension(prefix).is_none() {
                    return Err(format!("待备份图片格式无效: {name}"));
                }
                archive
                    .start_file(format!("art/{name}"), options)
                    .map_err(|error| format!("创建图片备份条目 {name} 失败: {error}"))?;
                let mut source_bytes = (&prefix[..]).chain(file).take(size + 1);
                let copied = io::copy(&mut source_bytes, &mut archive)
                    .map_err(|error| format!("写入图片备份 {} 失败: {error}", source.display()))?;
                if copied != size {
                    return Err(format!("备份期间图片已变化，请重试: {name}"));
                }
            }
            archive
                .finish()
                .map_err(|error| format!("完成备份文件失败: {error}"))?;
            Ok(())
        })
    }
}

#[cfg(test)]
fn export_backup(store: &GameStore, destination: &Path) -> Result<(), String> {
    ExportPlan::capture(store)?.write(destination)
}

fn checked_total(total: u64, size: u64) -> Result<u64, String> {
    total
        .checked_add(size)
        .filter(|sum| *sum <= MAX_BACKUP_TOTAL_BYTES)
        .ok_or_else(|| "备份解压后超过 2 GB 上限".to_string())
}

fn validate_art_files(names: &[String]) -> Result<(), String> {
    // The manifest occupies one ZIP entry of its own.
    if names.len() >= MAX_BACKUP_ENTRIES {
        return Err("备份条目数量过多".to_string());
    }
    let mut unique = HashSet::new();
    for name in names {
        if !is_safe_art_name(name) || !unique.insert(name.to_lowercase()) {
            return Err(format!("备份图片名无效或重复: {name}"));
        }
    }
    Ok(())
}

fn validate_restored_size(library: &mut PersistedLibrary, target: &Path) -> Result<(), String> {
    for game in &mut library.games {
        for path in [&mut game.cover_path, &mut game.background_path] {
            if !path.is_empty() {
                *path = target
                    .join(game_art_reference(path)?)
                    .to_string_lossy()
                    .into_owned();
            }
        }
    }
    apply_aggregates(library);
    encode_library(library)
        .map(|_| ())
        .map_err(|error| format!("恢复后的{error}"))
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
    let mut names = HashSet::new();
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
        let declared_size = entry.size();
        total_size = checked_total(total_size, declared_size)?;

        if name == "library.json" {
            if declared_size > MAX_LIBRARY_JSON_BYTES {
                return Err("备份清单超过大小上限".to_string());
            }
            let bytes = read_entry_limited(&mut entry, MAX_LIBRARY_JSON_BYTES)?;
            if bytes.len() as u64 != declared_size {
                return Err("备份清单大小与声明不符".to_string());
            }
            manifest_bytes = Some(bytes);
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
        if name != format!("art/{file_name}") || declared_size > MAX_BACKUP_IMAGE_BYTES {
            return Err(format!("备份图片路径或大小无效: {name}"));
        }
        let destination = art_dir.join(&file_name);
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| format!("创建恢复图片 {} 失败: {error}", destination.display()))?;
        let copied = io::copy(&mut entry.by_ref().take(declared_size + 1), &mut output)
            .map_err(|error| format!("解压图片 {name} 失败: {error}"))?;
        output
            .sync_all()
            .map_err(|error| format!("同步恢复图片 {name} 失败: {error}"))?;
        if copied != declared_size {
            return Err(format!("备份图片 {name} 大小与声明不符"));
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
    if manifest.version != BACKUP_VERSION {
        return Err(format!("不支持的备份版本: {}", manifest.version));
    }
    validate_library(&manifest.library)?;
    if manifest
        .library
        .sessions
        .iter()
        .any(|session| session.ended_at.is_none())
    {
        return Err("备份中仍有未结束的游玩记录".to_string());
    }
    validate_art_files(&manifest.art_files)?;
    manifest.art_files.sort();
    extracted.sort();
    if manifest.art_files != extracted {
        return Err("备份图片清单与实际内容不一致".to_string());
    }

    validate_restored_size(&mut manifest.library, &data_dir.join("game-art"))?;
    for game in &mut manifest.library.games {
        for path in [&mut game.cover_path, &mut game.background_path] {
            if !path.is_empty() {
                let name = safe_file_name(Path::new(path))?;
                *path = restore_art_path(&name, &art_dir)?;
            }
        }
    }
    cleanup.keep = true;
    Ok(PreparedRestore {
        library: manifest.library,
        art_dir,
        temp_root,
    })
}

pub(crate) fn commit_restore(
    store: &mut GameStore,
    mut prepared: PreparedRestore,
) -> Result<(), String> {
    store.ensure_writable()?;
    if !store.library.heartbeats.is_empty()
        || store
            .library
            .sessions
            .iter()
            .any(|session| session.ended_at.is_none())
    {
        return Err("有游戏会话正在进行，结束游玩后才能恢复备份".to_string());
    }

    // Keep all images referenced by the current JSON and the rotated .bak valid.
    // Installing immutable cache entries first leaves the old library usable even
    // if the process exits before the atomic JSON replacement.
    let managed_dir = store.managed_art_dir.clone();
    let mut created = Vec::new();
    let result = store.transaction(|library| {
        let mut restored = HashMap::new();
        for game in &mut prepared.library.games {
            for path in [&mut game.cover_path, &mut game.background_path] {
                if path.is_empty() {
                    continue;
                }
                let name = safe_file_name(Path::new(path))?;
                if let Some(existing) = restored.get(&name) {
                    path.clone_from(existing);
                    continue;
                }
                let source = prepared.art_dir.join(&name);
                let target = install_art(&source, &managed_dir.join(&name), &mut created)?;
                *path = target.to_string_lossy().into_owned();
                restored.insert(name, path.clone());
            }
        }
        *library = std::mem::take(&mut prepared.library);
        Ok(())
    });
    if let Err(error) = result {
        let mut failures = Vec::new();
        for path in created {
            if let Err(cleanup) = fs::remove_file(&path) {
                failures.push(format!("{}: {cleanup}", path.display()));
            }
        }
        let mut message = format!("写入恢复后的游戏库失败，已保留原库: {error}");
        if !failures.is_empty() {
            message.push_str(&format!("。新图片清理失败: {}", failures.join("，")));
        }
        return Err(message);
    }
    Ok(())
}

pub(super) fn install_art(
    source: &Path,
    target: &Path,
    created: &mut Vec<PathBuf>,
) -> Result<PathBuf, String> {
    validate_image_file(source)?;
    let target = match fs::symlink_metadata(target) {
        Ok(metadata) => {
            if metadata.is_file()
                && same_image(source, target).map_err(|error| format!("比对图片失败: {error}"))?
            {
                return Ok(target.to_path_buf());
            }
            // A backup from another library can use an existing name for a different image.
            alternative_art_path(target)?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => target.to_path_buf(),
        Err(error) => return Err(format!("检查现有图片 {} 失败: {error}", target.display())),
    };
    // Staging is on the same volume. Filesystems without hard links can still
    // copy to a new path, with the same no-overwrite guarantee.
    if fs::hard_link(source, &target).is_ok() {
        created.push(target.clone());
    } else {
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|error| format!("创建恢复图片 {} 失败: {error}", target.display()))?;
        created.push(target.clone());
        File::open(source)
            .and_then(|mut input| io::copy(&mut input, &mut output))
            .and_then(|_| output.sync_all())
            .map_err(|error| format!("写入恢复图片 {} 失败: {error}", target.display()))?;
    }
    Ok(target)
}

fn alternative_art_path(target: &Path) -> Result<PathBuf, String> {
    // Even at the byte limit, a name collision should not lengthen the JSON.
    // Generated IDs are ASCII. Short source names can use just the suffix.
    let budget = target.file_stem().unwrap_or_default().len();
    for _ in 0..64 {
        let id = new_id("restored");
        let suffix = &id[id.len().saturating_sub(budget)..];
        let mut candidate = target.with_file_name(suffix);
        if let Some(extension) = target.extension() {
            candidate.set_extension(extension);
        }
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(candidate),
            Err(error) => return Err(format!("检查恢复图片名失败: {error}")),
        }
    }
    Err(format!("无法为同名图片分配新文件名: {}", target.display()))
}

fn same_image(left: &Path, right: &Path) -> io::Result<bool> {
    let mut left = File::open(left)?;
    let mut right = File::open(right)?;
    let mut remaining = left.metadata()?.len();
    if remaining != right.metadata()?.len() {
        return Ok(false);
    }
    let mut a = [0u8; 8192];
    let mut b = [0u8; 8192];
    while remaining > 0 {
        let count = remaining.min(a.len() as u64) as usize;
        left.read_exact(&mut a[..count])?;
        right.read_exact(&mut b[..count])?;
        if a[..count] != b[..count] {
            return Ok(false);
        }
        remaining -= count as u64;
    }
    Ok(true)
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
    if canonical.parent() != Some(managed.as_path()) {
        return Err(format!(
            "游戏库图片不在缓存目录的顶层，无法完整备份: {}",
            path.display()
        ));
    }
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
        drop(restored);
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
        drop(store);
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
    fn queued_export_captures_one_library_view_before_compression() {
        let temp = TestDir::new("backup-export-plan");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        store.library.games.push(Game::imported(
            "Before".into(),
            "game.exe".into(),
            String::new(),
        ));
        store.save().unwrap();
        let planned = ExportPlan::capture(&store).unwrap();
        store
            .transaction(|library| {
                library.games[0].title = "After".into();
                Ok(())
            })
            .unwrap();
        let archive = temp.path().join("captured.yuagames");
        planned.write(&archive).unwrap();
        let restored = prepare_restore(&archive, temp.path()).unwrap();
        assert_eq!(restored.library.games[0].title, "Before");
        assert_eq!(store.library.games[0].title, "After");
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
            store.data_dir.join("sub/../game-library.lock"),
            store.data_dir.join("sub/../game-heartbeats.json"),
            store.data_dir.join("sub/../translation-cache.zh-CN.json"),
            store.data_dir.join("sub/../game-art/backup.yuagames"),
        ];
        #[cfg(windows)]
        targets.extend([
            store.data_dir.join("GAME-LIBRARY.JSON"),
            store.data_dir.join("GAME-LIBRARY.JSON.BAK"),
            store.data_dir.join("GAME-LIBRARY.LOCK"),
            store.data_dir.join("GAME-HEARTBEATS.JSON"),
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
        game.cover_path = new_cover.clone();
        store.library.games.push(game);
        let backup = temp.path().join("library.yuagames");
        export_backup(&store, &backup).unwrap();
        store.library.games[0].title = "Original".into();
        store.library.games[0].cover_path = original_cover.clone();
        store.save().unwrap();
        let prepared = prepare_restore(&backup, &store.data_dir).unwrap();
        let library_path = store.data_dir.join("game-library.json");
        let original_json = fs::read(&library_path).unwrap();
        // Force the staged image to be installed before the failed .bak rotation.
        fs::remove_file(&new_cover).unwrap();
        let backup_path = store.data_dir.join("game-library.json.bak");
        fs::remove_file(&backup_path).unwrap();
        fs::create_dir(&backup_path).unwrap();
        assert!(commit_restore(&mut store, prepared)
            .unwrap_err()
            .contains("已保留原库"));
        assert_eq!(store.library.games[0].title, "Original");
        assert_eq!(store.library.games[0].cover_path, original_cover);
        assert_eq!(fs::read(&store.library.games[0].cover_path).unwrap(), JPEG);
        assert_eq!(fs::read(library_path).unwrap(), original_json);
        assert!(!Path::new(&new_cover).exists());
        assert!(fs::read_dir(&store.data_dir)
            .unwrap()
            .flatten()
            .all(|entry| !entry.file_name().to_string_lossy().starts_with(".restore-")));
    }

    #[test]
    fn restored_images_never_overwrite_files_needed_by_the_rotated_backup() {
        let temp = TestDir::new("restore-art-conflict");
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        let mut store = GameStore::open(source).unwrap();
        let cover = store.managed_art_dir.join("shared.jpg");
        let replacement = [JPEG, b"new"].concat();
        fs::write(&cover, &replacement).unwrap();
        let mut game = Game::imported("New".into(), "game.exe".into(), String::new());
        game.cover_path = cover.to_string_lossy().into_owned();
        game.background_path = game.cover_path.clone();
        store.library.games.push(game);
        let archive = temp.path().join("new.yuagames");
        export_backup(&store, &archive).unwrap();

        let mut destination = GameStore::open(target.clone()).unwrap();
        let original = destination.managed_art_dir.join("shared.jpg");
        fs::write(&original, JPEG).unwrap();
        let mut game = Game::imported("Old".into(), "game.exe".into(), String::new());
        game.cover_path = original.to_string_lossy().into_owned();
        destination.library.games.push(game);
        destination.save().unwrap();
        let prepared = prepare_restore(&archive, &target).unwrap();
        commit_restore(&mut destination, prepared).unwrap();
        let game = &destination.library.games[0];
        assert_eq!(game.title, "New");
        assert_eq!(game.cover_path, game.background_path);
        assert_eq!(fs::read(&game.cover_path).unwrap(), replacement);
        assert_eq!(fs::read(&original).unwrap(), JPEG);
        drop(destination);
        fs::write(target.join("game-library.json"), b"{broken").unwrap();
        let recovered = GameStore::open(target).unwrap();
        assert_eq!(recovered.library.games[0].title, "Old");
        assert_eq!(
            fs::read(&recovered.library.games[0].cover_path).unwrap(),
            JPEG
        );
    }

    #[test]
    fn export_and_restore_share_entry_count_total_size_and_case_rules() {
        let mut images = (0..MAX_BACKUP_ENTRIES - 1)
            .map(|index| format!("image-{index}.jpg"))
            .collect::<Vec<_>>();
        validate_art_files(&images).unwrap();
        images.push("one-too-many.jpg".into());
        assert!(validate_art_files(&images).unwrap_err().contains("数量"));
        assert!(validate_art_files(&["a.jpg".into(), "A.JPG".into()]).is_err());
        assert_eq!(
            checked_total(MAX_BACKUP_TOTAL_BYTES - 1, 1).unwrap(),
            MAX_BACKUP_TOTAL_BYTES
        );
        assert!(checked_total(MAX_BACKUP_TOTAL_BYTES, 1).is_err());
        assert!(checked_total(1, u64::MAX).is_err());
    }

    #[test]
    fn export_and_restore_preserve_read_only_libraries_and_validate_records() {
        let temp = TestDir::new("restore-read-only");
        let mut store = GameStore::open(temp.path().join("source")).unwrap();
        let archive = temp.path().join("backup.yuagames");
        export_backup(&store, &archive).unwrap();
        let before = fs::read(&archive).unwrap();
        let game = Game::imported("Game".into(), "game.exe".into(), String::new());
        store.library.games.extend([game.clone(), game]);
        assert!(export_backup(&store, &archive)
            .unwrap_err()
            .contains("重复游戏 ID"));

        let path = temp.path().join("game-library.json");
        let future = br#"{"version":2,"futureField":true}"#;
        fs::write(&path, future).unwrap();
        let mut protected = GameStore::open(temp.path().clone()).unwrap();
        assert!(export_backup(&protected, &archive)
            .unwrap_err()
            .contains("只读"));
        assert_eq!(fs::read(&archive).unwrap(), before);
        let prepared = prepare_restore(&archive, temp.path()).unwrap();
        assert!(commit_restore(&mut protected, prepared)
            .unwrap_err()
            .contains("只读"));
        assert_eq!(fs::read(path).unwrap(), future);
    }

    #[test]
    fn incomplete_or_incompatible_manifests_cannot_clear_a_library() {
        let temp = TestDir::new("backup-schema");
        let archive = temp.path().join("library.yuagames");
        for (version, library) in [
            (1, serde_json::json!({"version":1})),
            (1, serde_json::json!({"version":1,"games":[]})),
            (1, serde_json::json!({"version":1,"sessions":[]})),
            (2, serde_json::json!({"version":1,"games":[],"sessions":[]})),
            (1, serde_json::json!({"version":2,"games":[],"sessions":[]})),
        ] {
            let mut writer = ZipWriter::new(File::create(&archive).unwrap());
            writer
                .start_file("library.json", SimpleFileOptions::default())
                .unwrap();
            serde_json::to_writer(
                &mut writer,
                &serde_json::json!({
                    "format":"yua-toolkit-game-library", "version":version,
                    "library":library, "artFiles":[]
                }),
            )
            .unwrap();
            writer.finish().unwrap();
            assert!(prepare_restore(&archive, temp.path()).is_err());
            assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn exact_byte_limit_with_escaped_text_reopens_and_round_trips() {
        let temp = TestDir::new("backup-boundary");
        let source = temp.path().join("source");
        let target = temp.path().join("target-with-longer-path");
        let archive = temp.path().join("library.yuagames");
        let mut store = GameStore::open(source.clone()).unwrap();
        let mut game = Game::imported("边界".into(), "game.exe".into(), String::new());
        let image = store.managed_art_dir.join("a.jpg");
        fs::write(&image, JPEG).unwrap();
        game.cover_path = image.to_string_lossy().into_owned();
        game.description = "换行\n引号\"和反斜杠\\".into();
        store.library.games.push(game);
        let pretty = encode_library(&store.library).unwrap().len();
        let whitespace = pretty - (serde_json::to_vec(&store.library).unwrap().len() + 1);
        let padding = MAX_LIBRARY_JSON_BYTES as usize - pretty;
        store.library.games[0]
            .description
            .push_str(&"x".repeat(padding - 1));
        store.save().unwrap();
        let path = source.join("game-library.json");
        let backup = source.join("game-library.json.bak");
        assert_eq!(
            fs::metadata(&path).unwrap().len(),
            MAX_LIBRARY_JSON_BYTES - 1
        );
        store.library.games[0].description.push('x');
        store.save().unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), MAX_LIBRARY_JSON_BYTES);
        let expected_len = store.library.games[0].description.len();
        let failure = store
            .transaction(|library| {
                // Even the compact layout would now exceed the limit by one byte.
                library.games[0]
                    .description
                    .push_str(&"x".repeat(whitespace + 1));
                Ok(())
            })
            .unwrap_err();
        assert!(failure.contains("超过"));
        assert_eq!(store.library.games[0].description.len(), expected_len);
        assert_eq!(
            fs::metadata(backup).unwrap().len(),
            MAX_LIBRARY_JSON_BYTES - 1
        );
        drop(store);
        let mut reopened = GameStore::open(source.clone()).unwrap();
        assert_eq!(reopened.library.games[0].description.len(), expected_len);
        export_backup(&reopened, &archive).unwrap();
        // Changing an image after export must not lengthen the JSON on restore.
        fs::write(&image, [JPEG, b"changed"].concat()).unwrap();
        let prepared = prepare_restore(&archive, &source).unwrap();
        commit_restore(&mut reopened, prepared).unwrap();
        assert_eq!(
            fs::read(&reopened.library.games[0].cover_path).unwrap(),
            JPEG
        );
        assert_eq!(fs::read(image).unwrap(), [JPEG, b"changed"].concat());
        assert_eq!(fs::metadata(&path).unwrap().len(), MAX_LIBRARY_JSON_BYTES);
        drop(reopened);

        // A longer data directory can use compact v1 JSON and still reopen.
        let mut destination = GameStore::open(target.clone()).unwrap();
        let prepared = prepare_restore(&archive, &target).unwrap();
        commit_restore(&mut destination, prepared).unwrap();
        let target_json = target.join("game-library.json");
        let remaining =
            (MAX_LIBRARY_JSON_BYTES - fs::metadata(&target_json).unwrap().len()) as usize;
        assert!(remaining > 0);
        assert_eq!(destination.library.games[0].description.len(), expected_len);
        destination.library.games[0]
            .description
            .push_str(&"x".repeat(remaining));
        destination.save().unwrap();
        assert_eq!(
            fs::metadata(&target_json).unwrap().len(),
            MAX_LIBRARY_JSON_BYTES
        );
        drop(destination);
        let mut restored = GameStore::open(target).unwrap();
        assert_eq!(
            restored.library.games[0].description.len(),
            expected_len + remaining
        );
        assert_eq!(
            fs::read(&restored.library.games[0].cover_path).unwrap(),
            JPEG
        );
        // If even the compact projection cannot fit, preflight must fail.
        restored.library.games[0].cover_path = "managed/a.jpg".into();
        let too_long = restored.managed_art_dir.join("another-directory");
        assert!(validate_restored_size(&mut restored.library, &too_long)
            .unwrap_err()
            .contains("超过"));
        assert_eq!(
            fs::metadata(target_json).unwrap().len(),
            MAX_LIBRARY_JSON_BYTES
        );
    }

    #[test]
    fn oversized_manifest_is_rejected_before_replacing_backup() {
        let temp = TestDir::new("backup-size-limit");
        let mut store = GameStore::open(temp.path().join("data")).unwrap();
        let mut game = Game::imported("Large".into(), "game.exe".into(), String::new());
        game.description = "x".repeat(MAX_LIBRARY_JSON_BYTES as usize);
        store.library.games.push(game);

        let destination = temp.path().join("existing.yuagames");
        fs::write(&destination, b"existing backup").unwrap();
        let error = export_backup(&store, &destination).unwrap_err();
        assert!(error.contains("备份清单超过"));
        assert_eq!(fs::read(destination).unwrap(), b"existing backup");
    }

    #[test]
    fn oversized_manifest_entry_is_rejected_before_json_parsing() {
        let temp = TestDir::new("backup-oversized-manifest");
        let path = temp.path().join("oversized.yuagames");
        let mut archive = ZipWriter::new(File::create(&path).unwrap());
        archive
            .start_file("library.json", SimpleFileOptions::default())
            .unwrap();
        let body = vec![b'x'; MAX_LIBRARY_JSON_BYTES as usize + 1];
        std::io::Write::write_all(&mut archive, &body).unwrap();
        archive.finish().unwrap();

        let error = prepare_restore(&path, temp.path()).unwrap_err();
        assert!(error.contains("备份清单超过"));
    }
}
