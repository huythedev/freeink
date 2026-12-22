use crate::model::{Item, PageTemplate, PdfPage};
use std::collections::VecDeque;
use std::sync::Arc;

pub const MAX_HISTORY: usize = 45;

#[derive(Debug, Clone)]
pub struct PageSnapshot {
    pub template: PageTemplate,
    pub items: Vec<Arc<Item>>,
    pub pdf: Option<PdfPage>,
}

#[derive(Debug, Clone)]
pub struct HistorySnapshot {
    pub title: String,
    pub pages: Vec<PageSnapshot>,
}

/// Zero-copy-on-unchanged-item undo/redo stack mirroring `snapshotPages` in JS.
#[derive(Debug, Default)]
pub struct HistoryStack {
    past: VecDeque<HistorySnapshot>,
    future: Vec<HistorySnapshot>,
}

impl HistoryStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, snapshot: HistorySnapshot) {
        if self.past.len() >= MAX_HISTORY {
            self.past.pop_front();
        }
        self.past.push_back(snapshot);
        self.future.clear();
    }

    pub fn undo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let prev = self.past.pop_back()?;
        self.future.push(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: HistorySnapshot) -> Option<HistorySnapshot> {
        let next = self.future.pop()?;
        self.past.push_back(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }
}
