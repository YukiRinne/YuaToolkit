//! Transaction boundary for library commands. Only the writer owns this type.
//! A prepared operation carries the state it observed and is checked again
//! before touching the current library, including after a same-ID restore.
mod sessions;
#[cfg(test)]
mod tests;

use super::{
    backup::{self, ExportPlan, PreparedRestore},
    changes,
    import::{self, ImportScan},
    model::{
        unix_ms, Game, GamePatch, ImportResult, LibrarySnapshot, PlaySession, PlaySessionKind,
    },
    revision::{self, Revisions, Ticket},
    store::{duration_seconds, GameStore},
};
use sessions::ActiveProcess;
use std::{collections::HashMap, path::PathBuf};

pub(super) struct LibraryService {
    store: GameStore,
    active_processes: HashMap<String, ActiveProcess>,
    revisions: Revisions,
    snapshot_ready: bool,
    paths_revision: u64,
}

pub(super) struct ImportContext {
    pub(super) existing: Vec<String>,
    pub(super) revision: u64,
}

impl LibraryService {
    pub(super) fn new(store: GameStore) -> Self {
        Self {
            store,
            active_processes: HashMap::new(),
            revisions: Revisions::new(),
            snapshot_ready: false,
            paths_revision: 1,
        }
    }

    pub(super) fn poll(&mut self, since: Option<u64>) -> Result<Option<LibrarySnapshot>, String> {
        self.tick(unix_ms());
        if self.snapshot_ready && since == Some(self.revisions.visible) {
            return Ok(None);
        }
        self.current_snapshot().map(Some)
    }

    fn tick(&mut self, now: u64) {
        if self.active_processes.is_empty() {
            return;
        }
        let mut changed = false;
        for session in self
            .store
            .library
            .sessions
            .iter_mut()
            .rev()
            .filter(|session| {
                session.kind == PlaySessionKind::Tracked && session.ended_at.is_none()
            })
            .take(self.active_processes.len())
        {
            let elapsed = duration_seconds(session.started_at, now);
            if elapsed > session.duration_seconds {
                session.duration_seconds = elapsed;
                changed = true;
            }
        }
        if changed {
            self.revisions.advance();
        }
    }

    fn current_snapshot(&mut self) -> Result<LibrarySnapshot, String> {
        let mut view = self.store.snapshot()?;
        self.revisions.stamp(&mut view);
        self.snapshot_ready = true;
        Ok(view)
    }

    fn snapshot(&mut self) -> Result<LibrarySnapshot, String> {
        self.tick(unix_ms());
        self.current_snapshot()
    }

    pub(super) fn writable(&mut self) -> Result<(), String> {
        self.store.ensure_writable()
    }

    fn game(&self, id: &str) -> Result<&Game, String> {
        self.store
            .find_game(id)
            .ok_or_else(|| format!("找不到游戏: {id}"))
    }

    pub(super) fn executable(&self, id: &str) -> Result<PathBuf, String> {
        Ok(PathBuf::from(&self.game(id)?.executable))
    }

    pub(super) fn import_context(&mut self) -> Result<ImportContext, String> {
        self.writable()?;
        Ok(ImportContext {
            existing: self
                .store
                .library
                .games
                .iter()
                .map(|g| g.executable.clone())
                .collect(),
            revision: self.paths_revision,
        })
    }

    pub(super) fn import(
        &mut self,
        revision: u64,
        scan: ImportScan,
    ) -> Result<ImportResult, String> {
        if self.paths_revision != revision {
            return Err("扫描期间游戏路径已变化，请重新导入".into());
        }
        let added_ids: Vec<_> = scan.games.iter().map(|game| game.id.clone()).collect();
        if !added_ids.is_empty() {
            self.store.transaction(|library| {
                library.games.extend(scan.games);
                Ok(())
            })?;
            self.revisions.advance();
            self.paths_revision = self.revisions.visible;
            for id in &added_ids {
                self.revisions.edited(id);
            }
        }
        Ok(ImportResult {
            library: self.snapshot()?,
            added_ids,
            skipped: scan.skipped,
        })
    }

    fn edit(&mut self, id: &str, apply: impl FnOnce(&mut Game)) -> Result<LibrarySnapshot, String> {
        self.store.transaction(|library| {
            let game = library
                .games
                .iter_mut()
                .find(|game| game.id == id)
                .ok_or_else(|| format!("找不到游戏: {id}"))?;
            apply(game);
            game.updated_at = unix_ms();
            Ok(())
        })?;
        self.revisions.advance();
        self.revisions.edited(id);
        self.snapshot()
    }

    pub(super) fn update(&mut self, id: &str, patch: GamePatch) -> Result<LibrarySnapshot, String> {
        let path_changed = patch.executable.as_ref().is_some_and(|path| {
            self.store
                .find_game(id)
                .is_some_and(|game| path != &game.executable)
        });
        let snapshot = self.edit(id, |game| changes::apply(game, patch))?;
        if path_changed {
            self.paths_revision = self.revisions.visible;
        }
        Ok(snapshot)
    }

    pub(super) fn remove(&mut self, id: &str) -> Result<LibrarySnapshot, String> {
        if self.has_active_game(id) {
            return Err("游戏正在运行，结束游玩后才能从游戏库移除".into());
        }
        self.game(id)?;
        self.store.transaction(|library| {
            library.games.retain(|game| game.id != id);
            library.sessions.retain(|session| session.game_id != id);
            Ok(())
        })?;
        self.revisions.advance();
        self.revisions.removed(id);
        self.paths_revision = self.revisions.visible;
        self.snapshot()
    }

    pub(super) fn begin_search(&mut self, id: String) -> Result<Ticket, String> {
        self.game(&id)?;
        self.revisions.begin(id, None)
    }

    pub(super) fn begin_import_search(
        &mut self,
        id: String,
    ) -> Result<(Ticket, Vec<String>), String> {
        let queries = import::metadata_queries(self.game(&id)?);
        Ok((self.begin_search(id)?, queries))
    }

    pub(super) fn begin_job(
        &mut self,
        id: String,
        expected: Option<u64>,
    ) -> Result<(Ticket, PathBuf), String> {
        self.writable()?;
        self.game(&id)?;
        let ticket = self.revisions.begin(id, expected)?;
        Ok((ticket, self.store.data_dir.clone()))
    }

    pub(super) fn verify(&self, ticket: &Ticket) -> Result<(), String> {
        self.revisions.verify(ticket)?;
        self.store
            .find_game(&ticket.id)
            .ok_or_else(revision::stale)?;
        Ok(())
    }

    pub(super) fn commit_job(
        &mut self,
        ticket: Ticket,
        update: impl FnOnce(&mut Game),
    ) -> Result<LibrarySnapshot, String> {
        self.verify(&ticket)?;
        self.edit(&ticket.id, update)
    }

    pub(super) fn add_record(
        &mut self,
        game_id: String,
        started_at: u64,
        duration_seconds: u64,
    ) -> Result<LibrarySnapshot, String> {
        if duration_seconds == 0 {
            return Err("游玩时长必须大于 0 秒".into());
        }
        self.game(&game_id)?;
        let ended_at = changes::manual_record_end(started_at, duration_seconds, unix_ms())?;
        let session = PlaySession {
            id: super::model::new_id("manual"),
            game_id,
            started_at,
            ended_at: Some(ended_at),
            duration_seconds,
            kind: PlaySessionKind::Manual,
            interrupted: false,
        };
        self.store.transaction(|library| {
            library.sessions.push(session);
            Ok(())
        })?;
        self.revisions.advance();
        self.snapshot()
    }

    pub(super) fn delete_record(&mut self, id: &str) -> Result<LibrarySnapshot, String> {
        let session = self
            .store
            .find_session(id)
            .ok_or_else(|| format!("找不到游玩记录: {id}"))?;
        if session.kind == PlaySessionKind::Tracked && session.ended_at.is_none() {
            return Err("正在进行的游玩记录不能删除".into());
        }
        self.store.transaction(|library| {
            library.sessions.retain(|item| item.id != id);
            library.heartbeats.remove(id);
            Ok(())
        })?;
        self.revisions.advance();
        self.snapshot()
    }

    fn ensure_idle(&self) -> Result<(), String> {
        self.store.ensure_writable()?;
        if !self.active_processes.is_empty()
            || self
                .store
                .library
                .sessions
                .iter()
                .any(|s| s.ended_at.is_none())
        {
            return Err("有游戏会话正在进行，结束游玩后才能备份或恢复".into());
        }
        Ok(())
    }

    pub(super) fn export(&mut self) -> Result<ExportPlan, String> {
        self.ensure_idle()?;
        // Restore installs images without replacing existing files. The plan
        // can read its original image paths while new work proceeds.
        ExportPlan::capture(&self.store)
    }

    pub(super) fn begin_restore(&mut self) -> Result<(PathBuf, u64), String> {
        self.ensure_idle()?;
        Ok((self.store.data_dir.clone(), self.revisions.visible))
    }

    pub(super) fn restore(
        &mut self,
        expected: u64,
        prepared: PreparedRestore,
    ) -> Result<LibrarySnapshot, String> {
        self.ensure_idle()?;
        if self.revisions.visible != expected {
            return Err("准备恢复期间游戏库已变化，请重新选择备份".into());
        }
        backup::commit_restore(&mut self.store, prepared)?;
        self.revisions.restored();
        self.paths_revision = self.revisions.visible;
        self.snapshot()
    }
}
