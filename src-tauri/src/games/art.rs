use super::store::atomic_write;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_LOCAL_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_REMOTE_IMAGE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct ArtManager {
    pub(crate) managed_dir: PathBuf,
}

impl ArtManager {
    pub(crate) fn new(managed_dir: PathBuf) -> Self {
        Self { managed_dir }
    }

    pub(crate) fn cache_local(
        &self,
        source: &Path,
        game_id: &str,
        kind: &str,
    ) -> Result<String, String> {
        validate_kind(kind)?;
        let metadata = fs::metadata(source)
            .map_err(|error| format!("读取本地图片 {} 的信息失败: {error}", source.display()))?;
        if !metadata.is_file() {
            return Err(format!("所选路径不是图片文件: {}", source.display()));
        }
        if metadata.len() == 0 {
            return Err(format!("所选图片为空: {}", source.display()));
        }
        if metadata.len() > MAX_LOCAL_IMAGE_BYTES {
            return Err(format!(
                "所选图片超过 {} MB 上限: {}",
                MAX_LOCAL_IMAGE_BYTES / 1024 / 1024,
                source.display()
            ));
        }
        let bytes = fs::read(source)
            .map_err(|error| format!("读取本地图片 {} 失败: {error}", source.display()))?;
        self.cache_bytes(&bytes, game_id, kind)
    }

    pub(crate) fn cache_bytes(
        &self,
        bytes: &[u8],
        game_id: &str,
        kind: &str,
    ) -> Result<String, String> {
        validate_kind(kind)?;
        if bytes.is_empty() {
            return Err("下载到的图片为空".to_string());
        }
        if bytes.len() > MAX_LOCAL_IMAGE_BYTES as usize {
            return Err(format!(
                "图片超过 {} MB 上限",
                MAX_LOCAL_IMAGE_BYTES / 1024 / 1024
            ));
        }
        let extension = sniff_image_extension(bytes)
            .ok_or_else(|| "图片内容不是受支持的 PNG/JPEG/GIF/WebP/BMP 格式".to_string())?;
        let hash = format!("{:x}", Sha256::digest(bytes));
        let safe_game_id = sanitize_component(game_id);
        let filename = format!(
            "{safe_game_id}-{kind}-{}.{}",
            &hash[..24.min(hash.len())],
            extension
        );
        let destination = self.managed_dir.join(&filename);
        if destination.is_file() {
            let existing = fs::read(&destination)
                .map_err(|error| format!("检查已有图片 {} 失败: {error}", destination.display()))?;
            if existing == bytes {
                return Ok(destination.to_string_lossy().into_owned());
            }
        }

        fs::create_dir_all(&self.managed_dir).map_err(|error| {
            format!(
                "创建图片缓存目录 {} 失败: {error}",
                self.managed_dir.display()
            )
        })?;
        atomic_write(&destination, |file| {
            file.write_all(bytes)
                .map_err(|error| format!("写入图片缓存失败: {error}"))
        })?;
        Ok(destination.to_string_lossy().into_owned())
    }
}

pub(crate) fn sniff_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

pub(crate) fn validate_image_file(path: &Path) -> Result<(), String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("读取图片 {} 的信息失败: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!("图片文件不存在或为空: {}", path.display()));
    }
    if metadata.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err(format!("图片文件过大: {}", path.display()));
    }
    let file = fs::File::open(path)
        .map_err(|error| format!("打开图片 {} 失败: {error}", path.display()))?;
    let mut header = [0_u8; 16];
    let read = file
        .take(header.len() as u64)
        .read(&mut header)
        .map_err(|error| format!("读取图片 {} 失败: {error}", path.display()))?;
    if sniff_image_extension(&header[..read]).is_none() {
        return Err(format!("不支持的图片格式: {}", path.display()));
    }
    Ok(())
}

pub(crate) fn sanitize_component(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(80)
        .collect();
    if sanitized.is_empty() {
        "game".to_string()
    } else {
        sanitized
    }
}

fn validate_kind(kind: &str) -> Result<(), String> {
    match kind {
        "cover" | "background" => Ok(()),
        other => Err(format!("不支持的图片类型: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::test_support::TestDir;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

    #[test]
    fn image_signature_rejects_disguised_text() {
        assert_eq!(sniff_image_extension(PNG), Some("png"));
        assert_eq!(sniff_image_extension(b"not an image"), None);
    }

    #[test]
    fn managed_images_are_deduplicated_by_content() {
        let temp = TestDir::new("art-dedupe");
        let manager = ArtManager::new(temp.path().join("game-art"));
        let first = manager.cache_bytes(PNG, "game-1", "cover").unwrap();
        let second = manager.cache_bytes(PNG, "game-1", "cover").unwrap();
        assert_eq!(first, second);
        assert!(Path::new(&first).starts_with(&manager.managed_dir));
        assert_eq!(fs::read_dir(&manager.managed_dir).unwrap().count(), 1);
    }

    #[test]
    fn local_image_copy_cannot_escape_managed_directory() {
        let temp = TestDir::new("art-escaping");
        let source = temp.path().join("cover.png");
        fs::write(&source, PNG).unwrap();
        let manager = ArtManager::new(temp.path().join("game-art"));
        let cached = manager
            .cache_local(&source, "../../escape", "../../kind")
            .unwrap_err();
        assert!(cached.contains("不支持的图片类型"));

        let cached = manager
            .cache_local(&source, "../../escape", "background")
            .unwrap();
        assert!(Path::new(&cached).starts_with(manager.managed_dir));
    }
}
