//! Runtime revisions are independent of the v1 file format and of wall time.
//! A poll can advance the visible clock without invalidating a metadata lookup.
use super::model::LibrarySnapshot;
use std::collections::HashMap;

#[derive(Debug)]
pub(super) struct Ticket {
    pub(super) id: String,
    revision: u64,
    request: u64,
}

pub(super) struct Revisions {
    pub(super) visible: u64,
    pub(super) generation: u64,
    changed: HashMap<String, u64>,
    requests: HashMap<String, u64>,
    next_request: u64,
}

impl Revisions {
    pub(super) fn new() -> Self {
        Self {
            visible: 1,
            generation: 1,
            changed: HashMap::new(),
            requests: HashMap::new(),
            next_request: 0,
        }
    }

    pub(super) fn stamp(&self, snapshot: &mut LibrarySnapshot) {
        snapshot.revision = self.visible;
        snapshot.game_revisions = snapshot
            .games
            .iter()
            .map(|game| (game.id.clone(), self.game_revision(&game.id)))
            .collect();
    }

    pub(super) fn advance(&mut self) {
        self.visible += 1;
    }

    pub(super) fn edited(&mut self, id: &str) {
        self.changed.insert(id.to_string(), self.visible);
        self.requests.remove(id);
    }

    pub(super) fn removed(&mut self, id: &str) {
        self.changed.remove(id);
        self.requests.remove(id);
    }

    pub(super) fn restored(&mut self) {
        self.advance();
        self.generation = self.visible;
        self.changed.clear();
        self.requests.clear();
    }

    fn game_revision(&self, id: &str) -> u64 {
        self.changed.get(id).copied().unwrap_or(self.generation)
    }

    pub(super) fn begin(&mut self, id: String, expected: Option<u64>) -> Result<Ticket, String> {
        let revision = self.game_revision(&id);
        if expected.is_some_and(|version| version != revision) {
            return Err(stale());
        }
        self.next_request += 1;
        self.requests.insert(id.clone(), self.next_request);
        Ok(Ticket {
            id,
            revision,
            request: self.next_request,
        })
    }

    pub(super) fn verify(&self, ticket: &Ticket) -> Result<(), String> {
        if self.game_revision(&ticket.id) != ticket.revision
            || self.requests.get(&ticket.id) != Some(&ticket.request)
        {
            return Err(stale());
        }
        Ok(())
    }
}

pub(super) fn stale() -> String {
    "游戏资料已发生变化或已有更新的请求，请重新搜索后再应用".to_string()
}
