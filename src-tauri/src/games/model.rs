use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) const LIBRARY_VERSION: u32 = 1;
pub(crate) const SNAPSHOT_VERSION: u32 = 1;
/// Maximum serialized size shared by the live library and backup manifest.
/// Keeping this boundary in the model module prevents a successful write from
/// producing a file that the next startup or restore path refuses to read.
pub(crate) const MAX_LIBRARY_JSON_BYTES: u64 = 64 * 1024 * 1024;

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

pub(crate) fn new_id(prefix: &str) -> String {
    let sequence = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{timestamp:x}-{sequence:x}")
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameStatus {
    #[default]
    Unplayed,
    Playing,
    Finished,
    Onhold,
    Dropped,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTag {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub executable: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description_original: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub translation_source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metadata_warnings: Vec<String>,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub cover_path: String,
    #[serde(default)]
    pub background_path: String,
    #[serde(default)]
    pub tags: Vec<GameTag>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub status: GameStatus,
    #[serde(default)]
    pub added_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub metadata_source: String,
    #[serde(default)]
    pub metadata_id: String,
    #[serde(default)]
    pub total_play_seconds: u64,
    #[serde(default)]
    pub launch_count: u64,
    #[serde(default)]
    pub last_played_at: Option<u64>,
}

impl Game {
    pub(crate) fn imported(title: String, executable: String, working_dir: String) -> Self {
        let now = unix_ms();
        Self {
            id: new_id("game"),
            title,
            original_title: String::new(),
            executable,
            working_dir,
            description: String::new(),
            description_original: String::new(),
            translation_source: String::new(),
            metadata_warnings: Vec::new(),
            developer: String::new(),
            release_date: String::new(),
            cover_path: String::new(),
            background_path: String::new(),
            tags: Vec::new(),
            favorite: false,
            status: GameStatus::Unplayed,
            added_at: now,
            updated_at: now,
            metadata_source: String::new(),
            metadata_id: String::new(),
            total_play_seconds: 0,
            launch_count: 0,
            last_played_at: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaySessionKind {
    Tracked,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaySession {
    pub id: String,
    pub game_id: String,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    #[serde(default)]
    pub duration_seconds: u64,
    pub kind: PlaySessionKind,
    #[serde(default)]
    pub interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySnapshot {
    pub version: u32,
    // Runtime ordering only. Restoring a v1 file must invalidate pending work,
    // even when its game IDs and modification timestamps match the current file.
    pub revision: u64,
    pub game_revisions: BTreeMap<String, u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only_reason: Option<String>,
    pub games: Vec<Game>,
    pub sessions: Vec<PlaySession>,
    pub active_game_ids: Vec<String>,
    pub data_dir: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataCandidate {
    pub source: String,
    pub source_id: String,
    pub title: String,
    #[serde(default)]
    pub original_title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub background_url: String,
    #[serde(default)]
    pub tags: Vec<GameTag>,
    #[serde(default)]
    pub image_urls: Vec<String>,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub library: LibrarySnapshot,
    pub added_ids: Vec<String>,
    pub skipped: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataSearchResult {
    pub query: String,
    pub candidates: Vec<MetadataCandidate>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GamePatch {
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub executable: Option<String>,
    pub working_dir: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub release_date: Option<String>,
    pub tags: Option<Vec<GameTag>>,
    pub favorite: Option<bool>,
    pub status: Option<GameStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedLibrary {
    pub version: u32,
    #[serde(default)]
    pub games: Vec<Game>,
    #[serde(default)]
    pub sessions: Vec<PlaySession>,
    #[serde(default)]
    pub heartbeats: BTreeMap<String, u64>,
}

impl Default for PersistedLibrary {
    fn default() -> Self {
        Self {
            version: LIBRARY_VERSION,
            games: Vec::new(),
            sessions: Vec::new(),
            heartbeats: BTreeMap::new(),
        }
    }
}
