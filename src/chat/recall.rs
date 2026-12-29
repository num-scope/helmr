use super::{Chat, Item, Kind, Model};
use cpui::{Key, Response, Shortcut, Ui};

// Keep the draft and its skill aliases intact until the user edits or sends a preview.
pub(super) struct Preview {
    seq: u64,
    pub(super) text: String,
    // Allow immediate direction changes until the user moves the caret.
    caret: Option<usize>,
}

impl Chat {
    pub(super) fn composer_text<'a>(&'a self, m: &'a Model) -> &'a str {
        self.recall
            .as_ref()
            .map(|p| p.text.as_str())
            .or_else(|| m.drafts.get(&self.editor).map(String::as_str))
            .unwrap_or_default()
    }

    pub(super) fn accept_recall(&mut self, m: &mut Model) {
        if let Some(preview) = self.recall.take() {
            m.skill_aliases.remove(&self.editor);
            m.drafts.insert(self.editor.clone(), preview.text);
        }
    }

    pub(super) fn recall_keys(&mut self, ui: &mut Ui, m: &mut Model) {
        if self.menu.is_open() {
            return;
        }
        let Some(input) = self.input.as_ref().filter(|r| r.focused()) else {
            return;
        };
        if self.recall.is_some()
            && ui.key_pressed_on(input, Key::Escape)
            && ui.take_key(Key::Escape)
        {
            self.recall = None;
            let end = self.composer_text(m).len();
            ui.select_text(input, end..end);
            return;
        }
        let Some(selection) = ui.text_selection(input) else {
            return;
        };
        let caret = selection.caret;
        if let Some(preview) = &mut self.recall
            && (preview.caret != Some(caret) || !selection.range().is_empty() || input.pressed())
        {
            preview.caret = None;
        }
        if !selection.range().is_empty()
            || ui.input().shift
            || ui.input().command
            || !ui.input().text.is_empty()
        {
            return;
        }
        let browsing = self.recall.as_ref().is_some_and(|p| p.caret.is_some());
        let key = if (browsing || caret == 0) && ui.key_pressed_on(input, Key::Up) {
            Key::Up
        } else if self
            .recall
            .as_ref()
            .is_some_and(|p| browsing || caret == p.text.len())
            && ui.key_pressed_on(input, Key::Down)
        {
            Key::Down
        } else {
            return;
        };
        let Some(timeline) = m.timelines.get(&m.prefs.selected) else {
            return;
        };
        if ui
            .input()
            .shortcuts
            .iter()
            .any(|s| s.key == key.into() && *s != Shortcut::new(key))
            || !ui.take_key(key)
        {
            return;
        }
        // Sequence numbers stay stable when older pages are prepended.
        let items = &timeline.items;
        let current = self.recall.as_ref();
        let split = current.map_or(items.len(), |p| {
            items.partition_point(|i| i.created_seq < p.seq)
        });
        let message = |item: &&Item| item.kind == Kind::User && !item.text.trim().is_empty();
        let different = |item: &&Item| current.is_none_or(|p| p.text != item.text);
        let mut older = items[..split].iter().rev().filter(message);
        let next = if key == Key::Up {
            older.find(different)
        } else {
            items[split..].iter().filter(message).find(different)
        };
        if let Some(item) = next {
            let at = if key == Key::Up { 0 } else { item.text.len() };
            self.recall = Some(Preview {
                seq: item.created_seq,
                text: item.text.clone(),
                caret: Some(at),
            });
            ui.select_text(input, at..at);
        } else if key == Key::Down {
            self.recall = None;
            let end = self.composer_text(m).len();
            ui.select_text(input, end..end);
        }
        if key == Key::Up
            && timeline.before.is_some()
            && m.online
            && !older.any(|i| next.is_some_and(|n| n.text != i.text))
        {
            m.history();
        }
    }
}

// Check the current selection after the editor has handled any selection keys in this frame.
pub(super) fn ctrl_c(ui: &mut Ui, input: &Response, text: &str) {
    if input.focused()
        && !text.is_empty()
        && ui.input().shortcuts.contains(&Shortcut::new('c').ctrl())
        && let Some(selection) = ui.text_selection(input)
    {
        if selection.range().is_empty() {
            ui.replace_text(input, 0..text.len(), "");
        } else if cfg!(target_os = "macos") {
            ui.copy_text(&text[selection.range()]);
        }
    }
}
