//! The sole owner of writable library state is a FIFO worker. A caller submits
//! only the short read/commit phases. Blocking I/O between phases belongs to
//! the caller, so a slow lookup never holds a place in the commit queue.
use super::{service::LibraryService, store::GameStore};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc},
    thread,
};

type Operation = Box<dyn FnOnce(&mut LibraryService) + Send>;

enum Request {
    Run(Operation),
    Stop,
}

struct Worker {
    sender: mpsc::Sender<Request>,
    handle: Option<thread::JoinHandle<()>>,
    managed_art_dir: PathBuf,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Drain queued operations and release the directory lock before the
        // last handle returns. A worker never submits a request to itself.
        let _ = self.sender.send(Request::Stop);
        if let Some(handle) = self.handle.take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

#[derive(Clone)]
pub struct GameState(Arc<Worker>);

impl GameState {
    pub(super) fn start(store: GameStore) -> Result<Self, String> {
        let managed_art_dir = store.managed_art_dir.clone();
        let (sender, receiver) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("game-library-writer".into())
            .spawn(move || {
                let mut service = LibraryService::new(store);
                while let Ok(Request::Run(operation)) = receiver.recv() {
                    operation(&mut service);
                }
            })
            .map_err(|error| format!("启动游戏库写入服务失败: {error}"))?;
        Ok(Self(Arc::new(Worker {
            sender,
            handle: Some(handle),
            managed_art_dir,
        })))
    }

    pub(crate) fn managed_art_dir(&self) -> PathBuf {
        self.0.managed_art_dir.clone()
    }

    // Invoked on a blocking task or process monitor, never the UI thread.
    pub(super) fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut LibraryService) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (reply, result) = mpsc::sync_channel(1);
        self.0
            .sender
            .send(Request::Run(Box::new(move |service| {
                let _ = reply.send(operation(service));
            })))
            .map_err(|_| "游戏库写入服务已停止，请重新打开应用".to_string())?;
        result
            .recv()
            .map_err(|_| "游戏库写入服务意外中止，请重新打开应用".to_string())?
    }
}
