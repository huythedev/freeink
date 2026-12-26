use crate::model::{Item, Page, PageTemplate, PdfPage};
use crate::room::PdfPart;
use std::collections::{HashMap, VecDeque};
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

impl From<&Page> for PageSnapshot {
    fn from(page: &Page) -> Self {
        Self {
            id: page.id.clone(),
            template: page.template,
            items: page.items.clone(),
            pdf: page.pdf.clone(),
        }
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

    /// Another device changed the note from `before` to `after`. No step may take that back.
    pub fn carry(&mut self, before: &[Page], after: &[Page]) {
        let before: Vec<_> = before.iter().map(|p| Arc::new(p.into())).collect();
        let same = |p: &Page| {
            before
                .iter()
                .find(|old: &&Arc<PageSnapshot>| old.matches(p))
        };
        let after = after
            .iter()
            .map(|p| same(p).map_or_else(|| Arc::new(p.into()), Arc::clone));
        let after: Vec<_> = after.collect();
        for step in self.past.iter_mut().chain(&mut self.future) {
            carry_pages(&mut step.pages, &before, &after);
        }
    }
}

fn place(pages: &[Arc<PageSnapshot>], page: &PageSnapshot) -> Option<usize> {
    pages.iter().position(|p| p.id == page.id)
}

fn carry_pages(
    step: &mut Vec<Arc<PageSnapshot>>,
    before: &[Arc<PageSnapshot>],
    after: &[Arc<PageSnapshot>],
) {
    let same_order = step.iter().map(|p| &p.id).eq(before.iter().map(|p| &p.id));
    for (n, new) in after.iter().enumerate() {
        match (place(before, new), place(step, new)) {
            (Some(old), Some(here)) => carry_items(&mut step[here], &before[old], new),
            (None, None) => {
                let behind = n.checked_sub(1).map(|n| place(step, &after[n]));
                let at = behind.map_or(0, |page| page.map_or(step.len(), |page| page + 1));
                step.insert(at, Arc::clone(new));
            }
            _ => {} // only this step does not have it, or has it, too
        }
    }
    let stays =
        |page: &Arc<PageSnapshot>| place(after, page).is_some() || place(before, page).is_none();
    if step.iter().any(stays) {
        step.retain(stays);
    }
    if same_order {
        step.sort_by_key(|page| place(after, page));
    }
}

fn carry_items(
    step: &mut Arc<PageSnapshot>,
    before: &Arc<PageSnapshot>,
    after: &Arc<PageSnapshot>,
) {
    if Arc::ptr_eq(before, after) {
        return; // and the steps go on sharing the page
    }
    let step = Arc::make_mut(step);
    if step.template == before.template {
        step.template = after.template;
    }
    if step.pdf == before.pdf {
        step.pdf = after.pdf.clone();
    }
    let by_id = |page: &PageSnapshot| -> HashMap<_, _> {
        let items = page.items.iter();
        items
            .map(|i| (i.id().map(String::from), i.clone()))
            .collect()
    };
    let (old, mut new) = (by_id(before), by_id(after));
    step.items.retain_mut(|item| {
        let id = item.id().map(String::from);
        match (old.get(&id), new.remove(&id)) {
            (Some(old), Some(new)) if item == old => *item = new,
            (Some(_), None) => return false,
            _ => {}
        }
        true
    });
    let added = after.items.iter().filter(|item| {
        let id = item.id().map(String::from);
        new.contains_key(&id) && !old.contains_key(&id)
    });
    step.items.extend(added.map(Arc::clone));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, PageTemplate};

    fn page(id: &str, items: &[(&str, &str)]) -> Page {
        let text = |(id, text): &(&str, &str)| -> Arc<Item> {
            let json = serde_json::json!({"kind": "text", "id": id, "text": text, "x": 1, "y": 1});
            Arc::new(serde_json::from_value(json).unwrap())
        };
        let mut page = Page::new(PageTemplate::Ruled);
        page.id = Some(id.into());
        page.items = items.iter().map(text).collect();
        page
    }

    fn texts(pages: &[Arc<PageSnapshot>]) -> Vec<String> {
        let texts = |page: &PageSnapshot| -> String {
            let items = page.items.iter().map(|item| match &**item {
                Item::Text { text, .. } => text.as_str(),
                _ => "?",
            });
            items.collect::<Vec<_>>().join(" ")
        };
        let id = |page: &PageSnapshot| page.id.clone().unwrap();
        let pages = pages.iter().map(|p| format!("{}: {}", id(p), texts(p)));
        pages.collect()
    }

    #[test]
    fn undo_keeps_what_another_device_did() {
        let mut history = HistoryStack::new();
        let steps = |pages: &[Page]| HistorySnapshot {
            pages: pages.iter().map(|p| Arc::new(p.into())).collect(),
        };
        let mut step = |pages: Vec<Page>| history.push(steps(&pages));
        // Here somebody erased z, wrote b, changed c, and added page 3.
        let first = [("a", "a"), ("c", "c"), ("x", "x"), ("z", "z")];
        step(vec![page("1", &first), page("2", &[("m", "m")])]);
        let now = [("a", "a"), ("b", "b"), ("c", "C"), ("x", "x")];
        let last = vec![page("1", &now), page("2", &[("m", "m")]), page("3", &[])];
        step(last.clone());
        // Another device wrote n and o, changed a and c, erased x, and moved, added and deleted pages.
        let there = [("a", "A"), ("b", "b"), ("c", "Cc"), ("o", "o")];
        let after = [page("4", &[]), page("3", &[("n", "n")]), page("1", &there)];
        history.carry(&last, &after);

        let current = steps(&after);
        let step = history.undo(current).unwrap();
        assert_eq!(texts(&step.pages), texts(&steps(&after).pages));
        let step = history.undo(step).unwrap();
        assert_eq!(texts(&step.pages), ["4: ", "1: A c z o"]);
        assert!(history.can_redo());
    }
}
