//! The daemon owns bot profiles. The desktop owns unsent draft selections.
use crate::{
    I, Model, Prefs, Summary,
    design::{self as d, Typography, space},
    icon, provider_name,
};
use cpui::Ui;
pub use helmr_protocol::Bot as Preset;
use helmr_protocol::{Command, Status};
use std::path::Path;
mod editor;
mod overview;
mod rail;
mod templates;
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
    Jump(String),
}
pub const DIALOG: &str = "bot-presets";
pub fn check(bot: &Preset, m: &Model) -> Result<(), &'static str> {
    if bot.provider.is_empty() {
        return Err("请先选择智能体");
    }
    let caps = m
        .capabilities
        .get(&bot.provider)
        .ok_or("此智能体暂不可用，请检查安装或切换智能体")?;
    if (!bot.instructions.is_empty() || !bot.memory.is_empty()) && !caps.instructions {
        return Err("此智能体不支持职责和记忆，请切换智能体或清空两项");
    }
    if caps.model_pick && !m.catalogs.contains_key(&bot.provider) {
        return Err("请更新此主机的后台服务后再选择模型");
    }
    if (!bot.model.is_empty() || bot.model_source.is_some()) && !caps.model_pick {
        return Err("当前智能体不支持指定模型");
    }
    if bot.instructions.len() + bot.memory.len() + 16 > 16 * 1024
        || bot.instructions.contains('\0')
        || bot.memory.contains('\0')
    {
        return Err("职责和记忆无效或合计超过 16 KiB");
    }
    if !bot.folder.is_empty() && !Path::new(&bot.folder).is_absolute() {
        return Err("请填写绝对目录，或留空以使用当前工作树");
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
    templates: templates::Gallery,
    editor: editor::Form,
    launch: Launch,
    error: String,
    waiting: bool,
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
    pub fn picker(&mut self, ui: &mut Ui) {
        self.open(ui);
        self.page = Page::Pick;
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
        if m.pending.contains("") {
            ui.toast("正在创建对话，请稍后再试");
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
            Some("此主机的机器人不可用")
        } else if !m
            .bots
            .iter()
            .any(|b| b.id == bot.id && b.revision == bot.revision)
        {
            Some("机器人配置已更新，请重新选择")
        } else if bot.paused {
            Some("机器人已暂停")
        } else if let Err(e) = check(&bot, m) {
            Some(e)
        } else if bot.folder.is_empty() && m.prefs.folder.is_empty() {
            Some("请先选择项目或为机器人指定项目")
        } else if !bot.folder.is_empty()
            && m.prefs.host.is_empty()
            && !Path::new(&bot.folder).is_dir()
        {
            Some("项目目录不可用，请编辑机器人并重新选择")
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
            Intent::Edit(bot) => {
                self.editor = editor::Form::default();
                self.initial = bot.clone();
                self.draft = bot;
                if m.online {
                    m.submit(Command::Providers {});
                }
                Page::Edit
            }
            Intent::Templates => Page::Templates,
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
            self.error = "未找到保存的机器人，请重新打开管理列表".into();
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
            .title("启用此主机的机器人？")
            .children(|ui| {
                ui.text("未暂停的定时任务将从现在开始重新计时，可能产生模型费用。")
                    .w_fill();
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button("取消").ghost().clicked() {
                            ui.close_dialog("enable-bots");
                        }
                        if ui
                            .button("启用")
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
        let title = match self.page {
            Page::List => "管理机器人",
            Page::Pick => "选择机器人",
            Page::Templates => "机器人模板",
            Page::Jobs => "对话与任务",
            Page::Edit if self.draft.id.is_empty() => "新建机器人",
            Page::Edit => "编辑机器人",
            Page::Toggle if self.draft.paused => "恢复机器人？",
            Page::Toggle => "暂停机器人？",
            Page::Remove => "删除机器人？",
            Page::Confirm => "切换工作目录？",
            Page::Discard => "放弃未保存的修改？",
        };
        let mut action = None;
        let mut command = None;
        let mut cancel = false;
        let mut confirm = false;
        ui.dialog(DIALOG).title(title).children(|ui| {
            if m.saving_bot {
                ui.spinner().aria_label("正在保存");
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
                    action = directory(ui, m, &mut self.filter, self.page == Page::Pick)
                }
                Page::Templates => action = self.templates.show(ui, m),
                Page::Jobs => {
                    if let Some(bot) = m.bots.iter().find(|b| b.id == self.draft.id) {
                        action = jobs(ui, m, bot);
                    } else {
                        ui.text("机器人已被删除").muted();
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
                                ui.text(format!("{}自动运行，可能产生费用", editor::interval(bot)))
                                    .type_style(d::CAPTION)
                                    .muted()
                                    .w_fill();
                            } else {
                                ui.spacer();
                            }
                            cancel = ui.button("取消").ghost().clicked();
                            if ui
                                .button(if bot.id.is_empty() {
                                    if self.stack.contains(&Page::Pick) {
                                        "创建并使用"
                                    } else {
                                        "创建并打开"
                                    }
                                } else {
                                    "保存更改"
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
                                    self.error = "项目目录不可用，请重新选择".into();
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
                            format!("删除「{}」及其记忆和定时任务，保留已有会话。", bot.name),
                            "删除机器人",
                        ),
                        Page::Toggle if bot.paused && bot.every_minutes > 0 => (
                            format!(
                                "「{}」将从现在开始重新计时，定时运行可能产生模型费用。",
                                bot.name
                            ),
                            "恢复",
                        ),
                        Page::Toggle if bot.paused => {
                            (format!("允许「{}」接收新任务。", bot.name), "恢复")
                        }
                        Page::Toggle => (
                            format!("「{}」将停止接收新任务。运行中的任务会继续。", bot.name),
                            "暂停",
                        ),
                        Page::Discard => ("已填写的内容将丢失。".into(), "放弃修改"),
                        Page::Confirm => (
                            format!("「{}」固定在以下目录，当前草稿会留在原项目。", bot.name),
                            "切换并使用",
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
                                    "继续编辑"
                                } else {
                                    "取消"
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
                    .button("返回")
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
        "主对话"
    } else {
        "新任务"
    };
    ui.text(format!("{kind} · {}", provider_name(&bot.provider)))
        .type_style(d::LABEL)
        .muted();
}
