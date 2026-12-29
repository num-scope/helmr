//! The daemon owns bot profiles. The desktop owns unsent draft selections.
use crate::{
    I, Model, Prefs, Summary,
    design::{self as d, Typography, panel_scroll, space},
    icon, provider_name,
};
use cpui::Ui;
pub use helmr_protocol::Bot as Preset;
use helmr_protocol::{Command, Status};
use std::path::Path;
mod crew;
mod editor;
mod overview;
mod rail;
mod templates;
pub(crate) use overview::avatar;
use overview::*;
pub use rail::Rail;
pub enum Intent {
    Home(Preset),
    Task(Preset),
    Use(Preset),
    Edit(Preset),
    Jobs(Preset),
    Toggle(Preset),
    Remove(Preset),
    Templates,
    Template(usize),
    Jump(String),
}
pub const DIALOG: &str = "bot-presets";

pub(crate) fn mark(bot: Option<&Preset>) -> cpui::IconSource {
    bot.and_then(|b| crew::find(&b.avatar))
        .map_or_else(|| I::Layers.into(), |portrait| (&*portrait.image).into())
}

pub(crate) fn active_bot(m: &Model) -> Option<&Preset> {
    let id = if m.prefs.selected.is_empty() {
        &m.choice()?.id
    } else {
        m.summaries.get(&m.prefs.selected)?.bot_id.as_ref()?
    };
    m.bots.iter().find(|bot| bot.id == *id)
}

pub fn check(bot: &Preset, m: &Model) -> Result<(), &'static str> {
    if bot.provider.is_empty() {
        return Err(tr!("select-an-agent-first"));
    }
    let caps = m
        .capabilities
        .get(&bot.provider)
        .ok_or(tr!("agent-unavailable"))?;
    if (!bot.instructions.is_empty() || !bot.memory.is_empty()) && !caps.instructions {
        return Err(tr!("bot-role-unsupported"));
    }
    if caps.model_pick && !m.catalogs.contains_key(&bot.provider) {
        return Err(tr!("bot-model-needs-core"));
    }
    if (!bot.model.is_empty() || bot.model_source.is_some()) && !caps.model_pick {
        return Err(tr!("agent-model-unsupported"));
    }
    if bot.instructions.len() + bot.memory.len() + 16 > 16 * 1024
        || bot.instructions.contains('\0')
        || bot.memory.contains('\0')
    {
        return Err(tr!("bot-context-limit"));
    }
    if !bot.folder.is_empty() && !Path::new(&bot.folder).is_absolute() {
        return Err(tr!("bot-absolute-path-hint"));
    }
    Ok(())
}

impl Prefs {
    pub fn agent_name<'a>(&'a self, s: &'a Summary) -> &'a str {
        if let Some(name) = &s.bot_name {
            return name;
        }
        self.bot_names
            .get(&s.id)
            .map_or_else(|| provider_name(&s.provider), String::as_str)
    }
}

fn home(m: &Model, id: &str) -> Option<String> {
    m.summaries
        .values()
        .find(|s| s.bot_home && s.bot_id.as_deref() == Some(id) && s.status != Status::Closed)
        .map(|s| s.id.clone())
}
fn list_height(ui: &Ui) -> i32 {
    (ui.window_size().1 as i32 - 4 * d::DETAIL_ROW).clamp(2 * d::DETAIL_ROW, 7 * d::DETAIL_ROW)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    List,
    Pick,
    Templates,
    Template(usize),
    Jobs,
    Edit,
    Remove,
    Toggle,
    Confirm,
    Discard,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Launch {
    #[default]
    Home,
    Task,
    Use,
}

#[derive(Default)]
pub struct Panel {
    page: Page,
    stack: Vec<Page>,
    draft: Preset,
    initial: Preset,
    filter: ResultSearch,
    template_search: ResultSearch,
    editor: editor::Form,
    launch: Launch,
    error: String,
    waiting: bool,
    picker_key: String,
    quote: Option<(String, String)>,
}

fn choose(ui: &mut Ui, m: &mut Model, bot: Preset, launch: Launch) {
    let moved = !bot.folder.is_empty() && bot.folder != m.prefs.folder;
    if moved {
        m.prefs.workspace.ensure(&bot.folder);
        m.remember_folder(bot.folder.clone());
    }
    // Reopen the same unsent home, without repurposing another tab or its attachments.
    let home_key = m
        .draft_tabs
        .get(&m.prefs.folder)
        .and_then(|tabs| {
            tabs.entries
                .iter()
                .find(|tab| m.home_drafts.get(&tab.id) == Some(&bot.id))
        })
        .map(|tab| tab.id.clone());
    if launch == Launch::Home
        && let Some(key) = home_key
    {
        m.select_draft(&key);
    } else if !m.prefs.selected.is_empty()
        || m.compose_key().is_empty()
        || ((moved || launch != Launch::Use)
            && (m.has_content(m.compose_key()) || m.choices.contains_key(m.compose_key())))
    {
        m.new_chat();
    } else if moved {
        m.select(String::new());
    }
    let key = m.compose_key().to_owned();
    if launch == Launch::Home || (launch == Launch::Use && m.home_drafts.get(&key) == Some(&bot.id))
    {
        m.home_drafts.insert(key.clone(), bot.id.clone());
    } else {
        m.home_drafts.remove(&key);
    }
    m.request_models(&bot.provider, &m.prefs.folder.clone());
    m.options.remove(&key);
    m.choices.insert(key, bot);
    m.focus = true;
    m.error.clear();
    ui.close_dialog(DIALOG);
    ui.request_repaint();
}

impl Panel {
    pub fn open(&mut self, ui: &mut Ui) {
        *self = Self::default();
        ui.open_dialog(DIALOG);
    }
    pub fn picker(&mut self, ui: &mut Ui, m: &Model, quote: Option<(String, String)>) {
        self.open(ui);
        self.page = Page::Pick;
        self.picker_key = m.compose_key().to_owned();
        self.quote = quote;
    }

    pub fn quick_picker(&mut self, ui: &mut Ui, m: &mut Model, trigger: &cpui::Response) {
        if m.bots.is_empty() {
            if trigger.clicked() {
                self.picker(ui, m, None);
            }
            return;
        }
        let fresh = m.prefs.selected.is_empty();
        let mut chosen = None;
        let mut browse = false;
        let mut clear = false;
        ui.popover(trigger)
            .side(cpui::Side::Top)
            .w(d::BOT_PICKER_WIDTH)
            .children(|ui| {
                ui.text(if fresh {
                    tr!("choose-bot")
                } else {
                    tr!("dispatch-scope")
                })
                .w_fill()
                .mx(space::SM)
                .my(space::XS)
                .type_style(d::CAPTION)
                .muted();
                let activity = sessions(m);
                let mut choices = m.bots.iter().collect::<Vec<_>>();
                choices.sort_by_key(|bot| {
                    (
                        bot.paused || check(bot, m).is_err(),
                        !bot.folder.is_empty() && bot.folder != m.prefs.folder,
                        &bot.name,
                    )
                });
                let limit = if ui.window_size().1 < 650. { 2 } else { 4 };
                for bot in choices.into_iter().take(limit) {
                    let issue = check(bot, m).err();
                    let status = if bot.paused {
                        tr!("paused").to_owned()
                    } else if let Some(issue) = issue {
                        issue.to_owned()
                    } else {
                        activity
                            .get(bot.id.as_str())
                            .and_then(|v| workload(v))
                            .unwrap_or_else(|| tr!("idle").into())
                    };
                    let detail = format!(
                        "{} · {} · {status}",
                        provider_name(&bot.provider),
                        editor::project_name(m, bot)
                    );
                    if ui
                        .menu_item(&bot.name)
                        .icon(mark(Some(bot)))
                        .description(detail)
                        .disabled(bot.paused || issue.is_some())
                        .clicked()
                    {
                        chosen = Some(bot.clone());
                    }
                }
                ui.menu_separator();
                if fresh && m.is_bot_chat() {
                    clear = ui.menu_item(tr!("clear-bot")).icon(I::Close).clicked();
                }
                browse = ui.menu_item(tr!("all-bots")).icon(I::Search).clicked();
            });
        if let Some(bot) = chosen {
            *self = Self {
                picker_key: m.compose_key().to_owned(),
                ..Default::default()
            };
            self.launch(ui, m, bot, Launch::Use, false);
        } else if browse {
            self.picker(ui, m, None);
        } else if clear {
            let key = m.compose_key().to_owned();
            m.choices.remove(&key);
            m.home_drafts.remove(&key);
            m.options.remove(&key);
            m.ensure_draft();
            m.focus = true;
            ui.request_repaint();
        }
    }
    fn push(&mut self, ui: &mut Ui, page: Page) {
        if ui.is_dialog_open(DIALOG) {
            self.stack.push(self.page);
        } else {
            ui.open_dialog(DIALOG);
        }
        self.error.clear();
        self.page = page;
        ui.request_repaint();
    }
    fn back(&mut self, ui: &mut Ui) {
        self.error.clear();
        if let Some(page) = self.stack.pop() {
            self.page = page;
        } else {
            ui.close_dialog(DIALOG);
        }
        ui.request_repaint();
    }
    fn cancel(&mut self, ui: &mut Ui) {
        if self.page == Page::Edit && self.draft != self.initial {
            self.push(ui, Page::Discard);
        } else {
            self.back(ui);
        }
    }
    fn launch(&mut self, ui: &mut Ui, m: &mut Model, bot: Preset, launch: Launch, confirmed: bool) {
        if launch == Launch::Use
            && (m.compose_key() != self.picker_key || m.pending.contains(&m.prefs.selected))
        {
            ui.close_dialog(DIALOG);
            return;
        }
        if m.pending.contains("") {
            ui.toast(tr!("chat-creation-busy"));
            return;
        }
        if launch == Launch::Home
            && let Some(key) = home(m, &bot.id)
        {
            m.select(key);
            ui.close_dialog(DIALOG);
            return;
        }
        let issue = if !m.online || !m.bots_enabled {
            Some(tr!("host-bots-unavailable"))
        } else if !m
            .bots
            .iter()
            .any(|b| b.id == bot.id && b.revision == bot.revision)
        {
            Some(tr!("bot-settings-updated"))
        } else if bot.paused {
            Some(tr!("bot-paused"))
        } else if let Err(e) = check(&bot, m) {
            Some(e)
        } else if bot.folder.is_empty() && m.prefs.folder.is_empty() {
            Some(tr!("bot-needs-project"))
        } else if !bot.folder.is_empty()
            && m.prefs.host.is_empty()
            && !Path::new(&bot.folder).is_dir()
        {
            Some(tr!("bot-folder-unavailable"))
        } else {
            None
        };
        if let Some(issue) = issue {
            self.draft = bot;
            if self.page != Page::Jobs || !ui.is_dialog_open(DIALOG) {
                self.push(ui, Page::Jobs);
            }
            self.error = issue.into();
        } else if !confirmed && !bot.folder.is_empty() && bot.folder != m.prefs.folder {
            self.draft = bot;
            self.launch = launch;
            self.push(ui, Page::Confirm);
        } else if launch == Launch::Use && !m.prefs.selected.is_empty() {
            let key = m.prefs.selected.clone();
            let quote = self
                .quote
                .take()
                .or_else(|| m.delegates.remove(&key)?.quote);
            let target = crate::state::Delegation { bot, quote };
            let cwd = target.cwd(&m.prefs.folder).to_owned();
            m.request_models(&target.bot.provider, &cwd);
            m.delegates.insert(key, target);
            m.focus = true;
            m.error.clear();
            ui.close_dialog(DIALOG);
            ui.request_repaint();
        } else {
            choose(ui, m, bot, launch);
        }
    }
    fn act(&mut self, ui: &mut Ui, m: &mut Model, intent: Intent) {
        let page = match intent {
            Intent::Home(bot) => return self.launch(ui, m, bot, Launch::Home, false),
            Intent::Task(bot) => return self.launch(ui, m, bot, Launch::Task, false),
            Intent::Use(bot) => return self.launch(ui, m, bot, Launch::Use, false),
            Intent::Jump(id) => {
                m.select(id);
                ui.close_dialog(DIALOG);
                return;
            }
            Intent::Edit(mut bot) => {
                if bot.id.is_empty() && bot.avatar.is_empty() {
                    bot.avatar = crew::suggest(&m.bots).into();
                }
                self.editor = editor::Form::default();
                self.initial = bot.clone();
                self.draft = bot;
                if m.online {
                    m.submit(Command::Providers {});
                }
                Page::Edit
            }
            Intent::Templates => Page::Templates,
            Intent::Template(index) => Page::Template(index),
            Intent::Jobs(bot) => {
                self.draft = bot;
                Page::Jobs
            }
            Intent::Remove(bot) => {
                self.draft = bot;
                Page::Remove
            }
            Intent::Toggle(bot) => {
                self.draft = bot;
                Page::Toggle
            }
        };
        self.push(ui, page);
    }

    fn saved(&mut self, ui: &mut Ui, m: &mut Model) {
        self.waiting = false;
        self.error = std::mem::take(&mut m.bot_error);
        if !self.error.is_empty() {
            return;
        }
        if self.page == Page::Remove {
            m.home_drafts.retain(|_, id| id != &self.draft.id);
            m.choices.retain(|_, b| b.id != self.draft.id);
            self.stack.retain(|p| *p != Page::Jobs);
            self.back(ui);
            return;
        }
        let new = self.draft.id.is_empty();
        let Some(bot) = m
            .bots
            .iter()
            .find(|b| {
                if new {
                    b.name == self.draft.name
                } else {
                    b.id == self.draft.id
                }
            })
            .cloned()
        else {
            self.error = tr!("saved-bot-missing").into();
            return;
        };
        if m.prefs.workspace.collapsed_bot_groups.remove(&bot.group) {
            m.prefs.save();
        }
        if new {
            let source = if self.stack.contains(&Page::Pick) {
                Launch::Use
            } else {
                Launch::Home
            };
            self.stack.clear();
            self.draft = bot.clone();
            self.page = Page::Jobs;
            self.launch(ui, m, bot, source, false);
        } else {
            // Only follow edits acknowledged for this window. Older sessions keep their own snapshot.
            for (folder, tabs) in &m.draft_tabs {
                for tab in &tabs.entries {
                    if m.choices
                        .get(&tab.id)
                        .is_some_and(|b| b.id == bot.id && b.revision == self.draft.revision)
                    {
                        if bot.folder.is_empty() || bot.folder == *folder {
                            m.options.remove(&tab.id);
                            m.choices.insert(tab.id.clone(), bot.clone());
                        } else {
                            m.choices.remove(&tab.id);
                            m.home_drafts.remove(&tab.id);
                        }
                    }
                }
            }
            self.draft = bot;
            self.back(ui);
        }
    }

    pub fn dialog(&mut self, ui: &mut Ui, m: &mut Model) {
        ui.dialog("enable-bots")
            .title(tr!("confirm-enable-bots"))
            .children(|ui| {
                ui.text(tr!("enable-bots-warning")).w_fill();
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button(tr!("cancel")).ghost().clicked() {
                            ui.close_dialog("enable-bots");
                        }
                        if ui
                            .button(tr!("enable"))
                            .primary()
                            .disabled(!m.online || m.saving_bot)
                            .clicked()
                        {
                            m.bot_error.clear();
                            m.saving_bot = m.submit(Command::BotEnable { enabled: true });
                            if !m.saving_bot {
                                m.bot_error = m.error.clone();
                            }
                            ui.close_dialog("enable-bots");
                        }
                    });
            });
        if let Some(intent) = m.bot_pick.take() {
            *self = Self::default();
            self.act(ui, m, intent);
        }
        if self.waiting && !m.saving_bot && ui.is_dialog_open(DIALOG) {
            self.saved(ui, m);
        }
        let delegating = !m.prefs.selected.is_empty() && self.picker_key == m.prefs.selected;
        let title = match self.page {
            Page::List => tr!("manage-bots"),
            Page::Pick if delegating => tr!("delegate-to-bot"),
            Page::Pick => tr!("choose-bot"),
            Page::Templates | Page::Template(_) => tr!("bot-templates"),
            Page::Jobs => tr!("chats-and-tasks"),
            Page::Edit if self.draft.id.is_empty() => tr!("new-bot"),
            Page::Edit => tr!("edit-bot"),
            Page::Toggle if self.draft.paused => tr!("bot-resume-bot"),
            Page::Toggle => tr!("bot-pause-bot"),
            Page::Remove => tr!("bot-delete-bot"),
            Page::Confirm if delegating && self.launch == Launch::Use => tr!("dispatch-project"),
            Page::Confirm => tr!("switch-working-folder"),
            Page::Discard => tr!("discard-unsaved-changes"),
        };
        let mut action = None;
        let mut command = None;
        let mut cancel = false;
        let mut confirm = false;
        ui.dialog(DIALOG).title(title).children(|ui| {
            if m.saving_bot {
                d::spinner(ui, d::ICON, tr!("saving"));
                return;
            }
            if !self.error.is_empty() {
                let danger = ui.theme().danger;
                ui.text(&self.error)
                    .w_fill()
                    .type_style(d::LABEL)
                    .text_color(danger);
            }
            ui.key(self.page, |ui| match self.page {
                Page::List | Page::Pick => {
                    if self.page == Page::Pick && delegating {
                        ui.text(tr!("dispatch-scope"))
                            .w_fill()
                            .muted()
                            .type_style(d::LABEL);
                    }
                    action = directory(ui, m, &mut self.filter, self.page == Page::Pick);
                    if self.page == Page::Pick
                        && m.prefs.selected.is_empty()
                        && self.picker_key == m.compose_key()
                        && m.is_bot_chat()
                        && ui
                            .button(tr!("clear-bot"))
                            .small()
                            .ghost()
                            .icon(I::Close)
                            .disabled(m.pending.contains(""))
                            .clicked()
                    {
                        m.choices.remove(&self.picker_key);
                        m.home_drafts.remove(&self.picker_key);
                        m.options.remove(&self.picker_key);
                        m.ensure_draft();
                        m.focus = true;
                        ui.close_dialog(DIALOG);
                        ui.request_repaint();
                    }
                }
                Page::Templates => action = templates::gallery(ui, m, &mut self.template_search),
                Page::Template(index) => {
                    (cancel, action) = templates::detail(ui, index);
                }
                Page::Jobs => {
                    if let Some(bot) = m.bots.iter().find(|b| b.id == self.draft.id) {
                        action = jobs(ui, m, bot);
                    } else {
                        ui.text(tr!("bot-deleted")).muted();
                    }
                }
                Page::Edit => {
                    let bot = &mut self.draft;
                    self.editor.show(ui, m, bot);
                    let issue = editor::issue(m, bot);
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            if let Some(message) = issue {
                                ui.text(message).w_fill().type_style(d::CAPTION).muted();
                            } else if !bot.paused && bot.every_minutes > 0 {
                                ui.text(tr!("bot-cost-warning", interval = editor::interval(bot)))
                                    .type_style(d::CAPTION)
                                    .muted()
                                    .w_fill();
                            } else {
                                ui.spacer();
                            }
                            cancel = ui.button(tr!("cancel")).ghost().clicked();
                            if ui
                                .button(if bot.id.is_empty() {
                                    if self.stack.contains(&Page::Pick) {
                                        tr!("create-and-use")
                                    } else {
                                        tr!("create-and-open")
                                    }
                                } else {
                                    tr!("save-changes")
                                })
                                .primary()
                                .disabled(
                                    issue.is_some() || *bot == self.initial && !bot.id.is_empty(),
                                )
                                .clicked()
                            {
                                bot.name = bot.name.trim().into();
                                bot.folder = bot.folder.trim().into();
                                bot.avatar = bot.avatar.trim().to_owned();
                                bot.group = bot.group.trim().into();
                                if !bot.paused
                                    && !bot.folder.is_empty()
                                    && m.prefs.host.is_empty()
                                    && !Path::new(&bot.folder).is_dir()
                                {
                                    self.error = tr!("project-folder-unavailable").into();
                                } else {
                                    command = Some(Command::BotSave {
                                        bot: Box::new(bot.clone()),
                                    });
                                }
                            }
                        });
                }
                page => {
                    let bot = &self.draft;
                    let (message, label) = match page {
                        Page::Remove => (
                            tr!("delete-bot-description", name = &bot.name),
                            tr!("delete-bot"),
                        ),
                        Page::Toggle if bot.paused && bot.every_minutes > 0 => {
                            (tr!("resume-bot-schedule", name = &bot.name), tr!("resume"))
                        }
                        Page::Toggle if bot.paused => (
                            tr!("resume-bot-description", name = &bot.name),
                            tr!("resume"),
                        ),
                        Page::Toggle => {
                            (tr!("pause-bot-description", name = &bot.name), tr!("pause"))
                        }
                        Page::Discard => {
                            (tr!("you-ll-lose-your-edits").into(), tr!("discard-changes"))
                        }
                        Page::Confirm if delegating && self.launch == Launch::Use => (
                            tr!("dispatch-project-description", name = &bot.name),
                            tr!("choose-bot"),
                        ),
                        Page::Confirm => (
                            tr!("bot-switch-description", name = &bot.name),
                            tr!("switch-and-use"),
                        ),
                        _ => unreachable!(),
                    };
                    ui.text(message).w_fill().type_style(d::CONTROL);
                    if page == Page::Confirm {
                        ui.text(&bot.folder).w_fill().muted().selectable();
                    }
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .gap(space::SM)
                        .children(|ui| {
                            cancel = ui
                                .button(if page == Page::Discard {
                                    tr!("keep-editing")
                                } else {
                                    tr!("cancel")
                                })
                                .ghost()
                                .clicked();
                            let confirmed = if matches!(page, Page::Remove | Page::Discard) {
                                d::confirm_removal(ui, label, false)
                            } else {
                                ui.button(label).primary().clicked()
                            };
                            if confirmed {
                                match page {
                                    Page::Remove => {
                                        command = Some(Command::BotDelete {
                                            id: bot.id.clone(),
                                            revision: bot.revision,
                                        })
                                    }
                                    Page::Toggle => {
                                        command = Some(Command::BotSave {
                                            bot: Box::new(Preset {
                                                paused: !bot.paused,
                                                ..bot.clone()
                                            }),
                                        })
                                    }
                                    Page::Discard => {
                                        self.stack.pop();
                                        cancel = true;
                                    }
                                    Page::Confirm => confirm = true,
                                    _ => unreachable!(),
                                }
                            }
                        });
                }
            });
            if matches!(self.page, Page::Jobs | Page::Templates) && !self.stack.is_empty() {
                cancel = ui
                    .button(tr!("back"))
                    .small()
                    .ghost()
                    .icon(I::ChevronLeft)
                    .clicked();
            }
        });
        if ui.dialog_dismissed(DIALOG)
            && (self.waiting
                || !self.stack.is_empty()
                || self.page == Page::Edit && self.initial != self.draft)
        {
            ui.open_dialog(DIALOG);
            cancel = !self.waiting;
        }
        if cancel {
            self.cancel(ui);
        } else if let Some(intent) = action {
            self.act(ui, m, intent);
        } else if confirm {
            self.launch(ui, m, self.draft.clone(), self.launch, true);
        } else if let Some(cmd) = command {
            m.bot_error.clear();
            self.waiting = m.submit(cmd);
            m.saving_bot = self.waiting;
            if !self.waiting {
                self.error = m.error.clone();
            }
        }
    }
}

pub fn welcome(ui: &mut Ui, m: &Model, bot: &Preset) {
    avatar(ui, bot, d::WELCOME_MARK);
    ui.text(&bot.name)
        .type_style(d::TITLE)
        .font_semibold()
        .truncate();
    let kind = if m.home_drafts.contains_key(m.compose_key()) {
        tr!("main-chat")
    } else {
        tr!("new-task")
    };
    ui.text(format!("{kind} · {}", provider_name(&bot.provider)))
        .type_style(d::LABEL)
        .muted();
}
