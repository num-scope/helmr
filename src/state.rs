mod delegation;
mod registry;
use crate::client::{Client, Update};
use crate::drafts::TabOrder;
pub(crate) use delegation::{Delegation, TaskLink, failed_request};
use helmr_protocol::{
    Command as Cmd, Item, Kind, MAX_TEXT, QueuedMessage, Session, Snapshot, Status, Summary,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendMode {
    Start,
    Queue,
    Steer,
}

enum SendSource {
    Composer { text: String, compact: bool },
    InlineAnswer(String),
    QueueEdit(QueuedMessage),
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct QuoteSource {
    pub item: String,
    // Selectable paragraph and byte offset in its rendered text, independent of line wraps.
    pub position: Option<(usize, usize)>,
}

impl From<&str> for QuoteSource {
    fn from(item: &str) -> Self {
        Self {
            item: item.into(),
            position: None,
        }
    }
}

fn id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[serde(skip)]
    pub(crate) changed: std::cell::Cell<bool>,
    pub(crate) cache_revision: Option<u64>,
    #[serde(skip)]
    pub host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onboarding: Option<crate::welcome::Step>,
    pub workspace: crate::workspace::Workspace,
    pub settings: crate::workspace::Settings,
    // Each host has its own desktop file. Settings are shared across hosts.
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    pub hidden_agents: HashSet<String>,
    pub dark: Option<bool>,
    pub collapsed: bool,
    pub folder: String,
    pub in_chat: bool,
    pub chat_root: String,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub chat_titles: HashMap<String, String>,
    pub bots: Vec<crate::bot::Preset>,
    pub favorites: Vec<(String, String, helmr_protocol::ModelSource)>,
    pub bot_names: HashMap<String, String>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub(crate) task_links: HashMap<String, TaskLink>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub(crate) model_changes: HashMap<String, HashMap<String, crate::models::SelectionChange>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub(crate) quote_sources: HashMap<String, HashMap<String, QuoteSource>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub(crate) deliveries: HashMap<String, delegation::Delivery>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub(crate) running_bots: HashMap<String, u64>,
    pub read: HashMap<String, u64>,
    pub selected: String,
}
impl Prefs {
    fn config(host: &str) -> String {
        if host.is_empty() {
            "desktop.json".into()
        } else {
            let encoded = host
                .as_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            format!("desktop-ssh-{encoded}.json")
        }
    }

    pub fn load() -> Self {
        Self::load_host("")
    }
    fn read_desktop(home: &std::path::Path, host: &str) -> Self {
        match std::fs::read(home.join(Self::config(host))) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_default(),
            // Older desktop files have no onboarding field. Only a missing local file
            // starts the guide, even when Core already has its own data in this directory.
            Err(e) if host.is_empty() && e.kind() == std::io::ErrorKind::NotFound => {
                let _ = std::fs::create_dir_all(home);
                Self {
                    onboarding: Some(crate::welcome::Step::Agents),
                    ..Default::default()
                }
            }
            Err(_) => Self::default(),
        }
    }
    pub fn load_host(host: &str) -> Self {
        let mut prefs = helmr_protocol::home()
            .map(|home| Self::read_desktop(&home, host))
            .unwrap_or_default();
        prefs.host = host.to_owned();
        if prefs.onboarding.is_none()
            && prefs.folder.is_empty()
            && prefs.selected.is_empty()
            && prefs.workspace.projects.is_empty()
            && prefs.settings.view == crate::workspace::View::Spaces
        {
            prefs.in_chat = true;
            prefs.settings.view = crate::workspace::View::Chats;
        }
        if host.is_empty() {
            prefs.settings.language.install();
        }
        prefs.init_workspace();
        prefs
    }
    // Navigation stays with its host, including the selected chat or project.
    pub fn sync_settings(&mut self, source: &Prefs) -> bool {
        let view = std::mem::replace(&mut self.settings.view, source.settings.view);
        let changed = self.settings != source.settings || self.dark != source.dark;
        if changed {
            self.settings.clone_from(&source.settings);
            self.dark = source.dark;
        }
        self.settings.view = view;
        changed
    }

    pub fn save(&self) {
        self.changed.set(true);
        if cfg!(test) && std::env::var_os("HELMR_HOME").is_none() {
            return;
        }
        use std::io::Write;
        if let Some(home) = helmr_protocol::home() {
            let tmp = home.join(format!(".desktop-{}", id()));
            if let Ok(mut file) = helmr_protocol::private_file()
                .write(true)
                .create_new(true)
                .open(&tmp)
                && file.write_all(&serde_json::to_vec(self).unwrap()).is_ok()
            {
                let _ = std::fs::rename(tmp, home.join(Self::config(&self.host)));
            }
        }
    }
}

pub use helmr_client::Timeline;

pub struct Model {
    registry: registry::Sync,
    pub next_host: Option<String>,
    pub git_results: HashMap<String, Result<crate::git::Loaded, String>>,
    pub notices: Vec<crate::notifications::Notice>,
    pub(crate) toast: Option<String>,
    pub available_trees: HashMap<String, String>,
    pub listings_pending: usize,
    pub draft_tabs: HashMap<String, crate::drafts::DraftTabs>,
    pub client: Client,
    pub prefs: Prefs,
    pub online: bool,
    pub projectless_chats: bool,
    pub install_request: Option<helmr_client::InstallRequest>,
    pub installing: bool,
    pub connection_error: Option<String>,
    pub error: String,
    pub summaries: HashMap<String, Summary>,
    pub tab_order: HashMap<String, TabOrder>,
    pub expanded_history: HashSet<String>,
    pub native: crate::chat::resume::Picker,
    pub timelines: HashMap<String, Timeline>,
    pub bots: Vec<crate::bot::Preset>,
    pub bots_enabled: bool,
    pub(crate) work: crate::bot::work::Store,
    pub saving_bot: bool,
    pub bot_error: String,
    pub home_drafts: HashMap<String, String>,
    pub bot_pick: Option<crate::bot::Intent>,
    pub(crate) delegates: HashMap<String, Delegation>,
    dispatches: HashMap<String, delegation::Dispatch>,
    task_views: HashSet<String>,
    pub options: HashMap<String, helmr_protocol::TurnOptions>,
    pub(crate) pending_changes: HashMap<String, crate::models::SelectionChange>,
    pub choices: HashMap<String, crate::bot::Preset>,
    pub capabilities: HashMap<String, helmr_protocol::Capabilities>,
    pub live_models: HashSet<String>,
    pub catalogs: HashMap<String, HashMap<String, crate::models::Catalog>>,
    pub completions: crate::chat::completion::Cache,
    pub providers: Vec<String>,
    pub agents: crate::settings::agents::Detection,
    pub drafts: HashMap<String, String>,
    pub(crate) quotes: HashMap<String, (QuoteSource, String)>,
    pub skill_aliases: HashMap<String, crate::chat::completion::SkillAliases>,
    pub files: HashMap<String, Vec<String>>,
    pub(crate) queue_drafts: HashSet<String>,
    queued_uploads: HashMap<String, (String, Vec<String>)>,
    pub answers: crate::chat::questions::Answers,
    pub focus: bool,
    pub pending: HashSet<String>,
    pub expanded: HashSet<String>,
    uncertain: HashMap<String, (String, SendSource)>,
}

impl Model {
    pub fn new(client: Client, prefs: Prefs) -> Self {
        Self {
            registry: Default::default(),
            next_host: None,
            git_results: HashMap::new(),
            notices: Vec::new(),
            toast: None,
            available_trees: HashMap::new(),
            listings_pending: 0,
            draft_tabs: HashMap::new(),
            client,
            prefs,
            online: false,
            projectless_chats: false,
            install_request: None,
            installing: false,
            connection_error: None,
            error: String::new(),
            summaries: HashMap::new(),
            tab_order: HashMap::new(),
            expanded_history: HashSet::new(),
            native: Default::default(),
            timelines: HashMap::new(),
            bots: Vec::new(),
            bots_enabled: false,
            work: Default::default(),
            saving_bot: false,
            bot_error: String::new(),
            home_drafts: HashMap::new(),
            bot_pick: None,
            delegates: HashMap::new(),
            dispatches: HashMap::new(),
            task_views: HashSet::new(),
            choices: HashMap::new(),
            options: HashMap::new(),
            pending_changes: HashMap::new(),
            capabilities: HashMap::new(),
            live_models: HashSet::new(),
            catalogs: HashMap::new(),
            completions: Default::default(),
            providers: Vec::new(),
            agents: Default::default(),
            drafts: HashMap::new(),
            quotes: HashMap::new(),
            skill_aliases: HashMap::new(),
            files: HashMap::new(),
            queue_drafts: HashSet::new(),
            queued_uploads: HashMap::new(),
            answers: Default::default(),
            focus: true,
            pending: HashSet::new(),
            expanded: HashSet::new(),
            uncertain: HashMap::new(),
        }
    }
    pub fn submit(&mut self, cmd: Cmd) -> bool {
        let upload = !self.prefs.host.is_empty()
            && matches!(&cmd,Cmd::Send{attachments,..} if !attachments.is_empty());
        self.send_command(cmd, upload)
    }

    fn send_command(&mut self, cmd: Cmd, upload: bool) -> bool {
        if self.online
            && (if upload {
                self.client.send_with_upload(cmd)
            } else {
                self.client.send(cmd)
            })
        {
            true
        } else {
            self.error = tr!("submit-failed").into();
            false
        }
    }
    fn list_agents(&mut self, status: Status, cursor: Option<String>) {
        self.submit(Cmd::List {
            watch: true,
            cursor,
            status: Some(status),
            cwd: None,
            limit: Some(100),
        });
    }

    pub fn select(&mut self, key: String) {
        if self.pending.contains("") {
            return;
        }
        self.work.visible = false;
        if self.prefs.settings.view == crate::workspace::View::Bots {
            self.work.welcome_closed = true;
        }
        self.error.clear();
        self.watch_tasks(HashSet::new());
        if self.online && !self.prefs.selected.is_empty() {
            self.submit(Cmd::Unsubscribe {
                session: self.prefs.selected.clone(),
            });
        }
        self.prefs.selected = key;
        self.remember_selection();
        self.ensure_draft();
        self.prefs.save();
        self.focus = true;
        self.subscribe(false);
    }

    fn remember_selection(&mut self) {
        if let Some(s) = self.summaries.get(&self.prefs.selected) {
            if s.chat {
                self.prefs.in_chat = true;
                self.prefs.folder.clone_from(&s.cwd);
            } else {
                self.remember_folder(s.cwd.clone());
            }
        } else if self.prefs.in_chat && self.prefs.selected.is_empty() {
            self.prefs.folder.clear();
        }
        if self.prefs.can_compose() {
            let group = self.prefs.tab_group().to_owned();
            self.prefs
                .workspace
                .last
                .insert(group, self.prefs.selected.clone());
            use crate::workspace::View;
            match (self.prefs.settings.view, self.prefs.in_chat) {
                (View::Spaces, true) => self.prefs.settings.view = View::Chats,
                (View::Chats, false) => self.prefs.settings.view = View::Spaces,
                _ => {}
            }
        }
    }

    fn subscribe(&mut self, reset: bool) {
        self.subscribe_to(self.prefs.selected.clone(), reset);
    }
    fn subscribe_to(&mut self, session: String, reset: bool) {
        if session.is_empty() || !self.online {
            return;
        }
        let t = self.timelines.entry(session.clone()).or_default();
        let command = t.subscribe(session, reset);
        self.submit(command);
    }

    pub fn history(&mut self) {
        let session = self.prefs.selected.clone();
        if let Some(t) = self.timelines.get_mut(&session)
            && !t.loading
            && let Some(before) = t.before
        {
            t.loading = true;
            if !self.submit(Cmd::History {
                session: session.clone(),
                before,
                limit: 32,
            }) {
                self.timelines.get_mut(&session).unwrap().loading = false;
            }
        }
    }

    fn outgoing_text(&self, key: &str, draft: &str, provider: &str) -> String {
        let mut text = self.skill_aliases.get(key).map_or_else(
            || draft.to_owned(),
            |aliases| aliases.expand(draft, provider),
        );
        if let Some((_, quote)) = self.quotes.get(key) {
            if !text.trim().is_empty() {
                text.push_str("\n\n");
            }
            text.push_str("> ");
            text.push_str(&quote.replace('\n', "\n> "));
        }
        text
    }

    pub fn send(&mut self, mode: SendMode) {
        if self.delegates.contains_key(&self.prefs.selected) {
            self.delegate();
            return;
        }
        let follow_up = mode != SendMode::Start;
        if !follow_up
            && self
                .composer_model()
                .is_some_and(|m| m.controls.needs_probe)
        {
            self.error = tr!("agent-config-loading").into();
            return;
        }
        let key = self.prefs.selected.clone();
        let text = self
            .drafts
            .get(self.compose_key())
            .cloned()
            .unwrap_or_default();
        let file_key = self.file_key();
        let attachments = self.files.get(&file_key).cloned().unwrap_or_default();
        if follow_up && key.is_empty()
            || (text.trim().is_empty() && attachments.is_empty() && !self.quotes.contains_key(&key))
            || self.pending.contains(&key)
        {
            return;
        }
        let compact = self.is_codex() && text.trim() == "/compact";
        if compact
            && (!self.completions.codex_commands
                || key.is_empty()
                || follow_up
                || self.quotes.contains_key(&key)
                || !attachments.is_empty())
        {
            self.error = if !self.completions.codex_commands {
                tr!("compact-needs-core")
            } else {
                tr!("compact-idle-only")
            }
            .into();
            return;
        }
        if !attachments.is_empty() && !self.can_attach() {
            self.error = tr!("attachments-unsupported").into();
            return;
        }
        if text.len() > MAX_TEXT {
            self.error = tr!("message-too-long").into();
            return;
        }
        if key.is_empty() {
            if self.prefs.in_chat && !self.projectless_chats {
                self.error = tr!("chat-update-core").into();
                return;
            }
            if self
                .prefs
                .workspace
                .worktrees
                .contains_key(&self.prefs.folder)
                && !self.available_trees.contains_key(&self.prefs.folder)
            {
                self.error = tr!("worktree-not-ready").into();
                return;
            }
            if !self.prefs.in_chat
                && self.prefs.host.is_empty()
                && !std::path::Path::new(&self.prefs.folder).is_dir()
            {
                self.error = tr!("invalid-project-folder").into();
                return;
            }
            let Some(choice) = self.choice().cloned() else {
                self.error = tr!("select-a-model-first").into();
                return;
            };
            if let Err(reason) = crate::bot::check(&choice, self) {
                self.error = reason.into();
                return;
            }

            let configured = match self.draft_model(&choice) {
                Ok(model) => model,
                Err(reason) => {
                    self.error = reason.into();
                    return;
                }
            };
            let settings = self.composer_settings(configured);
            let configured = configured.filter(|_| choice.id.is_empty());
            let op_id = id();
            if self.submit(Cmd::Create {
                chat: self
                    .prefs
                    .in_chat
                    .then(|| helmr_protocol::ChatLocation::Daily {
                        root: self.prefs.chat_root.clone(),
                    }),
                op_id: op_id.clone(),
                provider: choice.provider,
                settings,
                cwd: self.prefs.tab_group().to_owned(),
                bot: (!choice.id.is_empty()).then(|| helmr_protocol::BotRef {
                    id: choice.id.clone(),
                    revision: choice.revision,
                    home: self.home_drafts.get(self.compose_key()) == Some(&choice.id),
                }),
                model: configured.map(|m| m.id.clone()),
                model_source: configured.map(|m| m.source.clone()),
                instructions: (choice.id.is_empty() && !choice.instructions.is_empty())
                    .then_some(choice.instructions),
            }) {
                self.pending.insert(key.clone());
                self.uncertain
                    .insert(op_id, (key, SendSource::Composer { text, compact }));
            }
        } else if let Some(s) = self.summaries.get(&key) {
            let outgoing = self.outgoing_text(&key, &text, &s.provider);
            self.send_message(
                key,
                mode,
                outgoing,
                attachments,
                SendSource::Composer { text, compact },
            );
        }
    }

    fn send_message(
        &mut self,
        key: String,
        mode: SendMode,
        text: String,
        attachments: Vec<String>,
        source: SendSource,
    ) {
        if text.len() > MAX_TEXT {
            self.error = tr!("message-too-long").into();
            return;
        }
        let s = &self.summaries[&key];
        let turn_id = if mode != SendMode::Start {
            if !matches!(s.status, Status::Working | Status::Blocked)
                || !self
                    .timelines
                    .get(&key)
                    .is_some_and(|t| t.synced && t.can_queue)
                || s.active_turn_id.is_none()
            {
                return;
            }
            s.active_turn_id.clone()
        } else {
            if s.status != Status::Idle {
                return;
            }
            None
        };
        let turn = if mode == SendMode::Start
            && matches!(source, SendSource::Composer { compact: false, .. })
        {
            self.options.get(&key).cloned().map(Box::new)
        } else {
            None
        };
        let op_id = id();
        if self.submit(Cmd::Send {
            session: key.clone(),
            turn,
            op_id: op_id.clone(),
            mode: match mode {
                SendMode::Start => "start",
                SendMode::Queue => "queue",
                SendMode::Steer => "steer",
            }
            .into(),
            turn_id,
            text,
            attachments,
        }) {
            self.pending.insert(key.clone());
            self.uncertain.insert(op_id, (key, source));
        }
    }

    // An answer is meant for the running task even when ordinary follow-ups default to queuing.
    pub(crate) fn inline_answer_mode(&self, session: &str) -> Option<SendMode> {
        let s = self.summaries.get(session)?;
        let view = self.timelines.get(session)?;
        if !self.online || s.open_elsewhere || !view.synced || self.pending.contains(session) {
            return None;
        }
        match s.status {
            Status::Idle => Some(SendMode::Start),
            Status::Working | Status::Blocked if view.can_queue && s.active_turn_id.is_some() => {
                if self.steer_turn(session).is_some() {
                    (!view.steering()).then_some(SendMode::Steer)
                } else {
                    (view.queue.len() < helmr_protocol::MAX_QUEUED).then_some(SendMode::Queue)
                }
            }
            _ => None,
        }
    }

    pub fn steer_turn(&self, session: &str) -> Option<&str> {
        let s = self.summaries.get(session)?;
        if s.status != Status::Working || !self.capabilities.get(&s.provider)?.steer {
            return None;
        }
        s.active_turn_id.as_deref()
    }

    pub fn steer_queued(&mut self, item_id: String) {
        let session = &self.prefs.selected;
        let Some(turn_id) = self.steer_turn(session) else {
            return;
        };
        if self.submit(Cmd::SteerQueued {
            session: session.clone(),
            op_id: id(),
            turn_id: turn_id.into(),
            item_id: item_id.clone(),
        }) {
            self.pending.insert(item_id);
        }
    }

    pub(crate) fn edit_queue_issue(&self, message: &QueuedMessage) -> Option<&'static str> {
        if self.has_content(&self.prefs.selected) {
            return Some(tr!("edit-queued-draft"));
        }
        if !self.prefs.host.is_empty()
            && !message.attachments.is_empty()
            && self
                .queued_uploads
                .get(&message.id)
                .is_none_or(|(owner, files)| {
                    *owner != self.prefs.selected || files.len() != message.attachments.len()
                })
        {
            return Some(tr!("edit-queued-remote"));
        }
        None
    }

    pub fn cancel_queued(&mut self, item_id: String) -> Option<String> {
        let op_id = id();
        if self.pending.contains(&item_id)
            || !self.submit(Cmd::CancelQueued {
                session: self.prefs.selected.clone(),
                op_id: op_id.clone(),
                item_id: item_id.clone(),
            })
        {
            return None;
        }
        self.pending.insert(item_id);
        Some(op_id)
    }

    pub fn edit_queued(&mut self, mut message: QueuedMessage) {
        let session = self.prefs.selected.clone();
        if self.pending.contains(&session) || self.edit_queue_issue(&message).is_some() {
            return;
        }
        let Some(op_id) = self.cancel_queued(message.id.clone()) else {
            return;
        };
        // A remote queue contains host paths. Only restore files selected on this device.
        if !self.prefs.host.is_empty() && !message.attachments.is_empty() {
            let (_, files) = &self.queued_uploads[&message.id];
            message.attachments.clone_from(files);
        }
        self.pending.insert(session.clone());
        self.queue_drafts.insert(session.clone());
        self.uncertain
            .insert(op_id, (session, SendSource::QueueEdit(message)));
    }

    fn finish_withdrawal(&mut self, session: &str, item_id: &str, ok: bool) {
        self.pending.remove(item_id);
        if !ok {
            return;
        }
        // Older hosts emitted an unsent notice before acknowledging a withdrawal.
        if let Some(t) = self.timelines.get_mut(session) {
            t.items
                .retain(|i| i.id != item_id || i.meta["unsent"] != true);
        }
        if let Some(sources) = self.prefs.quote_sources.get_mut(session)
            && sources.remove(item_id).is_some()
        {
            self.prefs.save();
        }
    }

    pub fn interrupt(&mut self) {
        self.interrupt_session(self.prefs.selected.clone());
    }
    pub(crate) fn interrupt_session(&mut self, session: String) {
        if let Some(turn_id) = self
            .summaries
            .get(&session)
            .and_then(|s| s.active_turn_id.clone())
        {
            self.submit(Cmd::Interrupt {
                session,
                turn_id,
                op_id: id(),
            });
        }
    }
    pub fn resume(&mut self) {
        let session = self.prefs.selected.clone();
        if self.submit(Cmd::Resume {
            session: session.clone(),
            op_id: id(),
        }) {
            self.pending.insert(session);
        }
    }

    pub fn fork_thread(&mut self) {
        let source = self.prefs.selected.clone();
        if self.submit(Cmd::ForkThread {
            source: source.clone(),
            op_id: id(),
        }) {
            self.pending.insert(source);
        }
    }

    pub fn answer(&mut self, item: &Item, decision: &str) {
        let session = item.session.clone();
        // Codex message questions have no pending RPC to answer.
        if item.kind == Kind::Assistant {
            if let Some(mode) = self.inline_answer_mode(&session)
                && let Some(text) = self.answers.reply(item)
            {
                self.send_message(
                    session,
                    mode,
                    text,
                    vec![],
                    SendSource::InlineAnswer(item.id.clone()),
                );
            }
            return;
        }
        let Some(turn_id) = item.turn_id.clone() else {
            return;
        };
        let action_id = item.id.clone();
        if self.pending.contains(&action_id) {
            return;
        }
        let cmd = if item.kind == Kind::Approval {
            Cmd::Approve {
                session,
                turn_id,
                action_id: action_id.clone(),
                op_id: id(),
                decision: decision.into(),
            }
        } else {
            let Some(answers) = self.answers.payload(item) else {
                return;
            };
            if answers.to_string().len() > MAX_TEXT {
                self.error = tr!("message-too-long").into();
                return;
            }
            Cmd::Answer {
                session,
                turn_id,
                action_id: action_id.clone(),
                op_id: id(),
                answers,
            }
        };
        if self.submit(cmd) {
            self.pending.insert(action_id);
        }
    }

    pub fn close_agent(&mut self, session: &str) -> bool {
        if !self.online || self.pending.contains(session) || !self.summaries.contains_key(session) {
            return false;
        }
        if self.submit(Cmd::Close {
            session: session.to_owned(),
            op_id: id(),
        }) {
            self.pending.insert(session.to_owned());
            return true;
        }
        false
    }

    // Core can publish the closed summary before it replies to the sender.
    fn agent_closed(&mut self, session: &str) {
        self.answers.clear(session, None);
        self.pending_changes.remove(session);
        let had_changes = self.prefs.model_changes.remove(session).is_some();
        let had_quotes = self.prefs.quote_sources.remove(session).is_some();
        self.pending.remove(session);
        self.delegates.remove(session);
        self.quotes.remove(session);
        self.task_views.remove(session);
        let before = self.prefs.task_links.len();
        let running = self.prefs.running_bots.remove(session).is_some();
        let deliveries = self.prefs.deliveries.len();
        self.prefs.deliveries.retain(|_, d| {
            d.task != session && d.link.as_ref().is_none_or(|link| link.source != session)
        });
        self.prefs
            .task_links
            .retain(|id, link| id != session && link.source != session);
        let active = self.prefs.selected == session;
        let next = active.then(|| self.tab_after_close(session)).flatten();
        if self.summaries.remove(session).is_none() && !active {
            if had_changes
                || had_quotes
                || running
                || deliveries != self.prefs.deliveries.len()
                || before != self.prefs.task_links.len()
            {
                self.prefs.save();
            }
            return;
        }
        self.tab_order.remove(session);
        self.notices
            .retain(|n| n.session.as_deref() != Some(session));
        self.timelines.remove(session);
        self.queued_uploads.retain(|_, (owner, _)| owner != session);
        self.queue_drafts.remove(session);
        self.options.remove(session);
        self.choices.remove(session);
        self.drafts.remove(session);
        self.files.remove(session);
        self.skill_aliases.remove(session);
        self.prefs.workspace.pinned.remove(session);
        self.prefs.workspace.last.retain(|_, id| id != session);
        self.prefs.read.remove(session);
        self.prefs.bot_names.remove(session);
        self.prefs.chat_titles.remove(session);
        if active {
            self.select_after_close(next);
        } else {
            self.prefs.save();
        }
    }

    fn notify_session(&mut self, s: &Summary, title: &'static str) {
        let machine = if self.prefs.host.is_empty() {
            tr!("this-computer")
        } else {
            &self.prefs.host
        };
        let project = self.prefs.workspace.agent_label(&s.cwd);
        let body = match s.bot_name.as_deref() {
            Some(name) => format!("{name} · {machine} · {project}"),
            None => format!("{machine} · {project}"),
        };
        self.notices.push(crate::notifications::Notice {
            session: Some(s.id.clone()),
            title,
            body,
        });
    }

    fn summary(&mut self, mut s: Summary) {
        if self.summaries.get(&s.id).is_none_or(|old| old.seq <= s.seq) {
            if s.status == Status::Closed {
                self.agent_closed(&s.id);
                return;
            }
            if self
                .capabilities
                .get(&s.provider)
                .is_some_and(|c| c.permission_change)
                && let Some(staged) = self.options.get_mut(&s.id)
            {
                staged.settings.permission_mode = s.settings.permission_mode.clone();
            }
            if s.chat
                && let Some(title) = self.prefs.chat_titles.get(&s.id)
            {
                s.title = Some(title.clone());
            }
            let mut changed = !s.chat && self.prefs.workspace.ensure(&s.cwd);
            if s.bot_id.is_some() {
                // A list or snapshot can arrive before session.changed, including after a restart.
                if s.active_turn_id.is_some()
                    && matches!(s.status, Status::Working | Status::Blocked)
                {
                    self.prefs
                        .running_bots
                        .entry(s.id.clone())
                        .or_insert_with(|| {
                            changed = true;
                            s.seq
                        });
                } else if matches!(s.status, Status::Idle | Status::Failed)
                    && self
                        .prefs
                        .running_bots
                        .get(&s.id)
                        .is_none_or(|&seq| s.seq > seq)
                {
                    let observed = self.prefs.running_bots.remove(&s.id);
                    changed |= observed.is_some();
                    let previous =
                        observed.or_else(|| self.summaries.get(&s.id).map(|old| old.seq));
                    if s.status == Status::Idle
                        && self.prefs.settings.notify_done
                        && !self.work.filters_completion(&s.id)
                        && let (Some(seq), Some(prev)) = (s.last_completed_seq, previous)
                        && seq > prev
                        && seq > self.prefs.read.get(&s.id).copied().unwrap_or(0)
                    {
                        self.notify_session(&s, tr!("task-completed"));
                    }
                }
            }
            // Core may have repaired a chat previously cached as a project.
            let restored = s.chat && !self.prefs.in_chat && s.id == self.prefs.selected;
            self.tab_order.entry(s.id.clone()).or_insert_with(|| {
                if self.listings_pending > 0 {
                    TabOrder::History(s.updated_at)
                } else {
                    TabOrder::Opened(std::time::Instant::now())
                }
            });
            self.summaries.insert(s.id.clone(), s);
            if restored {
                self.remember_selection();
            }
            if changed || restored {
                self.prefs.save();
            }
        }
    }

    pub fn poll(&mut self) {
        for _ in 0..256 {
            let Ok(update) = self.client.inbox.try_recv() else {
                break;
            };
            match update {
                Update::InstallRequired(request) => {
                    self.install_request = Some(request);
                    self.installing = false;
                    self.online = false;
                    self.connection_error = None;
                    self.error.clear();
                }
                Update::Connected => {
                    self.work.reconnect();
                    self.agents = Default::default();
                    self.install_request = None;
                    self.installing = false;
                    self.online = true;
                    self.connection_error = None;
                    self.error.clear();
                    self.watch_workspace();
                    self.submit(Cmd::Providers {});
                    self.submit(Cmd::Bots {});
                    self.summaries.retain(|id, _| *id == self.prefs.selected);
                    self.listings_pending = 0;
                    for status in [
                        Status::Blocked,
                        Status::Working,
                        Status::Failed,
                        Status::Idle,
                    ] {
                        self.listings_pending += 1;
                        self.list_agents(status, None);
                    }
                    self.subscribe(false);
                    let receipts = self
                        .dispatches
                        .keys()
                        .chain(self.prefs.deliveries.keys())
                        .cloned()
                        .collect::<HashSet<_>>();
                    for op_id in receipts {
                        self.submit(Cmd::Operation { op_id });
                    }
                    for op_id in self.uncertain.keys().cloned().collect::<Vec<_>>() {
                        self.submit(Cmd::Operation { op_id });
                    }
                }
                Update::Offline(message) => {
                    self.work.busy = false;
                    self.agents = Default::default();
                    self.install_request = None;
                    self.installing = false;
                    self.online = false;
                    self.connection_error = Some(message.clone());
                    self.catalogs.clear();
                    self.live_models.clear();
                    self.completions = Default::default();
                    self.native = Default::default();
                    if self.saving_bot {
                        self.saving_bot = false;
                        self.bot_error = tr!("connection-lost-saving").into();
                    }
                    self.error = message;
                    self.pending.clear();
                    self.task_views.clear();
                    for dispatch in self.dispatches.values() {
                        self.pending.insert(dispatch.owner.clone());
                        self.pending.extend(dispatch.task.clone());
                    }
                    for (key, source) in self.uncertain.values() {
                        self.pending.insert(key.clone());
                        if let SendSource::QueueEdit(message) = source {
                            self.pending.insert(message.id.clone());
                        }
                    }
                    for t in self.timelines.values_mut() {
                        t.synced = false;
                        t.loading = false;
                    }
                }
                Update::Reply(cmd, r) => {
                    let cmd = *cmd;
                    if let Cmd::Close { session, .. } = cmd {
                        if r.ok || r.error.as_ref().is_some_and(|e| e.code == "closed") {
                            self.agent_closed(&session);
                        } else {
                            self.pending.remove(&session);
                            self.toast = Some(format!(
                                "{} · {}",
                                crate::machines::name(&self.prefs.host),
                                tr!("close-agent-failed")
                            ));
                        }
                        continue;
                    }
                    if matches!(cmd, Cmd::WorkspaceGet { .. } | Cmd::WorkspaceSave { .. }) {
                        self.workspace_reply(cmd, r);
                        continue;
                    }
                    let v = r.result.unwrap_or_default();
                    if matches!(cmd, Cmd::InspectProviders {} | Cmd::SetProviderPath { .. }) {
                        self.agent_reply(cmd, v, r.error);
                        continue;
                    }
                    if let Cmd::Threads { ticket, .. } = cmd {
                        self.native.receive(ticket, v, r.error);
                        continue;
                    }
                    if let Cmd::OpenThread { op_id, .. } = cmd {
                        if self.native.opening.as_ref() != Some(&op_id) {
                            continue;
                        }
                        let Ok(info) = serde_json::from_value::<Session>(v) else {
                            self.native.opening = None;
                            self.toast = Some(
                                r.error
                                    .map(|e| e.message)
                                    .unwrap_or_else(|| tr!("resume-chat-failed").into()),
                            );
                            continue;
                        };
                        self.native = Default::default();
                        let key = info.summary.id.clone();
                        let seq = info.summary.seq;
                        self.summary(info.summary);
                        if !self.pending.contains("")
                            && let Some(s) = self.summaries.get(&key)
                        {
                            let resume = s.seq == seq
                                && s.status == Status::Failed
                                && !s.open_elsewhere
                                && info.capabilities.resume;
                            // Opening history explicitly navigates to the restored chat or bot.
                            if s.chat {
                                self.prefs.settings.view = crate::workspace::View::Chats;
                            } else if self.online
                                && self.bots_enabled
                                && self.prefs.settings.show_bots
                                && let Some(id) = &s.bot_id
                                && let Some(bot) = self.bots.iter().find(|bot| &bot.id == id)
                            {
                                self.prefs.workspace.collapsed_bot_groups.remove(&bot.group);
                                self.prefs.settings.view = crate::workspace::View::Bots;
                            }
                            self.select(key);
                            if resume {
                                self.resume();
                            }
                        }
                        continue;
                    }
                    if let Cmd::Complete { cwd, source } = cmd {
                        self.completions.receive(&cwd, &source, v, r.error);
                        continue;
                    }
                    if let Cmd::WorkDiff { task, index, .. } = cmd {
                        self.work.busy = false;
                        if let Some(e) = r.error {
                            self.work.error = e.message;
                        } else {
                            self.work.diff = Some((task, index, v));
                        }
                        continue;
                    }
                    if let Cmd::Work { action } = cmd {
                        let alerts = self.work.receive(*action, v, r.error);
                        if self.prefs.settings.notify_done {
                            for id in alerts {
                                if let Some(s) = self.summaries.get(&id).cloned()
                                    && s.last_completed_seq.is_some_and(|seq| {
                                        seq > self.prefs.read.get(&id).copied().unwrap_or(0)
                                    })
                                {
                                    self.notify_session(&s, tr!("work-inbox"));
                                }
                            }
                        }
                        continue;
                    }
                    if matches!(
                        cmd,
                        Cmd::Bots {}
                            | Cmd::BotEnable { .. }
                            | Cmd::BotSave { .. }
                            | Cmd::BotDelete { .. }
                    ) {
                        if !matches!(cmd, Cmd::Bots {}) {
                            self.saving_bot = false;
                        }
                        if let Some(e) = r.error {
                            self.bot_error = e.message;
                        } else if let Ok(list) = serde_json::from_value(v["bots"].clone()) {
                            self.bots = list;
                            self.bots_enabled = v["enabled"].as_bool().unwrap_or(true);
                            if v["work"] == true && !self.work.available {
                                self.work.available = true;
                                self.refresh_work();
                            }
                        }
                        continue;
                    }
                    if let Cmd::Models {
                        provider,
                        cwd,
                        model,
                        ..
                    } = cmd
                    {
                        if let Some(catalog) = self
                            .catalogs
                            .get_mut(&provider)
                            .and_then(|c| c.get_mut(cwd.as_deref().unwrap_or_default()))
                        {
                            let rows: Vec<helmr_protocol::ModelOption> =
                                serde_json::from_value(v["models"].clone()).unwrap_or_default();
                            if let Some(target) = model {
                                if catalog.probing.as_ref() == Some(&target) {
                                    catalog.probing = None;
                                    if let Some(row) =
                                        catalog.models.iter_mut().find(|m| m.id == target)
                                    {
                                        if let Some(updated) = rows.into_iter().find(|m| {
                                            m.id == target
                                                && m.source == row.source
                                                && !m.controls.needs_probe
                                        }) {
                                            row.controls = updated.controls;
                                        } else {
                                            row.controls.needs_probe = false;
                                            self.error =
                                                r.error.map(|e| e.message).unwrap_or_else(|| {
                                                    tr!("check-agent-config").into()
                                                });
                                        }
                                    }
                                }
                                continue;
                            }
                            catalog.loading = false;
                            catalog.models = rows;
                            catalog.error = r.error.map(|e| e.message).or_else(|| {
                                catalog
                                    .models
                                    .is_empty()
                                    .then(|| tr!("agent-no-models").into())
                            });
                        }
                        continue;
                    }
                    if let Cmd::Git { ticket, .. } = cmd {
                        let res = if let Some(e) = r.error {
                            Err(e.message)
                        } else {
                            serde_json::from_value(v).map_err(|e| e.to_string())
                        };
                        self.git_results.insert(ticket, res);
                        continue;
                    }
                    if let Some(e) = &r.error {
                        self.error = format!("{} · {}", e.message, e.code);
                    }
                    if let Cmd::Create { op_id, .. }
                    | Cmd::Send { op_id, .. }
                    | Cmd::Operation { op_id } = &cmd
                        && (self.dispatches.contains_key(op_id)
                            || self.prefs.deliveries.contains_key(op_id))
                    {
                        let recovered = matches!(cmd, Cmd::Operation { .. });
                        let accepted = r.ok && (!recovered || v["status"] == "accepted");
                        if r.ok && !accepted {
                            self.error = tr!("dispatch-unconfirmed").into();
                        }
                        if !recovered || r.ok {
                            self.finish_delivery(op_id, accepted);
                        }
                        if let Some(request) = self.dispatches.remove(op_id) {
                            self.dispatch_reply(
                                request,
                                accepted,
                                if recovered { v["result"].clone() } else { v },
                            );
                        }
                        continue;
                    }
                    match cmd {
                        Cmd::Providers {} => {
                            self.projectless_chats = v["projectless_chats"] == true;
                            self.agents.supported = Some(v["provider_settings"] == true);
                            self.completions.enabled = v["completions"] == true;
                            self.completions.codex_commands = v["codex_commands"] == true;
                            self.completions.native_history = v["native_history"] == true;
                            let mut prior = std::mem::take(&mut self.catalogs);
                            self.live_models = v["providers"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| p["available"] == true && p["live_models"] == true)
                                .filter_map(|p| p["id"].as_str().map(str::to_owned))
                                .collect();
                            self.catalogs = v["providers"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| {
                                    p["available"] == true && p["configured_models"] == true
                                })
                                .filter_map(|p| {
                                    let id = p["id"].as_str()?;
                                    Some((id.to_owned(), prior.remove(id).unwrap_or_default()))
                                })
                                .collect();
                            self.capabilities = v["providers"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| p["available"] == true)
                                .filter_map(|p| {
                                    Some((
                                        p["id"].as_str()?.to_owned(),
                                        serde_json::from_value(p["capabilities"].clone()).ok()?,
                                    ))
                                })
                                .collect();
                            self.providers = v["providers"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|p| p["available"] == true)
                                .filter_map(|p| p["id"].as_str().map(str::to_owned))
                                .collect();
                        }
                        Cmd::List {
                            status: Some(status),
                            cursor,
                            ..
                        } => {
                            for s in v["sessions"].as_array().into_iter().flatten() {
                                if let Ok(s) = serde_json::from_value(s.clone()) {
                                    self.summary(s);
                                }
                            }
                            if let Some(next) = v["cursor"].as_str()
                                && Some(next) != cursor.as_deref()
                            {
                                self.list_agents(status, Some(next.to_owned()));
                            } else if r.error.is_none()
                                && v["sessions"].is_array()
                                && v["cursor"].is_null()
                            {
                                self.listings_pending = self.listings_pending.saturating_sub(1);
                            }
                        }
                        Cmd::Resume { session, .. } => {
                            self.pending.remove(&session);
                            if let Ok(info) = serde_json::from_value::<Session>(v) {
                                self.summary(info.summary);
                            }
                        }
                        Cmd::ForkThread { source, .. } => {
                            self.pending.remove(&source);
                            if let Ok(info) = serde_json::from_value::<Session>(v) {
                                let key = info.summary.id.clone();
                                self.summary(info.summary);
                                if self.prefs.selected == source
                                    && self.summaries.contains_key(&key)
                                {
                                    self.select(key);
                                }
                            }
                        }
                        Cmd::Permission { session, mode, .. } => {
                            self.pending.remove(&session);
                            if let Ok(info) = serde_json::from_value::<Session>(v) {
                                let s = info.summary;
                                if s.bot_id.is_none() {
                                    self.prefs.remember_permission(&s.provider, mode);
                                }
                                self.summary(s);
                            }
                        }
                        Cmd::Create { op_id, .. } => {
                            self.uncertain.remove(&op_id);
                            self.pending.remove("");
                            if r.error
                                .as_ref()
                                .is_some_and(|e| e.code == "model_not_configured")
                                && let Some(agent) =
                                    self.choice().map(|choice| choice.provider.clone())
                            {
                                self.request_models(&agent, &self.prefs.folder.clone());
                            }
                            if let Ok(info) = serde_json::from_value::<Session>(v) {
                                let key = info.summary.id.clone();
                                self.bind_draft(&key);
                                self.summary(info.summary);
                                self.select(key);
                                self.send(SendMode::Start);
                            }
                        }
                        Cmd::Subscribe { session, .. } => {
                            if !r.ok {
                                if self.prefs.selected == session {
                                    self.select(String::new());
                                }
                                continue;
                            }
                            let t = self.timelines.entry(session).or_default();
                            t.subscribed(&v);
                        }
                        Cmd::History { session, .. } => {
                            let t = self.timelines.entry(session).or_default();
                            t.history(r.ok.then_some(v));
                        }
                        Cmd::Operation { ref op_id }
                        | Cmd::Send { ref op_id, .. }
                        | Cmd::CancelQueued { ref op_id, .. } => {
                            if let Some((key, source)) = self.uncertain.remove(op_id) {
                                self.pending.remove(&key);
                                let ok = r.ok && v["status"] != "not_found";
                                if let SendSource::QueueEdit(message) = &source {
                                    self.finish_withdrawal(&key, &message.id, ok);
                                    if !ok {
                                        self.queue_drafts.remove(&key);
                                    }
                                }
                                if key.is_empty() {
                                    if let Ok(info) =
                                        serde_json::from_value::<Session>(v["result"].clone())
                                    {
                                        let session = info.summary.id.clone();
                                        self.bind_draft(&session);
                                        self.summary(info.summary);
                                        self.select(session);
                                        self.error = tr!("chat-restored").into();
                                    }
                                } else if ok {
                                    let receipt = v.get("result").unwrap_or(&v);
                                    let (text, compact) = match source {
                                        SendSource::InlineAnswer(id) => {
                                            self.answers.submitted(
                                                &key,
                                                id,
                                                receipt,
                                                self.timelines.get(&key),
                                            );
                                            continue;
                                        }
                                        SendSource::Composer { text, compact } => (text, compact),
                                        SendSource::QueueEdit(message) => {
                                            if self.queue_drafts.contains(&key) {
                                                self.skill_aliases.remove(&key);
                                                self.drafts.insert(key.clone(), message.text);
                                                self.files.insert(key.clone(), message.attachments);
                                                if self.prefs.selected == key {
                                                    self.focus = true;
                                                }
                                            }
                                            continue;
                                        }
                                    };
                                    let started = !compact
                                        && receipt["queued"] != true
                                        && receipt["steering"] != true;
                                    if started {
                                        self.options.remove(&key);
                                    }
                                    self.queue_drafts.remove(&key);
                                    let files = self.files.remove(&key);
                                    let quote = self.quotes.remove(&key);
                                    if let Some(id) = receipt["item_id"].as_str() {
                                        if receipt["queued"] == true
                                            && !self.prefs.host.is_empty()
                                            && let Some(files) = files.filter(|f| !f.is_empty())
                                        {
                                            self.queued_uploads
                                                .insert(id.to_owned(), (key.clone(), files));
                                        }
                                        let mut changed = false;
                                        if started
                                            && let Some(change) = self.pending_changes.remove(&key)
                                        {
                                            self.prefs
                                                .model_changes
                                                .entry(key.clone())
                                                .or_default()
                                                .insert(id.to_owned(), change);
                                            changed = true;
                                        }
                                        if let Some((source, _)) = quote {
                                            self.prefs
                                                .quote_sources
                                                .entry(key.clone())
                                                .or_default()
                                                .insert(id.to_owned(), source);
                                            changed = true;
                                        }
                                        if changed {
                                            self.prefs.save();
                                        }
                                    }
                                    if self.drafts.get(&key) == Some(&text) {
                                        self.drafts.remove(&key);
                                        self.skill_aliases.remove(&key);
                                    }
                                }
                            } else if let Cmd::CancelQueued {
                                session, item_id, ..
                            } = cmd
                            {
                                self.finish_withdrawal(&session, &item_id, r.ok);
                            }
                        }
                        Cmd::SteerQueued { item_id, .. } => {
                            self.pending.remove(&item_id);
                        }
                        Cmd::Approve {
                            session, action_id, ..
                        }
                        | Cmd::Answer {
                            session, action_id, ..
                        } => {
                            self.pending.remove(&action_id);
                            if r.ok {
                                self.answers.clear(&session, Some(&action_id));
                            }
                        }
                        _ => {}
                    }
                }
                Update::Event(name, d) => match name.as_str() {
                    "workspace.changed" => self.receive_workspace(d, false),
                    "work.changed" => self.refresh_work(),
                    "bot.changed" => {
                        self.submit(Cmd::Bots {});
                    }
                    "session.changed" => {
                        if let Ok(s) = serde_json::from_value::<Summary>(d["summary"].clone()) {
                            let settings = &self.prefs.settings;
                            if self.listings_pending == 0
                                && let Some(old) = self.summaries.get(&s.id)
                                && s.seq > old.seq
                                && (s.status != old.status || s.pending_count > old.pending_count)
                            {
                                let reason = match s.status {
                                    Status::Blocked if settings.notify_blocked => {
                                        Some(tr!("approval-or-answer-needed"))
                                    }
                                    Status::Working
                                        if settings.notify_blocked
                                            && s.pending_count > old.pending_count =>
                                    {
                                        Some(tr!("agent-question"))
                                    }
                                    Status::Failed
                                        if settings.notify_failed && !s.open_elsewhere =>
                                    {
                                        Some(tr!("bot-task-failed"))
                                    }
                                    Status::Idle
                                        if settings.notify_failed && d["turn_failed"] == true =>
                                    {
                                        Some(tr!("bot-task-failed"))
                                    }
                                    Status::Idle
                                        if s.bot_id.is_none()
                                            && settings.notify_done
                                            && s.last_completed_seq != old.last_completed_seq =>
                                    {
                                        Some(tr!("task-completed"))
                                    }
                                    _ => None,
                                };
                                if let Some(reason) = reason {
                                    self.notify_session(&s, reason);
                                }
                            }
                            self.summary(s);
                        }
                    }
                    "session.snapshot" => {
                        if let Ok(snap) = serde_json::from_value::<Snapshot>(d) {
                            let (key, summary, timeline) = Timeline::snapshot(snap);
                            self.answers.sync(&key, &timeline);
                            self.summary(summary);
                            if self.summaries.contains_key(&key) {
                                self.queued_uploads.retain(|id, (owner, _)| {
                                    *owner != key || timeline.queue.iter().any(|q| q.id == *id)
                                });
                                self.timelines.insert(key, timeline);
                            }
                        }
                    }
                    _ => {
                        let Some(key) = d["session"].as_str() else {
                            continue;
                        };
                        if let Some(t) = self.timelines.get_mut(key) {
                            let rejected = name == "queue.steering"
                                && d["attempt"].is_null()
                                && t.synced
                                && d["seq"].as_u64() == Some(t.seq + 1);
                            if t.apply(&name, &d).is_none()
                                && (key == self.prefs.selected || self.task_views.contains(key))
                            {
                                self.subscribe_to(key.to_owned(), true);
                            } else if name == "queue.removed"
                                && let Some(id) = d["item_id"].as_str()
                            {
                                self.queued_uploads.remove(id);
                            } else if name == "item.patch" || name == "item.upsert" {
                                self.answers.settle(key, t);
                                let item = if name == "item.patch" {
                                    &d["patch"]
                                } else {
                                    &d["item"]
                                };
                                if item["state"] != "pending"
                                    && item["kind"] != "assistant"
                                    && let Some(id) =
                                        d["item_id"].as_str().or_else(|| item["id"].as_str())
                                {
                                    self.answers.clear(key, Some(id));
                                }
                            } else if rejected && key == self.prefs.selected {
                                self.toast = Some(tr!("queued-steer-rejected").into());
                            }
                        }
                    }
                },
            }
        }
        self.flush_workspace();
    }
}

#[test]
fn onboarding_follows_the_local_desktop_profile() {
    use crate::welcome::Step;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let file = home.join("desktop.json");
    let mut prefs = Prefs::read_desktop(home, "");
    assert_eq!(prefs.onboarding, Some(Step::Agents));
    assert_eq!(Prefs::read_desktop(home, "dev@server").onboarding, None);

    prefs.onboarding = Some(Step::Project);
    std::fs::write(&file, serde_json::to_vec(&prefs).unwrap()).unwrap();
    assert_eq!(
        Prefs::read_desktop(home, "").onboarding,
        Some(Step::Project)
    );

    prefs.onboarding = None;
    std::fs::write(&file, serde_json::to_vec(&prefs).unwrap()).unwrap();
    assert_eq!(Prefs::read_desktop(home, "").onboarding, None);
    std::fs::write(file, r#"{"workspace":{"spaces":[]}}"#).unwrap();
    assert_eq!(Prefs::read_desktop(home, "").onboarding, None);
}
