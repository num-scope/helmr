use super::*;
use crate::bot::Preset;

// Only IDs live in the host's desktop file. Messages stay in Core's own journal.
#[derive(Serialize, Deserialize)]
pub(crate) struct TaskLink {
    pub source: String,
    pub after: Option<String>,
}

pub(crate) struct Delegation {
    pub bot: Preset,
    pub quote: Option<(String, String)>,
}

impl Delegation {
    pub fn cwd<'a>(&'a self, current: &'a str) -> &'a str {
        if self.bot.folder.is_empty() {
            current
        } else {
            &self.bot.folder
        }
    }
}

pub(super) struct Dispatch {
    pub link: TaskLink,
    pub task: Option<String>,
    draft: String,
    text: String,
    files: Vec<String>,
}

impl Model {
    pub(crate) fn delegate_target(&self) -> Option<&Delegation> {
        self.delegates.get(&self.prefs.selected)
    }

    pub(crate) fn delegation_issue(&self, target: &Delegation) -> Option<&'static str> {
        let cwd = target.cwd(&self.prefs.folder);
        if !self.prefs.settings.show_bots {
            return Some(tr!("bots-are-hidden"));
        }
        if self.prefs.workspace.worktrees.contains_key(cwd)
            && !self.available_trees.contains_key(cwd)
        {
            return Some(tr!("worktree-not-ready"));
        }
        if self.prefs.host.is_empty() && !std::path::Path::new(cwd).is_dir() {
            return Some(tr!("bot-folder-unavailable"));
        }
        crate::bot::check(&target.bot, self)
            .err()
            .or_else(|| self.draft_model_in(&target.bot, cwd).err())
    }

    pub(super) fn delegate(&mut self) {
        let source = self.prefs.selected.clone();
        let Some(target) = self.delegate_target() else {
            return;
        };
        if self.pending.contains(&source) || !self.online || !self.summaries.contains_key(&source) {
            return;
        }
        if let Some(reason) = self.delegation_issue(target) {
            self.error = reason.into();
            return;
        }
        let draft = self.drafts.get(&source).cloned().unwrap_or_default();
        let files = self.files.get(&source).cloned().unwrap_or_default();
        if !files.is_empty() && !self.can_attach() {
            self.error = tr!("attachments-unsupported").into();
            return;
        }
        let bot = &target.bot;
        let mut text = self.skill_aliases.get(&source).map_or_else(
            || draft.clone(),
            |aliases| aliases.expand(&draft, &bot.provider),
        );
        if let Some((_, quote)) = &target.quote {
            if !text.trim().is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&format!(
                "{}\n> {}",
                tr!("dispatch-quote"),
                quote.replace('\n', "\n> ")
            ));
        }
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        if text.len() > MAX_TEXT {
            self.error = tr!("message-too-long").into();
            return;
        }
        let after = target.quote.as_ref().map(|(id, _)| id.clone()).or_else(|| {
            self.timelines
                .get(&source)?
                .items
                .iter()
                .rev()
                .find(|item| matches!(item.kind, Kind::User | Kind::Assistant))
                .map(|item| item.id.clone())
        });
        let op_id = id();
        if self.submit(Cmd::Create {
            op_id: op_id.clone(),
            provider: bot.provider.clone(),
            cwd: target.cwd(&self.prefs.folder).into(),
            model: None,
            model_source: None,
            settings: None,
            instructions: None,
            bot: Some(helmr_protocol::BotRef {
                id: bot.id.clone(),
                revision: bot.revision,
                home: false,
            }),
        }) {
            self.pending.insert(source.clone());
            self.dispatches.insert(
                op_id,
                Dispatch {
                    link: TaskLink { source, after },
                    task: None,
                    draft,
                    text,
                    files,
                },
            );
        }
    }

    // Both acknowledgements are correlated by operation, never by the currently open tab.
    pub(super) fn dispatch_reply(
        &mut self,
        mut request: Dispatch,
        accepted: bool,
        result: serde_json::Value,
    ) {
        let source = &request.link.source;
        self.pending.remove(source);
        if let Some(task) = request.task {
            self.pending.remove(&task);
            if accepted && self.delegates.remove(source).is_some() {
                if self.drafts.get(source) == Some(&request.draft) {
                    self.drafts.remove(source);
                    self.skill_aliases.remove(source);
                }
                if self.files.get(source) == Some(&request.files) {
                    self.files.remove(source);
                }
                self.prefs.task_links.insert(task, request.link);
                self.prefs.save();
            }
            return;
        }
        if !accepted || !self.delegates.contains_key(source) {
            return;
        }
        let Ok(info) = serde_json::from_value::<Session>(result) else {
            self.error = tr!("dispatch-unconfirmed").into();
            return;
        };
        let task = info.summary.id.clone();
        if info.summary.bot_home
            || info.summary.bot_id.as_ref() != Some(&self.delegates[source].bot.id)
            || info.summary.status != Status::Idle
            || task == *source
        {
            self.error = tr!("dispatch-unconfirmed").into();
            return;
        }
        self.summary(info.summary);
        let op_id = id();
        if self.submit(Cmd::Send {
            session: task.clone(),
            op_id: op_id.clone(),
            turn: None,
            mode: "start".into(),
            text: std::mem::take(&mut request.text),
            attachments: request.files.clone(),
            turn_id: None,
        }) {
            self.pending.insert(source.clone());
            self.pending.insert(task.clone());
            request.task = Some(task);
            self.dispatches.insert(op_id, request);
        }
    }

    // session.changed covers progress. Fetch missing approval or result data for visible cards only.
    pub(crate) fn watch_tasks(&mut self, visible: HashSet<String>) {
        if !self.online || self.task_views == visible {
            return;
        }
        let previous = std::mem::replace(&mut self.task_views, visible);
        for session in previous
            .difference(&self.task_views)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.submit(Cmd::Unsubscribe { session });
        }
        for session in self
            .task_views
            .difference(&previous)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.subscribe_to(session, false);
        }
    }
}
