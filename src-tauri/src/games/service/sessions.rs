use super::{
    duration_seconds, import, unix_ms, LibraryService, LibrarySnapshot, PlaySession,
    PlaySessionKind,
};
use crate::games::model::{new_id, GameStatus};
use std::path::PathBuf;

pub(super) struct ActiveProcess {
    session_id: String,
    executable: String,
}

pub(in crate::games) struct PendingFinish {
    record: PlaySession,
    generation: u64,
}

pub(in crate::games) struct Launch {
    pub(in crate::games) executable: PathBuf,
    pub(in crate::games) directory: PathBuf,
    pub(in crate::games) session_id: String,
}

impl LibraryService {
    pub(super) fn has_active_game(&self, id: &str) -> bool {
        self.active_processes.contains_key(id)
            || self.store.library.sessions.iter().any(|s| {
                s.game_id == id && s.kind == PlaySessionKind::Tracked && s.ended_at.is_none()
            })
    }

    // A reservation prevents a second launch or restore while the OS starts
    // the executable. Spawning and waiting for a child both happen elsewhere.
    pub(in crate::games) fn reserve_launch(&mut self, id: &str) -> Result<Launch, String> {
        self.writable()?;
        if self.has_active_game(id) {
            return Err("该游戏已经在运行，不能重复启动".into());
        }
        let game = self.game(id)?;
        if self
            .active_processes
            .values()
            .any(|active| import::is_same_executable(&active.executable, &game.executable))
        {
            return Err("该可执行文件已经由一个运行中的游戏条目启动".into());
        }
        let launch = Launch {
            session_id: new_id("session"),
            executable: PathBuf::from(&game.executable),
            directory: PathBuf::from(&game.working_dir),
        };
        self.active_processes.insert(
            id.to_owned(),
            ActiveProcess {
                session_id: launch.session_id.clone(),
                executable: game.executable.clone(),
            },
        );
        Ok(launch)
    }

    fn owns_session(&self, id: &str, session_id: &str) -> bool {
        self.active_processes
            .get(id)
            .is_some_and(|active| active.session_id == session_id)
    }

    pub(in crate::games) fn cancel_launch(&mut self, id: &str, session_id: &str) {
        if self.owns_session(id, session_id) {
            self.active_processes.remove(id);
        }
    }

    pub(in crate::games) fn started(
        &mut self,
        id: &str,
        session_id: String,
        now: u64,
    ) -> Result<LibrarySnapshot, String> {
        if !self.owns_session(id, &session_id) || self.store.find_session(&session_id).is_some() {
            return Err("游戏启动请求已失效".into());
        }
        self.store.library.sessions.push(PlaySession {
            id: session_id.clone(),
            game_id: id.to_string(),
            started_at: now,
            ended_at: None,
            duration_seconds: 0,
            kind: PlaySessionKind::Tracked,
            interrupted: false,
        });
        self.store.library.heartbeats.insert(session_id, now);
        if let Some(game) = self.store.find_game_mut(id) {
            if game.status == GameStatus::Unplayed {
                game.status = GameStatus::Playing;
            }
        }
        // Unlike a metadata edit, a started process cannot be rolled back on a
        // disk error. Keep it tracked, and retry persistence at session end.
        self.revisions.advance();
        self.store.save().map_err(|error| {
            format!("游戏已经启动，但会话状态持久化失败。进程监控仍在运行: {error}")
        })?;
        self.snapshot()
    }

    pub(in crate::games) fn heartbeat(&mut self, session_id: &str, now: u64) -> Result<(), String> {
        let sessions = &self.store.library.sessions;
        let index = sessions
            .iter()
            .rposition(|session| session.id == session_id)
            .ok_or_else(|| format!("找不到游玩会话: {session_id}"))?;
        let before = sessions[index].duration_seconds;
        self.store.heartbeat_session(session_id, now)?;
        if self.store.library.sessions[index].duration_seconds != before {
            self.revisions.advance();
        }
        Ok(())
    }

    pub(in crate::games) fn finish(
        &mut self,
        game_id: &str,
        session_id: &str,
        interrupted: bool,
    ) -> Result<Option<PendingFinish>, String> {
        if !self.owns_session(game_id, session_id) {
            return Ok(None);
        }
        let session = self
            .store
            .library
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| format!("找不到游玩会话: {session_id}"))?;
        // A wall-clock correction must not erase time already displayed.
        let recorded = session
            .started_at
            .saturating_add(session.duration_seconds.saturating_mul(1000));
        let ended_at = unix_ms().max(recorded);
        session.ended_at = Some(ended_at);
        session.duration_seconds = duration_seconds(session.started_at, ended_at);
        session.interrupted = interrupted;
        let pending = session.clone();
        self.store.library.heartbeats.remove(session_id);
        self.active_processes.remove(game_id);
        self.revisions.advance();
        // A disk error must not resurrect a process that has already stopped.
        if let Err(error) = self.store.save() {
            eprintln!("[YuaToolkit] 保存已结束会话 {session_id} 失败: {error}");
            return Ok(Some(PendingFinish {
                record: pending,
                generation: self.revisions.generation,
            }));
        }
        Ok(None)
    }

    pub(in crate::games) fn retry_finish(&mut self, pending: &PendingFinish) -> Result<(), String> {
        if self.revisions.generation == pending.generation
            && self.store.find_session(&pending.record.id) == Some(&pending.record)
        {
            self.store.save()?;
        }
        Ok(())
    }
}
