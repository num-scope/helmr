use super::*;
use crate::bot::Preset;

// Only IDs live in the host's desktop file. Messages stay in Core's own journal.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct TaskLink {
    pub source: String,
    pub after: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Delivery {
    pub task: String,
    pub link: Option<TaskLink>,
}

pub(crate) struct Delegation {
    pub bot: Preset,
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
    pub owner: String,
    pub task: Option<String>,
    bot_id: String,
    origin: Origin,
    text: String,
    files: Vec<String>,
}

enum Origin {
    Composer {
        draft: String,
        after: Option<String>,
    },
    Retry,
}

pub(crate) fn failed_request<'a>(task: &Summary, view: &'a Timeline) -> Option<&'a Item> {
    if task.bot_id.is_none()
        || !matches!(task.status, Status::Idle | Status::Failed)
        || !view.synced
        || view.seq < task.seq
        || view.interrupted
    {
        return None;
    }
    let failure = view
        .items
        .iter()
        .rev()
        .find(|item| matches!(item.kind, Kind::User | Kind::Error | Kind::Assistant))?;
    if failure.state != helmr_protocol::State::Failed {
        return None;
    }
    let turn = failure.turn_id.as_ref()?;
    view.items.iter().rev().find(|item| {
        item.kind == Kind::User
            && item.turn_id.as_ref() == Some(turn)
            && item.state == helmr_protocol::State::Done
            && item.meta["steer"] != true
            && item.meta["unsent"] != true
    })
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
        let text = self.outgoing_text(&source, &draft, &bot.provider);
        if text.trim().is_empty() && files.is_empty() {
            return;
        }
        if text.len() > MAX_TEXT {
            self.error = tr!("message-too-long").into();
            return;
        }
        let after = self
            .quotes
            .get(&source)
            .map(|(source, _)| source.item.clone())
            .or_else(|| {
                self.timelines
                    .get(&source)?
                    .items
                    .iter()
                    .rev()
                    .find(|item| matches!(item.kind, Kind::User | Kind::Assistant))
                    .map(|item| item.id.clone())
            });
        let cwd = target.cwd(&self.prefs.folder).to_owned();
        self.create_task(
            bot.provider.clone(),
            bot.revision,
            cwd,
            Dispatch {
                owner: source,
                task: None,
                bot_id: bot.id.clone(),
                origin: Origin::Composer { draft, after },
                text,
                files,
            },
        );
    }

    pub(crate) fn retry_task(&mut self, task: String) {
        if !self.online || self.pending.contains(&task) {
            return;
        }
        let Some(summary) = self.summaries.get(&task) else {
            return;
        };
        let Some(item) = self
            .timelines
            .get(&task)
            .and_then(|v| failed_request(summary, v))
        else {
            return;
        };
        let Some(bot) = self
            .bots
            .iter()
            .find(|b| Some(&b.id) == summary.bot_id.as_ref())
        else {
            self.error = tr!("saved-bot-missing").into();
            return;
        };
        if !self.prefs.settings.show_bots || bot.paused {
            self.error = if bot.paused {
                tr!("bot-paused")
            } else {
                tr!("bots-are-hidden")
            }
            .into();
            return;
        }
        let Some(files) = item
            .blocks
            .iter()
            .map(|b| b["path"].as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            self.error = tr!("attachments-unsupported").into();
            return;
        };
        let request = Dispatch {
            owner: task.clone(),
            task: None,
            bot_id: bot.id.clone(),
            origin: Origin::Retry,
            text: item.text.clone(),
            files,
        };
        if summary.status == Status::Idle {
            self.send_task(task, request);
        } else if bot.provider != summary.provider
            || (!bot.folder.is_empty() && bot.folder != summary.cwd)
        {
            self.error = tr!("bot-retry-target-changed").into();
        } else {
            self.create_task(
                bot.provider.clone(),
                bot.revision,
                summary.cwd.clone(),
                request,
            );
        }
    }

    fn create_task(&mut self, provider: String, revision: u64, cwd: String, request: Dispatch) {
        let op_id = id();
        if self.submit(Cmd::Create {
            chat: self
                .summaries
                .get(&request.owner)
                .filter(|owner| owner.chat && owner.cwd == cwd)
                .map(|_| helmr_protocol::ChatLocation::Existing),
            op_id: op_id.clone(),
            provider,
            cwd,
            model: None,
            model_source: None,
            settings: None,
            instructions: None,
            bot: Some(helmr_protocol::BotRef {
                id: request.bot_id.clone(),
                revision,
                home: false,
            }),
        }) {
            self.pending.insert(request.owner.clone());
            self.dispatches.insert(op_id, request);
        }
    }

    // Both acknowledgements are correlated by operation, never by the currently open tab.
    pub(super) fn dispatch_reply(
        &mut self,
        request: Dispatch,
        accepted: bool,
        result: serde_json::Value,
    ) {
        let source = &request.owner;
        self.pending.remove(source);
        if let Some(task) = request.task {
            self.pending.remove(&task);
            if !accepted {
                return;
            }
            if let Origin::Composer { draft, .. } = request.origin {
                self.delegates.remove(source);
                self.quotes.remove(source);
                if self.drafts.get(source) == Some(&draft) {
                    self.drafts.remove(source);
                    self.skill_aliases.remove(source);
                }
                if self.files.get(source) == Some(&request.files) {
                    self.files.remove(source);
                }
            } else if &task != source && self.prefs.selected == *source {
                self.select(task);
            }
            return;
        }
        if !accepted
            || (matches!(request.origin, Origin::Composer { .. })
                && !self.delegates.contains_key(source))
        {
            return;
        }
        let Ok(info) = serde_json::from_value::<Session>(result) else {
            self.error = tr!("dispatch-unconfirmed").into();
            return;
        };
        let task = info.summary.id.clone();
        if info.summary.bot_home
            || info.summary.bot_id.as_ref() != Some(&request.bot_id)
            || info.summary.status != Status::Idle
            || task == *source
        {
            self.error = tr!("dispatch-unconfirmed").into();
            return;
        }
        self.summary(info.summary);
        self.send_task(task, request);
    }

    fn send_task(&mut self, task: String, mut request: Dispatch) {
        let op_id = id();
        let link = match &request.origin {
            Origin::Composer { after, .. } => Some(TaskLink {
                source: request.owner.clone(),
                after: after.clone(),
            }),
            Origin::Retry if task != request.owner => {
                self.prefs.task_links.get(&request.owner).cloned()
            }
            Origin::Retry => None,
        };
        // Save the receipt before sending. A restart can query it without replaying the message.
        self.prefs
            .running_bots
            .insert(task.clone(), self.summaries[&task].seq);
        self.prefs.deliveries.insert(
            op_id.clone(),
            Delivery {
                task: task.clone(),
                link,
            },
        );
        self.prefs.save();
        let cmd = Cmd::Send {
            session: task.clone(),
            op_id: op_id.clone(),
            turn: None,
            mode: "start".into(),
            text: std::mem::take(&mut request.text),
            attachments: request.files.clone(),
            turn_id: None,
        };
        // Journal paths already refer to files on the execution host.
        let sent = if matches!(request.origin, Origin::Retry) {
            self.send_command(cmd, false)
        } else {
            self.submit(cmd)
        };
        if sent {
            self.pending.insert(request.owner.clone());
            self.pending.insert(task.clone());
            request.task = Some(task);
            self.dispatches.insert(op_id, request);
        } else {
            self.finish_delivery(&op_id, false);
        }
    }

    pub(super) fn finish_delivery(&mut self, op_id: &str, accepted: bool) {
        if let Some(delivery) = self.prefs.deliveries.remove(op_id) {
            if !accepted {
                self.prefs.running_bots.remove(&delivery.task);
            } else if let Some(link) = delivery.link {
                self.prefs.task_links.insert(delivery.task, link);
            }
            self.prefs.save();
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
