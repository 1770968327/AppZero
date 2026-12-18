use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tauri::ipc::Channel;

#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub detail: String,
    pub done: u64,
    pub total: u64,
}
#[derive(Default, Clone)]
pub struct Job {
    pub stop: Arc<AtomicBool>,
    pub channel: Option<Channel<Progress>>,
}
impl Job {
    pub fn canceled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.canceled(), "操作已停止");
        Ok(())
    }
    pub fn report(&self, stage: impl Into<String>, detail: impl Into<String>, done: u64, total: u64) {
        if let Some(c) = &self.channel {
            let _ = c.send(Progress { stage: stage.into(), detail: detail.into(), done, total });
        }
    }
}
