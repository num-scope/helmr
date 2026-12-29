//! Blank tabs live in the desktop until the first message creates a session.
use crate::{Model, bot::Preset, models::ChatDefaults};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TabOrder {
    History(u64),
    Opened(Instant),
}

pub struct DraftTab {
    pub id: String,
    pub number: u64,
    pub order: TabOrder,
    pub defaults: ChatDefaults,
    initial_model: Option<Preset>,
}

impl DraftTab {
    pub fn choice<'a>(&'a self, m: &'a Model) -> Option<&'a Preset> {
        m.choices.get(&self.id).or(self.initial_model.as_ref())
    }
}

#[derive(Default)]
pub struct DraftTabs {
    pub entries: Vec<DraftTab>,
    current: usize,
    next: u64,
}

impl DraftTabs {
    fn add(&mut self, defaults: &ChatDefaults) {
        self.next += 1;
        self.current = self.entries.len();
        self.entries.push(DraftTab {
            id: uuid::Uuid::new_v4().to_string(),
            number: self.next,
            order: TabOrder::Opened(Instant::now()),
            // Keep open drafts stable even when a different tab changes the defaults.
            defaults: defaults.clone(),
            initial_model: None,
        });
    }

    fn pop_current(&mut self) -> Option<DraftTab> {
        if self.entries.is_empty() {
            return None;
        }
        let tab = self.entries.remove(self.current);
        self.current = self.current.min(self.entries.len().saturating_sub(1));
        if self.entries.is_empty() {
            self.next = 0;
        }
        Some(tab)
    }
}

impl Model {
    pub fn session_order(&self, s: &crate::Summary) -> TabOrder {
        self.tab_order
            .get(&s.id)
            .copied()
            .unwrap_or(TabOrder::History(s.updated_at))
    }

    // Match the visible tab order, including drafts and tabs in the overflow menu.
    pub(crate) fn adjacent_tab(&self, current: &str) -> Option<(String, bool)> {
        let folder = &self.prefs.folder;
        let drafts = self
            .draft_tabs
            .get(folder)
            .into_iter()
            .flat_map(|tabs| &tabs.entries)
            .map(|tab| (tab.order, &tab.id, true));
        let sessions = self
            .summaries
            .values()
            .filter(|s| &s.cwd == folder && s.status != crate::Status::Closed)
            .map(|s| (self.session_order(s), &s.id, false));
        let mut tabs: Vec<_> = drafts.chain(sessions).collect();
        tabs.sort_unstable();
        let i = tabs.iter().position(|(_, id, _)| *id == current)?;
        let (_, id, draft) = tabs.get(i + 1).or_else(|| tabs.get(i.checked_sub(1)?))?;
        Some(((*id).clone(), *draft))
    }

    pub fn all_agents_hidden(&self) -> bool {
        !self.providers.is_empty()
            && self
                .providers
                .iter()
                .all(|id| self.prefs.hidden_agents.contains(id))
    }

    pub fn show_agent(&mut self, provider: &str, visible: bool) {
        if visible {
            self.prefs.hidden_agents.remove(provider);
        } else {
            self.prefs.hidden_agents.insert(provider.to_owned());
            for tabs in self.draft_tabs.values_mut() {
                for tab in &mut tabs.entries {
                    // Keep text, attachments and explicit bot bindings. Never touch live sessions.
                    if self
                        .choices
                        .get(&tab.id)
                        .is_some_and(|p| p.id.is_empty() && p.provider == provider)
                    {
                        self.choices.remove(&tab.id);
                        self.options.remove(&tab.id);
                        self.pending_changes.remove(&tab.id);
                        tab.initial_model = None;
                    } else if tab
                        .initial_model
                        .as_ref()
                        .is_some_and(|p| p.provider == provider)
                    {
                        tab.initial_model = None;
                    }
                }
            }
        }
        self.prefs.save();
    }

    pub fn ensure_draft(&mut self) {
        if self.prefs.selected.is_empty() && !self.prefs.folder.is_empty() {
            let tabs = self
                .draft_tabs
                .entry(self.prefs.folder.clone())
                .or_default();
            if tabs.entries.is_empty() {
                tabs.add(&self.prefs.settings.chat);
            }
            if self.online
                && self.choice().is_none()
                && let Some(model) = self.first_model()
                && let Some(tab) = self.current_draft_mut()
            {
                tab.initial_model = Some(model);
            }
        }
    }

    pub fn current_draft(&self) -> Option<&DraftTab> {
        if !self.prefs.selected.is_empty() {
            return None;
        }
        let tabs = self.draft_tabs.get(&self.prefs.folder)?;
        tabs.entries.get(tabs.current)
    }

    pub fn current_draft_mut(&mut self) -> Option<&mut DraftTab> {
        if !self.prefs.selected.is_empty() {
            return None;
        }
        let tabs = self.draft_tabs.get_mut(&self.prefs.folder)?;
        tabs.entries.get_mut(tabs.current)
    }

    pub fn choice(&self) -> Option<&Preset> {
        self.current_draft()?.choice(self)
    }

    pub fn compose_key(&self) -> &str {
        if !self.prefs.selected.is_empty() {
            return &self.prefs.selected;
        }
        self.current_draft().map_or("", |tab| &tab.id)
    }

    pub fn new_chat(&mut self) {
        if self.pending.contains("") || self.prefs.folder.is_empty() {
            return;
        }
        self.draft_tabs
            .entry(self.prefs.folder.clone())
            .or_default()
            .add(&self.prefs.settings.chat);
        self.reveal_tab = true;
        self.select(String::new());
    }

    pub fn select_draft(&mut self, id: &str) {
        if !self.pending.contains("")
            && let Some(tabs) = self.draft_tabs.get_mut(&self.prefs.folder)
            && let Some(index) = tabs.entries.iter().position(|t| t.id == id)
        {
            tabs.current = index;
            self.select(String::new());
        }
    }

    pub fn has_content(&self, key: &str) -> bool {
        self.quotes.contains_key(key)
            || self
                .drafts
                .get(key)
                .is_some_and(|text| !text.trim().is_empty())
            || self.files.get(key).is_some_and(|paths| !paths.is_empty())
    }

    pub fn discard_draft(&mut self) {
        if !self.prefs.selected.is_empty() || self.pending.contains("") {
            return;
        }
        if let Some(tabs) = self.draft_tabs.get_mut(&self.prefs.folder)
            && let Some(DraftTab { id, .. }) = tabs.pop_current()
        {
            self.reveal_tab = true;
            self.options.remove(&id);
            self.pending_changes.remove(&id);
            self.choices.remove(&id);
            self.home_drafts.remove(&id);
            self.drafts.remove(&id);
            self.skill_aliases.remove(&id);
            self.files.remove(&id);
            if tabs.entries.is_empty()
                && let Some(session) = self
                    .summaries
                    .values()
                    .filter(|s| {
                        s.cwd == self.prefs.folder && s.status != helmr_protocol::Status::Closed
                    })
                    .max_by_key(|s| s.updated_at)
            {
                self.select(session.id.clone());
                return;
            }
            self.select(String::new());
        }
    }

    // A create request locks the current draft through acknowledgement or recovery.
    pub fn bind_draft(&mut self, session: &str) {
        let Some(tab) = self
            .draft_tabs
            .get_mut(&self.prefs.folder)
            .and_then(DraftTabs::pop_current)
        else {
            return;
        };
        self.tab_order.insert(session.to_owned(), tab.order);
        let key = tab.id;
        self.options.remove(&key);
        if let Some(change) = self.pending_changes.remove(&key) {
            self.pending_changes.insert(session.to_owned(), change);
        }
        self.home_drafts.remove(&key);
        if let Some(bot) = self.choices.remove(&key)
            && !bot.name.is_empty()
        {
            self.prefs.bot_names.insert(session.to_owned(), bot.name);
        }
        if let Some(text) = self.drafts.remove(&key) {
            self.drafts.insert(session.to_owned(), text);
        }
        if let Some(aliases) = self.skill_aliases.remove(&key) {
            self.skill_aliases.insert(session.to_owned(), aliases);
        }
        if let Some(files) = self.files.remove(&key) {
            self.files.insert(session.to_owned(), files);
        }
    }
}
