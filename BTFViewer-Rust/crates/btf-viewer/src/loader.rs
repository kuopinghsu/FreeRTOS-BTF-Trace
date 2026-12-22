//! Background trace loading with progress (mirrors the Qt worker + loading skeleton).

use btf_core::BtfTrace;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

pub enum LoadMsg {
    Progress(u8, String),
    Done(Result<Arc<BtfTrace>, String>),
}

pub struct LoadJob {
    pub path: String,
    pub pct: u8,
    pub message: String,
    rx: Receiver<LoadMsg>,
}

impl LoadJob {
    pub fn spawn(path: String, ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        let p = path.clone();
        thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let mut cb = move |pct: u8, msg: &str| {
                let _ = tx2.send(LoadMsg::Progress(pct, msg.to_string()));
                ctx2.request_repaint();
            };
            let res = btf_core::parse_btf(&p, Some(&mut cb)).map(Arc::new);
            let _ = tx.send(LoadMsg::Done(res));
            ctx.request_repaint();
        });
        Self {
            path,
            pct: 0,
            message: "Reading file…".into(),
            rx,
        }
    }

    /// Drain messages; returns the final result once done.
    pub fn poll(&mut self) -> Option<Result<Arc<BtfTrace>, String>> {
        loop {
            match self.rx.try_recv() {
                Ok(LoadMsg::Progress(p, s)) => {
                    self.pct = p;
                    self.message = s;
                }
                Ok(LoadMsg::Done(r)) => return Some(r),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some(Err("The trace reader stopped unexpectedly.".into())),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_that_dies_is_an_error() {
        let (tx, rx) = channel();
        let mut job = LoadJob { path: String::new(), pct: 0, message: String::new(), rx };
        tx.send(LoadMsg::Progress(5, "Reading".into())).unwrap();
        assert!(job.poll().is_none());
        drop(tx);
        assert!(matches!(job.poll(), Some(Err(_))));
        assert_eq!(job.pct, 5);
    }
}
