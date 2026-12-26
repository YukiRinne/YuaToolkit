//! Operations spanning a short read, slow preparation and a conditional commit.
use super::{
    art::ArtManager,
    backup, changes, import, metadata, metadata_task,
    model::{new_id, ImportResult, LibrarySnapshot, MetadataCandidate, MetadataSearchResult},
    revision::Ticket,
    service::LibraryService,
    GameState,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

impl GameState {
    pub(super) fn import(
        &self,
        paths: Vec<String>,
        scan_folders: bool,
    ) -> Result<ImportResult, String> {
        if paths.is_empty() {
            return Err("没有选择要导入的游戏路径".to_string());
        }
        let context = self.run(LibraryService::import_context)?;
        let scan = changes::filter_duplicates(
            import::discover_games(&paths, scan_folders),
            context.existing,
        );
        self.run(move |service| service.import(context.revision, scan))
    }

    pub(super) fn search(
        &self,
        game_id: Option<String>,
        query: String,
        source: String,
    ) -> Result<MetadataSearchResult, String> {
        let ticket = game_id
            .map(|id| self.run(move |service| service.begin_search(id)))
            .transpose()?;
        let result = metadata::MetadataClient::new()?.search(&query, &source)?;
        if let Some(ticket) = ticket {
            self.run(move |service| service.verify(&ticket))?;
        }
        Ok(result)
    }

    pub(super) fn search_import(&self, id: String) -> Result<MetadataSearchResult, String> {
        let (ticket, queries) = self.run(move |service| service.begin_import_search(id))?;
        let result = metadata::MetadataClient::new()?.search_import(&queries)?;
        self.run(move |service| service.verify(&ticket))?;
        Ok(result)
    }

    pub(super) fn apply_metadata(
        &self,
        id: String,
        expected: u64,
        candidate: MetadataCandidate,
    ) -> Result<LibrarySnapshot, String> {
        if !metadata::valid_source_id(&candidate.source, &candidate.source_id) {
            return Err("元数据候选的来源或 ID 无效，请重新搜索".to_string());
        }
        self.prepare_metadata(id, expected, move |id, stage, root| {
            metadata_task::prepare(id, candidate, stage, root)
        })
    }

    // The same boundary is used by the deterministic delayed-fetch regression.
    pub(super) fn prepare_metadata(
        &self,
        id: String,
        expected: u64,
        prepare: impl FnOnce(&str, PathBuf, &Path) -> Result<metadata_task::PreparedMetadata, String>,
    ) -> Result<LibrarySnapshot, String> {
        let (ticket, data_dir) = self.run(move |service| service.begin_job(id, Some(expected)))?;
        let mut stage = ImageStage::new(&data_dir, self.managed_art_dir())?;
        let mut metadata = prepare(&ticket.id, stage.path.clone(), &data_dir)?;
        self.run(move |service| {
            service.verify(&ticket)?;
            metadata.cover = metadata
                .cover
                .map(|path| stage.publish(&path))
                .transpose()?;
            metadata.background = metadata
                .background
                .map(|path| stage.publish(&path))
                .transpose()?;
            let snapshot = service.commit_job(ticket, |game| metadata.apply(game))?;
            stage.committed();
            Ok(snapshot)
        })
    }

    pub(super) fn select_image(
        &self,
        id: String,
        kind: String,
        select: impl FnOnce() -> Option<PathBuf>,
    ) -> Result<Option<LibrarySnapshot>, String> {
        if !matches!(kind.as_str(), "cover" | "background") {
            return Err(format!("不支持的图片类型: {kind}"));
        }
        let (ticket, root) = self.run(move |service| service.begin_job(id, None))?;
        let Some(path) = select() else {
            return Ok(None);
        };
        let stage = ImageStage::new(&root, self.managed_art_dir())?;
        let cached = ArtManager::new(stage.path.clone()).cache_local(&path, &ticket.id, &kind)?;
        self.commit_image(ticket, kind, stage, cached).map(Some)
    }

    fn commit_image(
        &self,
        ticket: Ticket,
        kind: String,
        mut stage: ImageStage,
        path: String,
    ) -> Result<LibrarySnapshot, String> {
        self.run(move |service| {
            service.verify(&ticket)?;
            let cached = stage.publish(&path)?;
            let snapshot = service.commit_job(ticket, |game| {
                if kind == "cover" {
                    game.cover_path = cached;
                } else {
                    game.background_path = cached;
                }
            })?;
            stage.committed();
            Ok(snapshot)
        })
    }
}

/// Publish prepared files only after verifying that the original target is
/// still current. Restores can install a different image under the same name.
struct ImageStage {
    path: PathBuf,
    managed: PathBuf,
    published: Vec<PathBuf>,
}

impl ImageStage {
    fn new(data_dir: &Path, managed: PathBuf) -> Result<Self, String> {
        let path = data_dir.join(new_id("game-image-stage"));
        fs::create_dir(&path).map_err(|error| format!("创建图片暂存目录失败: {error}"))?;
        Ok(Self {
            path,
            managed,
            published: Vec::new(),
        })
    }

    fn publish(&mut self, raw: &str) -> Result<String, String> {
        let source = Path::new(raw);
        let name = source
            .file_name()
            .filter(|_| source.parent() == Some(self.path.as_path()))
            .ok_or_else(|| "游戏图片不在当前暂存目录".to_string())?;
        let target = backup::install_art(source, &self.managed.join(name), &mut self.published)?;
        Ok(target.to_string_lossy().into_owned())
    }

    fn committed(&mut self) {
        self.published.clear();
    }
}

impl Drop for ImageStage {
    fn drop(&mut self) {
        for path in &self.published {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}
