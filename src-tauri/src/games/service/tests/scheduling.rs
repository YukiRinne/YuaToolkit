use super::*;
use crate::games::{art::ArtManager, metadata_task::PreparedMetadata};
use std::{
    fs,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn rename(backend: &GameState, title: &str) -> LibrarySnapshot {
    let patch = GamePatch {
        title: Some(title.into()),
        ..GamePatch::default()
    };
    backend
        .run(move |service| service.update("a", patch))
        .unwrap()
}

fn metadata(title: &str) -> PreparedMetadata {
    let candidate = serde_json::from_value(serde_json::json!({
        "source": "vndb", "sourceId": "v1", "title": title
    }))
    .unwrap();
    PreparedMetadata {
        localized: localization::LocalizedMetadata {
            candidate,
            description_original: String::new(),
            description_incomplete: false,
            translation_source: String::new(),
            warnings: Vec::new(),
        },
        cover: None,
        background: None,
        warnings: Vec::new(),
    }
}

#[test]
fn unchanged_polls_skip_the_snapshot_and_only_edits_advance_game_revisions() {
    let (temp, backend) = test_queue();
    let first = backend
        .run(|service| service.poll(Some(1)))
        .unwrap()
        .unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(first.game_revisions.len(), 2);
    assert_eq!(first.game_revisions["a"], 1);
    assert_eq!(first.game_revisions["b"], 1);
    assert!(backend.run(|s| s.poll(Some(1))).unwrap().is_none());
    let edited = rename(&backend, "New");
    assert!(edited.revision > first.revision);
    assert!(edited.game_revisions["a"] > 1);
    assert_eq!(edited.game_revisions["b"], 1);
    let recorded = backend.run(|s| s.add_record("a".into(), 1000, 30)).unwrap();
    assert!(recorded.revision > edited.revision);
    assert_eq!(recorded.game_revisions, edited.game_revisions);
    let id = recorded.sessions[0].id.clone();
    let cleared = backend.run(move |s| s.delete_record(&id)).unwrap();
    assert!(cleared.revision > recorded.revision);
    assert_eq!(cleared.game_revisions, recorded.game_revisions);
    assert!(backend
        .run(move |s| s.poll(Some(cleared.revision)))
        .unwrap()
        .is_none());
    let removed = backend.run(|s| s.remove("b")).unwrap();
    assert_eq!(removed.game_revisions.len(), 1);
    assert!(!removed.game_revisions.contains_key("b"));
    let ipc = serde_json::to_value(&removed).unwrap();
    assert_eq!(ipc["gameRevisions"]["a"], edited.game_revisions["a"]);
    let bytes = fs::read(temp.path().join("data/game-library.json")).unwrap();
    let disk: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(disk["version"], 1);
    assert!(disk.get("revision").is_none() && disk.get("gameRevisions").is_none());
}

#[test]
fn late_search_and_apply_cannot_replace_a_newer_request_or_a_manual_edit() {
    let (_temp, backend) = test_queue();
    let old = backend.run(|s| s.begin_search("a".into())).unwrap();
    let (latest, _) = backend.run(|s| s.begin_import_search("a".into())).unwrap();
    backend
        .run(move |s| {
            assert!(s.verify(&old).is_err());
            s.verify(&latest)
        })
        .unwrap();
    let (first, _) = backend.run(|s| s.begin_job("a".into(), Some(1))).unwrap();
    let (second, _) = backend.run(|s| s.begin_job("a".into(), Some(1))).unwrap();
    backend
        .run(move |s| {
            assert!(s
                .commit_job(first, |_| panic!("obsolete job applied"))
                .is_err());
            s.verify(&second)
        })
        .unwrap();
    let (before_search, _) = backend.run(|s| s.begin_job("a".into(), Some(1))).unwrap();
    backend
        .run(move |s| {
            s.begin_search("a".into())?;
            assert!(s
                .commit_job(before_search, |_| panic!("old application won"))
                .is_err());
            Ok(())
        })
        .unwrap();
    let error = backend
        .prepare_metadata("a".into(), 1, |_, _, _| {
            rename(&backend, "Manual");
            Ok(metadata("Outdated"))
        })
        .unwrap_err();
    assert!(error.contains("游戏资料已发生变化"));
    assert!(backend
        .prepare_metadata("a".into(), 1, |_, _, _| panic!(
            "stale request reached network"
        ))
        .is_err());
    let current = backend.run(LibraryService::snapshot).unwrap();
    assert_eq!(current.games[0].title, "Manual");
    let revision = current.game_revisions["a"];
    assert!(backend
        .prepare_metadata("a".into(), revision, |_, _, _| {
            backend.run(|s| s.remove("a"))?;
            Ok(metadata("Deleted"))
        })
        .is_err());
    assert!(backend
        .run(LibraryService::snapshot)
        .unwrap()
        .games
        .iter()
        .all(|g| g.id != "a"));
}

#[test]
fn restoring_the_same_ids_invalidates_jobs_images_and_delayed_scans() {
    let (temp, backend) = test_queue();
    let path = temp.path().join("source.yuagames");
    let plan = backend.run(LibraryService::export).unwrap();
    plan.write(&path).unwrap();
    let (dir, rev) = backend.run(LibraryService::begin_restore).unwrap();
    let prepared = backup::prepare_restore(&path, &dir).unwrap();
    let edited = rename(&backend, "Edited");
    assert!(backend
        .run(move |s| s.restore(rev, prepared))
        .unwrap_err()
        .contains("游戏库已变化"));
    let import = backend.run(LibraryService::import_context).unwrap();
    let prepared = backup::prepare_restore(&path, &dir).unwrap();
    let error = backend
        .prepare_metadata("a".into(), edited.game_revisions["a"], |id, stage, _| {
            let mut result = metadata("Stale");
            result.cover =
                Some(ArtManager::new(stage).cache_bytes(b"GIF89aexample", id, "cover")?);
            let restored = backend.run(move |s| s.restore(edited.revision, prepared))?;
            assert_eq!(restored.games[0].title, "Test");
            assert!(restored.game_revisions["a"] > edited.game_revisions["a"]);
            assert!(restored.game_revisions["b"] > edited.game_revisions["b"]);
            Ok(result)
        })
        .unwrap_err();
    assert!(error.contains("游戏资料已发生变化"));
    assert!(backend
        .run(move |s| s.import(import.revision, ImportScan::default()))
        .is_err());
    assert_eq!(fs::read_dir(backend.managed_art_dir()).unwrap().count(), 0);
    assert!(fs::read_dir(&dir).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("game-image-stage")));
    assert_eq!(
        backend.run(LibraryService::snapshot).unwrap().games[0].title,
        "Test"
    );
}

#[test]
fn a_waiting_for_metadata_does_not_block_b_launch_timing_or_edits() {
    let (_temp, backend) = test_queue();
    let (started, waiting) = mpsc::channel();
    let (resume, ready) = mpsc::channel();
    let fetch = backend.clone();
    let task = thread::spawn(move || {
        fetch.prepare_metadata("a".into(), 1, |_, _, _| {
            started.send(()).unwrap();
            ready
                .recv_timeout(Duration::from_secs(10))
                .expect("B was blocked by metadata for A");
            Ok(metadata("Matched"))
        })
    });
    waiting.recv_timeout(Duration::from_secs(10)).unwrap();
    let launch = backend.run(|s| s.reserve_launch("b")).unwrap();
    assert!(backend.run(|s| s.reserve_launch("b")).is_err());
    assert!(backend.run(LibraryService::begin_restore).is_err());
    let session = launch.session_id.clone();
    let now = unix_ms();
    let running = backend.run(move |s| s.started("b", session, now)).unwrap();
    assert_eq!(running.active_game_ids, ["b"]);
    assert!(backend.run(|s| s.remove("b")).is_err());
    backend
        .run(move |s| s.heartbeat(&launch.session_id, now + 12_000))
        .unwrap();
    let timed = backend
        .run(move |s| s.poll(Some(running.revision)))
        .unwrap()
        .unwrap();
    assert_eq!(timed.sessions[0].duration_seconds, 12);
    assert_eq!(timed.game_revisions["a"], 1);
    let edited = backend
        .run(|s| {
            s.update(
                "b",
                GamePatch {
                    favorite: Some(true),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    resume.send(()).unwrap();
    let matched = task.join().unwrap().unwrap();
    assert!(matched.revision > edited.revision);
    assert!(matched.games[1].favorite);
    assert_eq!(matched.active_game_ids, ["b"]);
    assert_eq!(matched.games[0].title, "Matched");
    assert_eq!(matched.sessions, edited.sessions);
    process::finish_session(
        &backend,
        "b".into(),
        matched.sessions[0].id.clone(),
        false,
        || panic!("retry"),
    )
    .unwrap();
    let finished = backend.run(LibraryService::snapshot).unwrap();
    assert!(finished.active_game_ids.is_empty());
    assert!(finished.sessions[0].duration_seconds >= 12);
}

#[test]
fn failed_image_commit_rolls_back_the_cache_and_does_not_advance_revisions() {
    let (temp, backend) = test_queue();
    let image = temp.path().join("cover.gif");
    fs::write(&image, b"GIF89ademo").unwrap();
    let primary = temp.path().join("data/game-library.json");
    let held = primary.with_extension("held");
    let initial = backend.run(LibraryService::snapshot).unwrap();
    fs::rename(&primary, &held).unwrap();
    assert!(backend
        .select_image("a".into(), "cover".into(), || Some(image.clone()))
        .is_err());
    assert_eq!(fs::read_dir(backend.managed_art_dir()).unwrap().count(), 0);
    assert_eq!(initial, backend.run(LibraryService::snapshot).unwrap());
    fs::rename(held, primary).unwrap();
    let updated = backend
        .select_image("a".into(), "cover".into(), || Some(image))
        .unwrap()
        .unwrap();
    assert!(updated.game_revisions["a"] > initial.game_revisions["a"]);
    assert_eq!(
        fs::read(&updated.games[0].cover_path).unwrap(),
        b"GIF89ademo"
    );
    assert_eq!(fs::read_dir(backend.managed_art_dir()).unwrap().count(), 1);
}

#[test]
fn reusing_an_image_verifies_its_bytes_and_preserves_a_conflicting_file() {
    let (temp, backend) = test_queue();
    let image = temp.path().join("cover.gif");
    fs::write(&image, b"GIF89ademo").unwrap();
    let choose = || {
        backend
            .select_image("a".into(), "cover".into(), || Some(image.clone()))
            .unwrap()
            .unwrap()
            .games[0]
            .cover_path
            .clone()
    };
    let original = choose();
    assert_eq!(choose(), original);
    fs::write(&original, b"GIF89aelse").unwrap();
    let alternate = choose();
    assert_ne!(alternate, original);
    assert_eq!(fs::read(original).unwrap(), b"GIF89aelse");
    assert_eq!(fs::read(alternate).unwrap(), b"GIF89ademo");
}

#[test]
fn concurrent_writers_do_not_lose_records_and_drop_releases_the_directory_lock() {
    let (temp, backend) = test_queue();
    let path = temp.path().join("data");
    let workers = (1..=8)
        .map(|n| {
            let queue = backend.clone();
            thread::spawn(move || {
                queue
                    .run(move |s| s.add_record("a".into(), n * 1000, n))
                    .unwrap()
                    .revision
            })
        })
        .collect::<Vec<_>>();
    let mut revisions = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    revisions.sort_unstable();
    assert_eq!(revisions, (2..=9).collect::<Vec<_>>());
    assert!(GameStore::open(path.clone()).is_err());
    drop(backend);
    let store = GameStore::open(path).unwrap();
    assert_eq!(store.library.sessions.len(), 8);
    assert_eq!(store.library.games[0].total_play_seconds, 36);
}

#[test]
fn failed_process_start_releases_the_reservation_without_creating_a_session() {
    let (_temp, backend) = test_queue();
    let result = process::launch(backend.clone(), "a".into());
    assert!(result.unwrap_err().contains("不存在"));
    let current = backend
        .run(|s| {
            assert!(!s.has_active_game("a"));
            s.snapshot()
        })
        .unwrap();
    assert!(current.sessions.is_empty());
    assert_eq!(current.revision, 1);
}

#[cfg(windows)]
#[test]
fn actual_monitor_can_launch_and_finish_while_metadata_is_waiting() {
    let program = PathBuf::from(r"C:\Windows\System32\where.exe");
    if !program.is_file() {
        return;
    }
    let (temp, backend) = test_queue();
    let patch = changes::validate(GamePatch {
        executable: Some(program.to_string_lossy().into_owned()),
        working_dir: Some(temp.path().to_string_lossy().into_owned()),
        ..GamePatch::default()
    })
    .unwrap();
    backend.run(move |s| s.update("b", patch)).unwrap();
    let matched = backend
        .prepare_metadata("a".into(), 1, |_, _, _| {
            let running = process::launch(backend.clone(), "b".into())?;
            assert_eq!(running.active_game_ids, ["b"]);
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                if backend.run(|s| Ok(!s.has_active_game("b")))? {
                    break;
                }
                assert!(Instant::now() < deadline, "process monitor never finished");
                thread::sleep(Duration::from_millis(50));
            }
            Ok(metadata("After launch"))
        })
        .unwrap();
    assert_eq!(matched.games[0].title, "After launch");
    assert_eq!(matched.games[1].launch_count, 1);
    assert!(matched.active_game_ids.is_empty());
    assert!(matched.sessions[0].ended_at.is_some());
    assert!(!matched.sessions[0].interrupted);
    let on_disk: model::PersistedLibrary =
        serde_json::from_slice(&fs::read(temp.path().join("data/game-library.json")).unwrap())
            .unwrap();
    assert_eq!(on_disk.sessions, matched.sessions);
    assert!(on_disk.heartbeats.is_empty());
}

#[test]
fn large_library_write_wait_poll_and_checkpoint() {
    // Report timings for manual comparison without a machine-dependent speed
    // threshold. Assert the structural property: heartbeat writes only a small
    // sidecar, preserving both the current and previous full JSON byte-for-byte.
    let (temp, mut service) = test_backend();
    service.store.library.games[0].id = "a".into();
    let mut item = Game::imported("Game".into(), String::new(), String::new());
    item.description = "x".repeat(16 * 1024);
    for n in 0..512 {
        item.id = format!("test-{n}");
        service.store.library.games.push(item.clone());
    }
    let backend = GameState::start(service.store).unwrap();
    let now = unix_ms() + 3_600_000;
    let (session_id, primary) = start_test_session(&backend, now);
    let (started, ready) = mpsc::sync_channel(0);
    let queue = backend.clone();
    let writer = thread::spawn(move || {
        queue.run(move |s| {
            started.send(()).unwrap();
            let before = Instant::now();
            let result = s.update(
                "a",
                GamePatch {
                    favorite: Some(true),
                    ..Default::default()
                },
            )?;
            Ok((before.elapsed(), result.revision))
        })
    });
    ready.recv_timeout(Duration::from_secs(15)).unwrap();
    let queued = Instant::now();
    let wait = backend.run(move |_| Ok(queued.elapsed())).unwrap();
    let (write, revision) = writer.join().unwrap().unwrap();
    let start = Instant::now();
    for _ in 0..10 {
        assert!(backend
            .run(move |s| s.poll(Some(revision)))
            .unwrap()
            .is_none());
    }
    let poll = start.elapsed() / 10;
    let backup = primary.with_extension("json.bak");
    let before = fs::read(&primary).unwrap();
    let previous = fs::read(&backup).unwrap();
    let start = Instant::now();
    backend
        .run(move |s| s.heartbeat(&session_id, now + 10_000))
        .unwrap();
    let heartbeat = start.elapsed();
    let sidecar = fs::metadata(
        temp.path()
            .join("data")
            .join(crate::games::heartbeat::FILE_NAME),
    )
    .unwrap()
    .len();
    assert!(sidecar > 0 && sidecar < 1024);
    assert!(fs::read(&primary).unwrap() == before);
    assert!(fs::read(&backup).unwrap() == previous);
    eprintln!("bytes={} edit_and_snapshot={write:?} writer_wait={wait:?} unchanged_poll_mean={poll:?} heartbeat={heartbeat:?} heartbeat_bytes={sidecar}", before.len());
}
