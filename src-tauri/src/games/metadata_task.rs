//! Remote fetch, localization and image I/O run outside the writer. The
//! resulting values are applied only after the service verifies the ticket.
use super::{art::ArtManager, localization, metadata, model, MetadataCandidate};
use std::path::{Path, PathBuf};

pub(super) struct PreparedMetadata {
    pub(super) localized: localization::LocalizedMetadata,
    pub(super) cover: Option<String>,
    pub(super) background: Option<String>,
    pub(super) warnings: Vec<String>,
}

impl PreparedMetadata {
    pub(super) fn apply(self, game: &mut model::Game) {
        let mut warnings = self.warnings;
        warnings.extend(apply_metadata_text(game, self.localized));
        if let Some(cover) = self.cover {
            game.cover_path = cover;
        }
        if let Some(background) = self.background {
            game.background_path = background;
        }
        game.metadata_warnings = warnings;
    }
}

pub(super) fn prepare(
    id: &str,
    candidate: MetadataCandidate,
    managed_dir: PathBuf,
    data_dir: &Path,
) -> Result<PreparedMetadata, String> {
    let client = metadata::MetadataClient::new()?;
    let mut warnings = Vec::new();
    let full = match client.fetch_candidate(&candidate.source, &candidate.source_id) {
        Ok(full) => merge_candidate(full, &candidate),
        Err(error) => {
            eprintln!(
                "[YuaToolkit] 获取完整元数据失败，使用搜索结果继续: {}",
                error
            );
            warnings.push("完整资料暂时无法获取，已应用搜索结果，可稍后重新匹配".to_string());
            candidate.clone()
        }
    };
    let art = ArtManager::new(managed_dir);
    let (localized, cover, background) = std::thread::scope(|scope| {
        let localization = scope.spawn(|| match localization::LocalizationClient::new(data_dir) {
            Ok(mut client) => client.localize(full.clone()),
            Err(error) => localization::LocalizedMetadata::offline(full.clone(), error),
        });
        let mut download = |url: &str, kind: &str| {
            if url.is_empty() {
                return None;
            }
            match client.download_image(url, id, kind, &art) {
                Ok(path) => Some(path),
                Err(error) => {
                    warnings.push(format!(
                        "{}下载失败，已保留原图片：{error}",
                        if kind == "cover" { "封面" } else { "背景" }
                    ));
                    None
                }
            }
        };
        let cover = download(&full.cover_url, "cover");
        let background = download(&full.background_url, "background");
        (localization.join(), cover, background)
    });
    let localized = localized.map_err(|_| "中文转换任务失败，请重新匹配资料".to_string())?;

    Ok(PreparedMetadata {
        localized,
        cover,
        background,
        warnings,
    })
}

pub(super) fn apply_metadata_text(
    game: &mut model::Game,
    mut localized: localization::LocalizedMetadata,
) -> Vec<String> {
    let full = localized.candidate;
    // Keep the displayed description, its original and the attribution together.
    // A failed first import still has the source text available for reading.
    let keep_description = localized.description_incomplete && !game.description.trim().is_empty();
    if keep_description {
        localized
            .warnings
            .push("已保留已有介绍和翻译来源，可稍后重新匹配资料".into());
    }
    let description_updated = !keep_description && !full.description.trim().is_empty();
    let tags_updated = !full.tags.is_empty();
    let description_source = if description_updated {
        &localized.translation_source
    } else {
        &game.translation_source
    };
    let mut sources = description_source
        .split('；')
        .filter(|source| !source.is_empty() && *source != "内置标签词库")
        .map(str::to_string)
        .collect::<Vec<_>>();
    let tag_source = if tags_updated {
        &localized.translation_source
    } else {
        &game.translation_source
    };
    if tag_source
        .split('；')
        .any(|source| source == "内置标签词库")
    {
        sources.push("内置标签词库".into());
    }
    game.translation_source = sources.join("；");
    if !full.title.trim().is_empty() {
        game.title = full.title.trim().to_string();
    }
    if !full.original_title.trim().is_empty() {
        game.original_title = full.original_title.trim().to_string();
    }
    if description_updated {
        game.description = full.description;
        game.description_original = localized.description_original;
    }
    if !full.developer.trim().is_empty() {
        game.developer = full.developer;
    }
    if !full.release_date.trim().is_empty() {
        game.release_date = full.release_date;
    }
    if tags_updated {
        game.tags = full.tags;
    }
    game.metadata_source = full.source;
    game.metadata_id = full.source_id;
    localized.warnings
}

fn merge_candidate(mut full: MetadataCandidate, fallback: &MetadataCandidate) -> MetadataCandidate {
    if full.title.trim().is_empty() {
        full.title = fallback.title.clone();
    }
    if full.original_title.trim().is_empty() {
        full.original_title = fallback.original_title.clone();
    }
    if full.description.trim().is_empty() {
        full.description = fallback.description.clone();
    }
    if full.developer.trim().is_empty() {
        full.developer = fallback.developer.clone();
    }
    if full.release_date.trim().is_empty() {
        full.release_date = fallback.release_date.clone();
    }
    if full.cover_url.trim().is_empty() {
        full.cover_url = fallback.cover_url.clone();
    }
    if full.background_url.trim().is_empty() {
        full.background_url = fallback.background_url.clone();
    }
    if full.tags.is_empty() {
        full.tags = fallback.tags.clone();
    }
    if full.image_urls.is_empty() {
        full.image_urls = fallback.image_urls.clone();
    }
    if full.aliases.is_empty() {
        full.aliases = fallback.aliases.clone();
    }
    full.score = full.score.or(fallback.score);
    full
}
