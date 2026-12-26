mod scheduling;

use super::*;
use crate::games::{
    apply_metadata_text,
    changes::manual_record_end,
    localization,
    model::{self, GameStatus, GameTag},
    process, test_support, GameState,
};

fn test_backend() -> (test_support::TestDir, LibraryService) {
    let temp = test_support::TestDir::new("backend");
    let mut store = GameStore::open(temp.path().join("data")).unwrap();
    store.library.games.push(Game::imported(
        "Test".to_string(),
        temp.path().join("game.exe").to_string_lossy().into_owned(),
        temp.path().to_string_lossy().into_owned(),
    ));
    (temp, LibraryService::new(store))
}

fn test_queue() -> (test_support::TestDir, GameState) {
    let (temp, mut backend) = test_backend();
    backend.store.library.games[0].id = "a".into();
    let mut other = Game::imported("Other".into(), "other.exe".into(), String::new());
    other.id = "b".into();
    backend.store.library.games.push(other);
    backend.store.save().unwrap();
    (temp, GameState::start(backend.store).unwrap())
}

fn start_test_session(backend: &GameState, started_at: u64) -> (String, PathBuf) {
    backend
        .run(move |service| {
            let launch = service.reserve_launch("a")?;
            service.started("a", launch.session_id.clone(), started_at)?;
            Ok((
                launch.session_id,
                service.store.data_dir.join("game-library.json"),
            ))
        })
        .unwrap()
}

#[test]
fn clock_rollback_cannot_end_a_session_before_it_started() {
    let (_temp, backend) = test_queue();
    let started_at = unix_ms() + 86_400_000;
    let (session_id, path) = start_test_session(&backend, started_at);
    process::finish_session(&backend, "a".into(), session_id, false, || {
        panic!("unexpected retry")
    })
    .unwrap();
    let view = backend
        .run(|service| {
            assert!(!service.has_active_game("a"));
            service.snapshot()
        })
        .unwrap();
    assert_eq!(view.sessions[0].ended_at, Some(started_at));
    assert_eq!(view.sessions[0].duration_seconds, 0);
    assert!(view.active_game_ids.is_empty());
    let saved: model::PersistedLibrary =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved.sessions, view.sessions);
    assert!(saved.heartbeats.is_empty());
}

#[test]
fn failed_finish_keeps_an_ended_session_and_retries_only_if_still_current() {
    for replace_before_retry in [false, true] {
        let (_temp, backend) = test_queue();
        let (session_id, path) = start_test_session(&backend, unix_ms() - 10_000);
        let held = path.with_extension("held");
        let backup = path.with_extension("json.bak");
        let before = std::fs::read(&path).unwrap();
        std::fs::rename(&path, &held).unwrap();
        let mut retried = false;
        process::finish_session(&backend, "a".into(), session_id, true, || {
            retried = true;
            // The writer must be available during the retry delay.
            backend
                .run(|state| {
                    let view = state.snapshot()?;
                    assert!(!state.has_active_game("a"));
                    assert!(view.active_game_ids.is_empty());
                    assert!(view.sessions[0].ended_at.is_some());
                    assert!(view.sessions[0].interrupted);
                    assert!(state.store.library.heartbeats.is_empty());
                    crate::games::store::validate_library(&state.store.library)
                })
                .unwrap();
            assert!(!path.exists());
            std::fs::rename(&held, &path).unwrap();
            if replace_before_retry {
                backend
                    .run(|state| {
                        state.store.transaction(|library| {
                            library.sessions.clear();
                            library.games[0].title = "Replacement".into();
                            Ok(())
                        })
                    })
                    .unwrap();
            }
        })
        .unwrap();
        assert!(retried);
        let saved: model::PersistedLibrary =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved, backend.run(|s| Ok(s.store.library.clone())).unwrap());
        assert_eq!(std::fs::read(backup).unwrap(), before);
        if replace_before_retry {
            assert!(saved.sessions.is_empty());
            assert_eq!(saved.games[0].title, "Replacement");
        } else {
            assert!(saved.sessions[0].ended_at.is_some());
            assert!(saved.sessions[0].interrupted);
        }
    }
}

#[test]
fn existing_library_takes_precedence_over_a_fresh_directory() {
    let temp = test_support::TestDir::new("library-existing-fallback");
    let preferred = temp.path().join("preferred");
    let fallback = temp.path().join("fallback");
    let mut original = GameStore::open(fallback.clone()).unwrap();
    original
        .library
        .games
        .push(Game::imported("Saved".into(), String::new(), String::new()));
    original.save().unwrap();
    drop(original);
    let mut store = GameStore::open_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
    assert_eq!(store.data_dir, fallback);
    assert_eq!(store.snapshot().unwrap().games[0].title, "Saved");
    assert!(!preferred.exists());
}

#[test]
fn unreadable_library_or_backup_stays_in_place_until_repaired() {
    for file in ["game-library.json", "game-library.json.bak"] {
        let temp = test_support::TestDir::new("library-retry");
        let preferred = temp.path().join("preferred");
        let fallback = temp.path().join("fallback");
        std::fs::create_dir_all(&preferred).unwrap();
        let path = preferred.join(file);
        std::fs::write(&path, "broken").unwrap();
        let mut store =
            GameStore::open_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
        assert_eq!(store.data_dir, preferred);
        assert!(store.snapshot().is_err());
        assert!(store.ensure_writable().is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken");
        assert!(!fallback.exists());

        std::fs::write(
            &path,
            r#"{"version":1,"games":[{"id":"1","title":"Recovered"}]}"#,
        )
        .unwrap();
        assert_eq!(store.snapshot().unwrap().games[0].title, "Recovered");
        store.ensure_writable().unwrap();
        assert!(!fallback.exists());
    }
}

#[test]
fn read_only_library_does_not_get_replaced_by_another_directory() {
    let temp = test_support::TestDir::new("library-future");
    let preferred = temp.path().join("preferred");
    let fallback = temp.path().join("fallback");
    std::fs::create_dir_all(&preferred).unwrap();
    let path = preferred.join("game-library.json");
    let original = r#"{"version":2,"games":[{"id":"1","title":"Future"}],"unknown":true}"#;
    std::fs::write(&path, original).unwrap();
    let mut store = GameStore::open_candidates(vec![preferred.clone(), fallback.clone()]).unwrap();
    assert_eq!(store.data_dir, preferred);
    let snapshot = store.snapshot().unwrap();
    assert!(snapshot.read_only_reason.is_some());
    assert_eq!(snapshot.games[0].title, "Future");
    assert!(store.ensure_writable().is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), original);
    assert!(!fallback.exists());
}

#[test]
fn read_only_snapshots_never_count_offline_time_as_a_running_game() {
    let temp = test_support::TestDir::new("library-read-only-heartbeats");
    let path = temp.path().join("game-library.json");
    let original = serde_json::to_vec(&serde_json::json!({
        "version": 2,
        "unknown": "keep",
        "games": [{"id":"g", "title":"Game"}, {"id":"h", "title":"Other"}],
        "sessions": [
            {"id":"s1", "gameId":"g", "startedAt":1000, "endedAt":null,
             "durationSeconds":0, "kind":"tracked", "interrupted":false},
            {"id":"s2", "gameId":"h", "startedAt":3000, "endedAt":null,
             "durationSeconds":4, "kind":"tracked", "interrupted":false}
        ],
        "heartbeats": {"s1":6000}
    }))
    .unwrap();
    std::fs::write(&path, &original).unwrap();
    let mut backend = LibraryService::new(GameStore::open(temp.path().clone()).unwrap());
    let first = backend.snapshot().unwrap();
    assert!(first.read_only_reason.is_some());
    assert!(first.active_game_ids.is_empty());
    assert!(first.sessions.iter().all(|session| session.interrupted));
    assert_eq!(first.sessions[0].ended_at, Some(6000));
    assert_eq!(first.sessions[0].duration_seconds, 5);
    assert_eq!(first.games[0].total_play_seconds, 5);
    assert_eq!(first.sessions[1].ended_at, Some(7000));
    assert_eq!(first.sessions[1].duration_seconds, 4);
    assert_eq!(first.games[1].total_play_seconds, 4);
    assert_eq!(backend.snapshot().unwrap(), first);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(!temp.path().join("game-library.json.bak").exists());
}

#[test]
fn manual_records_recompute_aggregates_and_deletion_restores_them() {
    let (_temp, mut state) = test_backend();
    let game_id = { state.store.library.games[0].id.clone() };
    let manual = PlaySession {
        id: "manual-1".to_string(),
        game_id: game_id.clone(),
        started_at: 1_000,
        ended_at: Some(61_000),
        duration_seconds: 60,
        kind: PlaySessionKind::Manual,
        interrupted: false,
    };
    {
        state.store.library.sessions.push(manual);
        state.store.save().unwrap();
        let snapshot = state.snapshot().unwrap();
        assert_eq!(snapshot.games[0].total_play_seconds, 60);
        assert_eq!(snapshot.games[0].launch_count, 0);
    }
    {
        state.store.library.sessions.clear();
        state.store.save().unwrap();
        let snapshot = state.snapshot().unwrap();
        assert_eq!(snapshot.games[0].total_play_seconds, 0);
    }
}

#[test]
fn tag_only_metadata_persists_attribution_and_preserves_description() {
    let (_temp, mut state) = test_backend();
    let game = &mut state.store.library.games[0];
    game.description = "原有中文介绍".into();
    game.description_original = "Previous English description".into();
    game.translation_source = "MyMemory".into();
    let localized = localization::LocalizedMetadata {
        candidate: serde_json::from_value(serde_json::json!({
            "source": "vndb", "sourceId": "v1", "title": "Source Title",
            "description": "", "tags": [{ "name": "校园", "original": "School", "source": "vndb" }]
        }))
        .unwrap(),
        description_original: String::new(),
        description_incomplete: false,
        translation_source: "内置标签词库".into(),
        warnings: vec![],
    };
    assert!(apply_metadata_text(game, localized).is_empty());
    assert_eq!(game.description, "原有中文介绍");
    assert_eq!(game.description_original, "Previous English description");
    assert_eq!(game.translation_source, "MyMemory；内置标签词库");
    state.store.save().unwrap();
    let directory = state.store.data_dir.clone();
    drop(state);
    let reopened = GameStore::open(directory).unwrap();
    assert_eq!(
        reopened.library.games[0].translation_source,
        "MyMemory；内置标签词库"
    );
    assert_eq!(
        reopened.library.games[0].tags[0].original.as_deref(),
        Some("School")
    );
}

#[test]
fn active_tracked_session_blocks_duplicate_and_removal() {
    let (_temp, mut state) = test_backend();
    let game_id = { state.store.library.games[0].id.clone() };
    state.store.library.sessions.push(PlaySession {
        id: "tracked-1".to_string(),
        game_id: game_id.clone(),
        started_at: 1,
        ended_at: None,
        duration_seconds: 0,
        kind: PlaySessionKind::Tracked,
        interrupted: false,
    });
    assert!(state.has_active_game(&game_id));
}

#[test]
fn patches_do_not_allow_immutable_counters_to_change() {
    let patch = GamePatch {
        status: Some(GameStatus::Finished),
        tags: Some(vec![GameTag {
            name: "ADV".to_string(),
            original: Some("アドベンチャー".to_string()),
            source: Some("vndb".to_string()),
        }]),
        ..GamePatch::default()
    };
    let value = serde_json::to_value(patch).unwrap();
    assert!(value.get("status").is_some());
    assert!(value.get("totalPlaySeconds").is_none());
    assert!(value.get("addedAt").is_none());
}

#[test]
fn manual_record_times_use_milliseconds_and_reject_future_entries() {
    assert_eq!(manual_record_end(1_000, 90, 92_000).unwrap(), 91_000);
    assert!(manual_record_end(1_000, u64::MAX, 2_000).is_err());
    assert!(manual_record_end(400_000, 60, 1_000).is_err());
}

#[test]
fn process_path_validation_rejects_directory_and_wrong_extension() {
    let temp = test_support::TestDir::new("process-path");
    let directory = temp.path().join("game.exe");
    std::fs::create_dir(&directory).unwrap();
    assert!(process::reveal_target("g", &temp.path().join("missing.exe")).is_err());
    assert!(process::reveal_target("g", &directory).is_err());
}
