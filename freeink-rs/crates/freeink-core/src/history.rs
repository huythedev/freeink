use crate::model::{Item, Page, PageTemplate, PdfPage};
use crate::room::PdfPart;
use std::collections::VecDeque;
use std::sync::Arc;

pub const MAX_HISTORY: usize = 45;

#[derive(Debug, Clone)]
pub struct PageSnapshot {
    pub id: Option<String>,
    pub template: PageTemplate,
    pub items: Vec<Arc<Item>>,
    pub pdf: Option<PdfPage>,
}

impl PageSnapshot {
    /// Whether this snapshot still matches `page` without cloning anything.
    pub fn matches(&self, page: &Page) -> bool {
        fn pdf(p: &PdfPage) -> (&str, u32, f64, &[PdfPart]) {
            (p.file.as_str(), p.page, p.height, p.parts.as_slice())
        }
        self.id == page.id
            && self.template == page.template
            && self.pdf.as_ref().map(pdf) == page.pdf.as_ref().map(pdf)
            && self.items.len() == page.items.len()
            && self
                .items
                .iter()
                .zip(&page.items)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

#[derive(Debug, Clone)]
pub struct HistorySnapshot {
    pub pages: Vec<Arc<PageSnapshot>>,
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

    pub fn last(&self) -> Option<&HistorySnapshot> {
        self.past.back()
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
