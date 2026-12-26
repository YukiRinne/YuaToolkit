use super::{
    model::{PersistedLibrary, PlaySessionKind},
    store::{atomic_write, duration_seconds},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

pub(super) const FILE_NAME: &str = "game-heartbeats.json";
const VERSION: u32 = 1;
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Checkpoints {
    version: u32,
    heartbeats: BTreeMap<String, u64>,
}

impl Checkpoints {
    fn load(directory: &Path) -> Result<Option<Self>, String> {
        let path = directory.join(FILE_NAME);
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && matches!(fs::symlink_metadata(&path), Err(error) if error.kind() == io::ErrorKind::NotFound) =>
            {
                return Ok(None)
            }
            Err(error) => return Err(format!("打开游戏心跳文件 {} 失败: {error}", path.display())),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取游戏心跳文件 {} 失败: {error}", path.display()))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("游戏心跳文件超过 1 MB 上限".into());
        }
        let data: Self = serde_json::from_slice(&bytes)
            .map_err(|error| format!("游戏心跳文件格式无效: {error}"))?;
        if data.version != VERSION {
            return Err(format!("不支持的游戏心跳文件版本 {}", data.version));
        }
        Ok(Some(data))
    }

    fn save(&self, directory: &Path) -> Result<(), String> {
        let path = directory.join(FILE_NAME);
        if self.heartbeats.is_empty() {
            return fs::remove_file(&path)
                .map_err(|error| format!("删除游戏心跳文件 {} 失败: {error}", path.display()));
        }
        let bytes =
            serde_json::to_vec(self).map_err(|error| format!("序列化游戏心跳失败: {error}"))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("游戏心跳文件超过 1 MB 上限，已保留上次的记录".into());
        }
        atomic_write(&path, |output| {
            output
                .write_all(&bytes)
                .map_err(|error| format!("写入游戏心跳失败: {error}"))
        })
    }
}

pub(super) fn record(
    directory: &Path,
    library: &mut PersistedLibrary,
    id: &str,
    now: u64,
) -> Result<(), String> {
    let session = library
        .sessions
        .iter_mut()
        .rev()
        .find(|session| session.id == id)
        .ok_or_else(|| format!("找不到游玩会话: {id}"))?;
    if session.kind != PlaySessionKind::Tracked || session.ended_at.is_some() {
        return Err(format!("游玩会话未在运行: {id}"));
    }
    // A previous finish can have failed to reach the main JSON. Preserve its
    // checkpoint when updating an unrelated session until a full commit succeeds.
    let mut file = Checkpoints::load(directory)?.unwrap_or_else(|| Checkpoints {
        version: VERSION,
        heartbeats: BTreeMap::new(),
    });
    let recorded = session
        .started_at
        .saturating_add(session.duration_seconds.saturating_mul(1_000));
    let timestamp = now
        .max(recorded)
        .max(library.heartbeats.get(id).copied().unwrap_or_default())
        .max(file.heartbeats.get(id).copied().unwrap_or_default());
    file.heartbeats.insert(id.to_owned(), timestamp);
    file.save(directory)?;
    session.duration_seconds = duration_seconds(session.started_at, timestamp);
    library.heartbeats.insert(id.to_owned(), timestamp);
    Ok(())
}

// Only live tracked records in the main file can consume sidecar data. A leftover
// checkpoint must never edit a completed, interrupted, deleted or restored session.
pub(super) fn merge(directory: &Path, library: &mut PersistedLibrary) -> Result<(), String> {
    let Some(file) = Checkpoints::load(directory)? else {
        return Ok(());
    };
    for session in &library.sessions {
        if session.kind != PlaySessionKind::Tracked || session.ended_at.is_some() {
            continue;
        }
        if let Some(&timestamp) = file.heartbeats.get(&session.id) {
            let embedded = library
                .heartbeats
                .entry(session.id.clone())
                .or_insert(session.started_at);
            *embedded = (*embedded).max(timestamp);
        }
    }
    Ok(())
}

pub(super) fn prune(directory: &Path, committed: &PersistedLibrary) -> Result<(), String> {
    let Some(mut file) = Checkpoints::load(directory)? else {
        return Ok(());
    };
    let count = file.heartbeats.len();
    file.heartbeats
        .retain(|id, _| committed.heartbeats.contains_key(id));
    if file.heartbeats.len() != count || count == 0 {
        file.save(directory)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::{
        model::{Game, PlaySession},
        store::GameStore,
        test_support::TestDir,
    };

    fn active_store(directory: &Path, ids: &[&str]) -> GameStore {
        let mut store = GameStore::open(directory.to_owned()).unwrap();
        for &id in ids {
            let game = Game::imported(id.to_owned(), "game.exe".into(), String::new());
            store.library.sessions.push(PlaySession {
                id: id.to_owned(),
                game_id: game.id.clone(),
                started_at: 1_000,
                ended_at: None,
                duration_seconds: 0,
                kind: PlaySessionKind::Tracked,
                interrupted: false,
            });
            store.library.games.push(game);
            store.library.heartbeats.insert(id.to_owned(), 1_000);
        }
        store.save().unwrap();
        store
    }

    #[test]
    fn independent_checkpoints_do_not_rotate_the_library_or_rewind_on_clock_changes() {
        let temp = TestDir::new("heartbeat-isolated");
        let mut store = active_store(temp.path(), &["a", "b"]);
        let primary = temp.path().join("game-library.json");
        let backup = temp.path().join("game-library.json.bak");
        let before = fs::read(&primary).unwrap();
        let previous = fs::read(&backup).unwrap();
        store.heartbeat_session("a", 11_000).unwrap();
        store.heartbeat_session("b", 22_000).unwrap();
        store.heartbeat_session("a", 500).unwrap();
        assert_eq!(store.library.sessions[0].duration_seconds, 10);
        assert_eq!(fs::read(&primary).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), previous);
        let saved = Checkpoints::load(temp.path()).unwrap().unwrap();
        assert_eq!(saved.heartbeats["a"], 11_000);
        assert_eq!(saved.heartbeats["b"], 22_000);
        assert!(store.heartbeat_session("missing", 40_000).is_err());
        drop(store);
        let recovered = GameStore::open(temp.path().clone()).unwrap();
        assert_eq!(recovered.library.games[0].total_play_seconds, 10);
        assert_eq!(recovered.library.games[1].total_play_seconds, 21);
        assert!(recovered
            .library
            .sessions
            .iter()
            .all(|session| session.interrupted));
        assert!(recovered.library.heartbeats.is_empty());
        assert!(!temp.path().join(FILE_NAME).exists());
        assert_eq!(fs::read(&backup).unwrap(), before);
        let repaired = fs::read(&primary).unwrap();
        drop(recovered);
        // A crash during cleanup must not revise an already interrupted record.
        fs::write(
            temp.path().join(FILE_NAME),
            br#"{"version":1,"heartbeats":{"a":99000,"orphan":200}}"#,
        )
        .unwrap();
        let again = GameStore::open(temp.path().clone()).unwrap();
        assert_eq!(again.library.sessions[0].ended_at, Some(11_000));
        assert_eq!(fs::read(&primary).unwrap(), repaired);
        assert_eq!(fs::read(&backup).unwrap(), before);
        assert!(!temp.path().join(FILE_NAME).exists());
    }

    #[test]
    fn old_embedded_heartbeats_recover_without_a_sidecar_or_with_an_older_checkpoint() {
        for has_sidecar in [false, true] {
            let temp = TestDir::new("heartbeat-v1");
            let mut store = active_store(temp.path(), &["a"]);
            store.library.heartbeats.insert("a".into(), 31_000);
            store.save().unwrap();
            drop(store);
            if has_sidecar {
                fs::write(
                    temp.path().join(FILE_NAME),
                    br#"{"version":1,"heartbeats":{"a":21000}}"#,
                )
                .unwrap();
            }
            let recovered = GameStore::open(temp.path().clone()).unwrap();
            assert_eq!(recovered.library.sessions[0].ended_at, Some(31_000));
            assert_eq!(recovered.library.games[0].total_play_seconds, 30);
            assert!(!temp.path().join(FILE_NAME).exists());
        }
    }

    #[test]
    fn failed_finish_preserves_all_checkpoints_until_the_full_library_commit() {
        let temp = TestDir::new("heartbeat-finish-rollback");
        let mut store = active_store(temp.path(), &["a", "b"]);
        store.heartbeat_session("a", 11_000).unwrap();
        store.heartbeat_session("b", 12_000).unwrap();
        let primary = temp.path().join("game-library.json");
        let backup = temp.path().join("game-library.json.bak");
        let before = fs::read(&primary).unwrap();
        fs::remove_file(&backup).unwrap();
        fs::create_dir(&backup).unwrap();
        store.library.sessions[0].ended_at = Some(11_000);
        store.library.heartbeats.remove("a");
        assert!(store.save().is_err());
        assert!(store.heartbeat_session("a", 50_000).is_err());
        store.heartbeat_session("b", 22_000).unwrap();
        let file = Checkpoints::load(temp.path()).unwrap().unwrap();
        assert_eq!(file.heartbeats["a"], 11_000);
        assert_eq!(file.heartbeats["b"], 22_000);
        assert_eq!(fs::read(&primary).unwrap(), before);
        fs::remove_dir(&backup).unwrap();
        store.save().unwrap();
        let file = Checkpoints::load(temp.path()).unwrap().unwrap();
        assert_eq!(file.heartbeats.len(), 1);
        assert_eq!(file.heartbeats["b"], 22_000);
        store.library.sessions[1].ended_at = Some(22_000);
        store.library.heartbeats.remove("b");
        store.save().unwrap();
        assert!(!temp.path().join(FILE_NAME).exists());
        drop(store);
        fs::write(
            temp.path().join(FILE_NAME),
            br#"{"version":1,"heartbeats":{"a":99000}}"#,
        )
        .unwrap();
        let reopened = GameStore::open(temp.path().clone()).unwrap();
        assert_eq!(reopened.library.sessions[0].ended_at, Some(11_000));
        assert!(!reopened.library.sessions[0].interrupted);
    }

    #[test]
    fn invalid_or_future_checkpoint_never_changes_the_library_or_overwrites_the_original() {
        let temp = TestDir::new("heartbeat-invalid");
        let mut store = active_store(temp.path(), &["a"]);
        let path = temp.path().join(FILE_NAME);
        let primary = temp.path().join("game-library.json");
        let before = fs::read(&primary).unwrap();
        let memory = store.library.clone();
        fs::write(&path, b"{truncated").unwrap();
        assert!(store.heartbeat_session("a", 50_000).is_err());
        assert_eq!(store.library, memory);
        drop(store);
        for bytes in [
            b"{truncated".to_vec(),
            br#"{"version":2,"heartbeats":{"a":31000},"future":true}"#.to_vec(),
            vec![b'x'; MAX_BYTES as usize + 1],
        ] {
            fs::write(&path, &bytes).unwrap();
            let mut protected = GameStore::open(temp.path().clone()).unwrap();
            assert!(protected
                .snapshot()
                .unwrap()
                .read_only_reason
                .unwrap()
                .contains("心跳"));
            assert!(protected.save().is_err());
            assert!(protected.heartbeat_session("a", 100_000).is_err());
            assert_eq!(fs::read(&primary).unwrap(), before);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}
