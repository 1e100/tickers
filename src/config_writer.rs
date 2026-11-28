use crate::data::{AppConfig, save_config};
use futures_channel::oneshot;
use std::{path::PathBuf, sync::mpsc, thread};

type Save = (AppConfig, oneshot::Sender<Result<(), String>>);

pub struct ConfigWriter {
    sender: Option<mpsc::Sender<Save>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl ConfigWriter {
    pub fn new(path: PathBuf) -> Self {
        let (sender, queue) = mpsc::channel::<Save>();
        let thread = thread::spawn(move || {
            for (cfg, reply) in queue {
                let result =
                    save_config(&path, &cfg).map_err(|e| format!("Config save failed: {e:#}"));
                let _ = reply.send(result);
            }
        });
        Self {
            sender: Some(sender),
            thread: Some(thread),
        }
    }
    pub fn save(&self, cfg: &AppConfig) -> oneshot::Receiver<Result<(), String>> {
        let (reply, completion) = oneshot::channel();
        if let Some(sender) = &self.sender {
            let _ = sender.send((cfg.clone(), reply));
        }
        completion
    }
}
impl Drop for ConfigWriter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_drains_saves_in_edit_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tickers.yaml");
        let mut cfg = crate::data::load_config(&path).unwrap();
        let writer = ConfigWriter::new(path.clone());
        for symbol in ["A", "B", "C"] {
            cfg.symbols.push(symbol.into());
            drop(writer.save(&cfg));
        }
        drop(writer);
        assert_eq!(
            crate::data::load_config(&path).unwrap().symbols,
            cfg.symbols
        );
    }
}
