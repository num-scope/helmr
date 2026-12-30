use super::*;
use helmr_protocol::work::*;
use std::collections::HashSet;
mod form;
pub(super) mod list;
mod plan;
pub(super) mod tasks;
use list::{note, section, status};

pub(crate) const CONFIRM: &str = "work-confirmation";

#[derive(Default)]
pub(crate) struct Store {
    pub board: Board,
    pub available: bool,
    pub busy: bool,
    pub visible: bool,
    pub(crate) welcome_closed: bool,
    panel: Option<Box<Panel>>,
    saved: Vec<Panel>,
    discarded: Option<Box<Panel>>,
    dismissed: Option<String>,
    return_session: Option<String>,
    submitted: Option<String>,
    pub error: String,
    loaded: bool,
    pub diff: Option<(String, usize, serde_json::Value)>,
}
impl Store {
    pub(super) fn scope(&mut self, bot: String, id: Option<String>) {
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        panel.scope_bot = Some(bot);
        if let Some(id) = id
            && let Some(rule) = self.board.rules.iter().find(|r| r.id == id)
        {
            panel.tab = Tab::Edit;
            panel.draft = rule.clone();
            panel.original = Some(rule.clone());
            panel.advanced = rule.changed_only || rule.queue || rule.outbound;
        }
    }
    pub(crate) fn reconnect(&mut self) {
        if let Some(p) = self.panel.take().filter(|p| p.has_draft()) {
            self.park(*p);
        }
        *self = Self {
            saved: std::mem::take(&mut self.saved),
            ..Self::default()
        };
    }
    fn park(&mut self, mut panel: Panel) {
        panel.wait = None;
        panel.error.clear();
        panel.reviewing = None;
        self.saved.push(panel);
    }
    pub(crate) fn receive(
        &mut self,
        action: Action,
        v: serde_json::Value,
        error: Option<helmr_protocol::Error>,
    ) -> Vec<String> {
        let mut alerts = Vec::new();
        if !matches!(action, Action::List) {
            self.busy = false;
        }
        if let Some(e) = error {
            self.error = e.message;
            return alerts;
        }
        match serde_json::from_value::<Board>(v) {
            Ok(board) if board.revision >= self.board.revision => {
                if self.loaded
                    && !matches!(
                        &action,
                        Action::Update {
                            change: Change::Restore,
                            ..
                        }
                    )
                {
                    for task in board
                        .tasks
                        .iter()
                        .filter(|t| t.notify && t.attention && t.state() == Phase::Done)
                    {
                        if self
                            .board
                            .tasks
                            .iter()
                            .any(|old| old.id == task.id && !old.attention)
                            && let Some(run) =
                                task.runs.iter().rev().find(|r| {
                                    !r.session.is_empty() && r.result.trim() != "NO_FINDINGS"
                                })
                        {
                            alerts.push(run.session.clone());
                        }
                    }
                }
                if !matches!(action, Action::List) {
                    match &action {
                        Action::Update {
                            id,
                            change: Change::Dismiss,
                            ..
                        } => self.dismissed = Some(id.clone()),
                        Action::Update {
                            change: Change::Restore,
                            ..
                        } => self.dismissed = None,
                        _ => (),
                    }
                    self.submitted = match action {
                        Action::Adopt { session } => board.tasks.iter().find(|t| {
                            t.runs
                                .iter()
                                .any(|r| r.session == session || r.previous.contains(&session))
                        }),
                        Action::Update {
                            id,
                            change: Change::RepairStep { .. },
                            ..
                        } => board
                            .tasks
                            .iter()
                            .find(|t| t.source == id && t.rule.is_empty()),
                        _ => board.tasks.first(),
                    }
                    .map(|t| t.id.clone());
                }
                self.dismissed = self.dismissed.take().filter(|id| {
                    board
                        .tasks
                        .iter()
                        .any(|t| t.id == *id && t.reported && !t.attention)
                });
                self.board = board;
                self.loaded = true;
            }
            Ok(_) => (),
            Err(e) => self.error = e.to_string(),
        }
        alerts
    }
    pub(crate) fn filters_completion(&self, session: &str) -> bool {
        self.board
            .tasks
            .iter()
            .any(|t| t.notify && !t.reported && t.runs.iter().any(|r| r.session == session))
    }
}
impl Model {
    pub(crate) fn work_return(&mut self, ui: &mut Ui) {
        if self.work.return_session.as_deref() == Some(&self.prefs.selected)
            && let Some(p) = &self.work.panel
        {
            let label = if p.tab == Tab::Detail {
                tr!("work-back-task")
            } else {
                p.tab.name()
            };
            ui.row()
                .w_fill()
                .px(space::LG)
                .pt(space::SM)
                .children(|ui| {
                    if ui
                        .button(label)
                        .icon(I::ArrowLeft)
                        .small()
                        .outline()
                        .clicked()
                    {
                        self.work.visible = true;
                        self.work.return_session = None;
                        ui.request_repaint();
                    }
                });
        }
    }
    pub(crate) fn refresh_work(&mut self) {
        if self.work.available {
            self.submit(Command::Work {
                action: Box::new(Action::List),
            });
        }
    }
}

#[derive(Default, Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum Tab {
    Inbox,
    Tasks,
    #[default]
    Rules,
    New,
    Edit,
    Detail,
    Transfer,
    Repair,
    Remove,
    Run,
    Diff,
}
impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Inbox => tr!("work-inbox"),
            Self::Tasks => tr!("work-all"),
            Self::Rules => tr!("work-auto"),
            Self::New => tr!("work-new"),
            Self::Edit => tr!("work-edit"),
            Self::Detail => tr!("work-summary"),
            Self::Transfer => tr!("work-transfer"),
            Self::Repair => tr!("work-repair"),
            Self::Remove => tr!("work-delete"),
            Self::Run => tr!("work-run"),
            Self::Diff => tr!("work-diff"),
        }
    }
}
fn phase(p: Phase) -> &'static str {
    match p {
        Phase::Pending => tr!("work-pending"),
        Phase::Preparing => tr!("work-preparing"),
        Phase::Waiting => tr!("waiting"),
        Phase::Running => tr!("in-progress"),
        Phase::Failed => tr!("failed"),
        Phase::Done => tr!("completed"),
        Phase::Skipped => tr!("work-skipped"),
        Phase::Cancelled => tr!("work-cancelled"),
    }
}
fn trigger(t: Trigger) -> &'static str {
    match t {
        Trigger::Schedule => tr!("work-timed"),
        Trigger::Patrol => tr!("work-patrol"),
        Trigger::Review => tr!("work-review"),
        Trigger::Failure => tr!("work-failure"),
        Trigger::Commit => tr!("work-commit"),
        Trigger::File => tr!("work-file"),
        Trigger::Reconnect => tr!("work-reconnect"),
        Trigger::Finished => tr!("work-done"),
        Trigger::Webhook => tr!("work-hook"),
        Trigger::Manual => tr!("work-manual"),
    }
}
fn owner<'a>(m: &'a Model, id: &str) -> &'a str {
    if id.is_empty() {
        return tr!("work-me");
    }
    m.bots
        .iter()
        .find(|b| b.id == id)
        .map(|b| b.name.as_str())
        .unwrap_or(tr!("work-missing"))
}
fn hint(ui: &mut Ui, text: &str) {
    ui.text(text).type_style(d::CAPTION).muted().w_fill();
}
fn small(ui: &mut Ui, label: &str) -> bool {
    ui.button(label).small().outline().clicked()
}
fn open(tab: Tab) -> Intent {
    Intent::Work(tab, String::new())
}
pub(super) fn rail(ui: &mut Ui, m: &mut Model) {
    let count = tasks::inbox_count(m);
    let selected = m
        .work
        .panel
        .as_ref()
        .filter(|_| m.work.visible)
        .map(|p| p.root);
    for (tab, glyph) in [
        (Tab::Inbox, I::Checklist),
        (Tab::Tasks, I::ListTree),
        (Tab::Rules, I::Clock),
    ] {
        let name = if tab == Tab::Inbox && count != 0 {
            format!("{}  {count}", tab.name())
        } else {
            tab.name().to_owned()
        };
        let row = ui.key(tab, |ui| {
            let theme = ui.theme();
            let focus = crate::motion::state(ui, "work-active", selected == Some(tab));
            ui.stack()
                .w_fill()
                .h(d::ROW)
                .rounded(d::radius::ROW)
                .bg(theme.accent.alpha(0.11 * focus))
                .children(|ui| {
                    let button = ui.button("").w_fill().ghost().aria_label(&name).response();
                    ui.row()
                        .fill()
                        .items_center()
                        .px(space::SM)
                        .gap(space::SM)
                        .children(|ui| {
                            let theme = ui.theme();
                            ui.icon(glyph)
                                .size(d::ICON)
                                .text_color(if selected == Some(tab) {
                                    theme.accent
                                } else {
                                    theme.muted_foreground
                                });
                            ui.text(tab.name()).type_style(d::LABEL).w_fill().truncate();
                            if tab == Tab::Inbox && count > 0 {
                                ui.row()
                                    .px(space::SM)
                                    .rounded_full()
                                    .bg(theme.accent.alpha(0.12))
                                    .children(|ui| {
                                        ui.text(count.to_string())
                                            .type_style(d::CAPTION)
                                            .font_medium()
                                            .text_color(theme.accent);
                                    });
                            }
                        });
                    button
                })
        });
        if crate::click(ui, &row) {
            m.bot_pick = Some(open(tab));
        }
    }
    ui.separator();
}

#[derive(Default)]
pub(super) struct Panel {
    tab: Tab,
    root: Tab,
    query: String,
    filter: usize,
    history: Option<(String, String)>,
    advanced: bool,
    custom_path: Option<usize>,
    edit_from: Option<Tab>,
    context_open: bool,
    expanded: HashSet<usize>,
    also: Vec<usize>,
    show_context: bool,
    take_over: bool,
    scope_bot: Option<String>,
    old_request: Option<String>,
    guessed: bool,
    check_fields: bool,
    locate_error: bool,
    offsets: std::collections::HashMap<(Tab, Option<String>), f32>,
    previous_view: Option<(Tab, Option<String>)>,
    draft_index: usize,
    rule_filters: Option<(String, usize)>,
    scroll_step: Option<usize>,
    draft: Rule,
    original: Option<Rule>,
    calendar: form::Calendar,
    request: String,
    id: String,
    revision: u64,
    step: usize,
    target: String,
    note: String,
    error: String,
    pending: Option<(Action, Tab)>,
    wait: Option<Tab>,
    reviewing: Option<Tab>,
    deleting: bool,
    limit: usize,
    jump: Option<String>,
    stop: Option<String>,
    patch: Option<Command>,
    include_edits: bool,
}
impl Panel {
    pub(super) fn create_for(&mut self, m: &mut Model, id: &str) {
        self.open(m, Tab::New, String::new());
        if let Some(b) = m.bots.iter().find(|b| b.id == id) {
            let step = &mut self.draft.steps[0];
            step.bot = id.into();
            step.folder = if b.folder.is_empty() {
                m.prefs.folder.clone()
            } else {
                b.folder.clone()
            };
            if !b.task.is_empty() {
                self.draft.steps[0].prompt = b.task.clone();
                self.draft.name = b.name.clone();
                self.draft.schedule = "0 9 * * 1".into();
                self.tab = Tab::Edit;
            }
        }
    }
    fn title(&self) -> &'static str {
        match self.tab {
            Tab::Edit if self.draft.trigger == Trigger::Manual => tr!("work-plan"),
            Tab::Edit if self.draft.id.is_empty() => tr!("work-new"),
            tab => tab.name(),
        }
    }
    pub(super) fn open(&mut self, m: &mut Model, tab: Tab, request: String) {
        self.tab = tab;
        self.root = if tab == Tab::New { Tab::Rules } else { tab };
        self.limit = 24;
        self.revision = m.work.board.revision;
        if tab != Tab::New {
            self.query.clear();
            self.filter = 0;
        }
        self.edit_from = None;
        self.history = None;
        self.advanced = false;
        self.custom_path = None;
        self.request = request;
        self.guessed = false;
        self.check_fields = false;
        self.old_request = None;
        self.original = None;
        self.calendar = Default::default();
        self.draft = plan::default_rule(m);
        if !self.request.trim().is_empty() {
            self.guessed = plan::describe(&mut self.draft, &self.request);
            self.edit_from = Some(Tab::New);
            self.tab = Tab::Edit;
        }
        m.work.error.clear();
        if !m.work.loaded {
            m.refresh_work()
        }
    }
    fn send(&mut self, action: Action, tab: Tab) {
        self.pending = Some((action, tab));
    }
    fn change(&mut self, m: &Model, change: Change, tab: Tab) {
        self.send(
            Action::Update {
                id: self.id.clone(),
                revision: m.work.board.revision,
                change,
            },
            tab,
        )
    }
    fn show(&mut self, ui: &mut Ui, m: &mut Model) -> Option<String> {
        if !m.online || !m.work.available || !m.bots_enabled {
            ui.column()
                .p(space::XL)
                .w_fill()
                .gap(space::SM)
                .children(|ui| {
                    note(ui, I::Alert, tr!("work-require"), ui.theme().warning);
                    if small(ui, tr!("work-to-chat")) {
                        m.work.visible = false;
                    }
                });
            return None;
        }
        if !m.work.loaded && m.work.error.is_empty() {
            d::spinner(ui, d::ICON, tr!("working"));
            return None;
        }
        if !m.work.busy
            && let Some(next) = self.wait.take()
            && m.work.error.is_empty()
        {
            if next == Tab::Detail && (self.id.is_empty() || self.tab == Tab::Repair) {
                self.expanded.clear();
                self.context_open = false;
                self.id = m.work.submitted.take().unwrap_or_default();
            }
            if self.tab == Tab::Edit && next == Tab::Rules {
                ui.toast(tr!("work-saved")).icon(I::Check);
                self.query.clear();
                self.filter = 0;
            } else if self.deleting {
                ui.toast(tr!("work-deleted")).icon(I::Check);
            }
            if next.is_root() {
                self.root = next;
            }
            self.tab = next;
            self.error.clear();
        }
        let tab = self.tab;
        if !m.work.busy
            && !ui.is_dialog_open(CONFIRM)
            && ui.key_pressed(cpui::Key::Escape)
            && ui.input().preedit.is_empty()
        {
            if !m.work.error.is_empty() || !self.error.is_empty() {
                m.work.error.clear();
                self.error.clear();
            } else if !tab.is_root() {
                self.back(m);
            } else if self.history.is_some() {
                self.back_rules();
            } else if !self.query.is_empty() {
                self.query.clear();
            } else {
                m.work.visible = false;
                m.focus = true;
            }
            ui.request_repaint();
            return None;
        }
        let busy = m.work.busy;
        let theme = ui.theme();
        let compact = ui.available_width() < 560.;
        let inset = if compact { space::LG } else { space::XXL };
        ui.column()
            .fill()
            .max_w(840)
            .px(inset)
            .pt(space::XL)
            .pb(space::LG)
            .gap(space::LG)
            .disabled(busy)
            .children(|ui| {
                let mut back = false;
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if tab == Tab::Tasks && self.history.is_some() {
                            if icon(ui, I::ArrowLeft, tr!("work-back-rules")) {
                                self.back_rules();
                            }
                        } else if !tab.is_root() {
                            back = icon(ui, I::ArrowLeft, tr!("back"));
                        } else if (m.prefs.collapsed
                            || m.prefs.settings.view != crate::workspace::View::Bots
                            || m.bots.is_empty())
                            && icon(ui, I::ArrowLeft, tr!("work-to-chat"))
                        {
                            m.work.visible = false;
                            m.focus = true;
                        }
                        ui.text(if tab == Tab::Tasks && self.history.is_some() {
                            tr!("work-history")
                        } else {
                            self.title()
                        })
                        .type_style(d::TITLE)
                        .font_semibold()
                        .truncate();
                        if tab.is_root() {
                            self.toolbar(ui, m);
                        } else {
                            ui.spacer();
                        }
                        if busy {
                            d::spinner(ui, d::ICON, tr!("working"));
                        }
                    });
                if self.tab != tab {
                    return;
                }
                if back {
                    self.back(m);
                    ui.request_repaint();
                    return;
                }
                if !m.work.error.is_empty() || !self.error.is_empty() {
                    let msg = if m.work.error.is_empty() {
                        self.error.clone()
                    } else {
                        m.work.error.clone()
                    };
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::XS)
                        .children(|ui| {
                            note(ui, I::Alert, &msg, theme.danger);
                            if icon(ui, I::Close, tr!("work-hide-error")) {
                                self.error.clear();
                                m.work.error.clear();
                                if !m.work.loaded {
                                    m.refresh_work()
                                }
                            }
                        });
                }
                if tab.is_root() {
                    self.filters(ui, m);
                    if self.tab != tab {
                        return;
                    }
                }
                let scroll_key = if tab.is_root() {
                    self.history.as_ref().map(|(id, _)| id.clone())
                } else {
                    Some(self.id.clone())
                };
                let view = (tab, scroll_key);
                ui.key(&view, |ui| {
                    let (_, area) = panel_scroll(ui)
                        .h_fill()
                        .scrollbar(cpui::Scrollbar::Scroll)
                        .children_with_response(|ui| {
                            crate::motion::page(ui, "work-body")
                                .w_fill()
                                .gap(space::LG)
                                .pb(space::LG)
                                .children(|ui| match tab {
                                    Tab::Rules | Tab::Remove | Tab::Run => self.rules(ui, m),
                                    Tab::New => self.new_rule(ui, m),
                                    Tab::Edit => self.edit(ui, m),
                                    Tab::Inbox | Tab::Tasks => self.tasks(ui, m),
                                    Tab::Detail | Tab::Transfer | Tab::Repair => self.detail(ui, m),
                                    Tab::Diff => self.patch_preview(ui, m),
                                })
                        });
                    if self.previous_view.as_ref() != Some(&view) {
                        ui.set_scroll_offset(
                            &area,
                            self.offsets.get(&view).copied().unwrap_or_default(),
                        );
                        self.previous_view = Some(view.clone());
                    } else {
                        self.offsets.insert(view.clone(), ui.scroll_offset(&area));
                    }
                });
                if !matches!(tab, Tab::Detail | Tab::Inbox | Tab::Tasks | Tab::Rules) {
                    ui.separator();
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            if tab == Tab::New {
                                self.propose(ui, m);
                                return;
                            }
                            if tab == Tab::Edit {
                                hint(
                                    ui,
                                    if self.draft.paused {
                                        tr!("work-paused-save")
                                    } else if self.draft.trigger == Trigger::Manual {
                                        tr!("work-run-cost")
                                    } else {
                                        tr!("work-cost")
                                    },
                                );
                            } else {
                                ui.spacer();
                            }
                            if ui
                                .button(if self.has_draft() {
                                    tr!("work-later")
                                } else {
                                    tr!("cancel")
                                })
                                .ghost()
                                .clicked()
                            {
                                if self.has_draft() {
                                    self.edit_from = None;
                                }
                                self.back(m);
                                return;
                            }
                            self.confirm(ui, m, tab);
                        });
                }
            });
        if self.tab != tab {
            self.error.clear();
            m.work.error.clear();
            ui.request_repaint();
        }
        if let Some(review) = self.reviewing {
            ui.dialog(CONFIRM).title(review.name()).children(|ui| {
                let height = (ui.window_size().1 as i32 - 230).clamp(120, 490);
                panel_scroll(ui).max_h(height).children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(space::MD)
                        .children(|ui| self.review(ui, m, review));
                });
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if review == Tab::Run {
                            hint(ui, tr!("work-run-cost"));
                        } else {
                            ui.spacer();
                        }
                        if ui.button(tr!("cancel")).ghost().clicked() {
                            ui.close_dialog(CONFIRM);
                        }
                        self.confirm(ui, m, review);
                        if self.pending.is_some() {
                            ui.close_dialog(CONFIRM);
                        }
                    });
            });
            if !ui.is_dialog_open(CONFIRM) {
                self.reviewing = None;
            }
        }
        if let Some((action, next)) = self.pending.take() {
            self.deleting = matches!(action, Action::Delete { .. });
            m.work.error.clear();
            m.work.busy = m.submit(Command::Work {
                action: Box::new(action),
            });
            if m.work.busy {
                self.wait = Some(next)
            } else {
                m.work.error = m.error.clone()
            }
        }
        if let Some(cmd) = self.patch.take() {
            if matches!(&cmd, Command::WorkDiff { apply: None, .. }) {
                m.work.diff = None;
            }
            m.work.busy = m.submit(cmd);
            if m.work.busy {
                m.work.error.clear()
            } else {
                m.work.error = m.error.clone()
            }
        }
        if let Some(id) = self.stop.take() {
            m.interrupt_session(id)
        }
        self.jump.take()
    }

    fn diff<'a>(&self, m: &'a Model) -> Option<&'a serde_json::Value> {
        m.work
            .diff
            .as_ref()
            .filter(|(key, i, _)| key == &self.id && *i == self.step)
            .map(|(_, _, data)| data)
    }
    fn confirm(&mut self, ui: &mut Ui, m: &Model, tab: Tab) {
        // Unrelated task progress must not invalidate an automation edit.
        let unchanged = matches!(tab, Tab::Edit | Tab::Run | Tab::Remove)
            && self
                .original
                .as_ref()
                .is_some_and(|original| m.work.board.rules.iter().any(|r| r == original));
        let revision = if unchanged || (self.draft.id.is_empty() && tab == Tab::Edit) {
            m.work.board.revision
        } else {
            self.revision
        };
        match tab {
            Tab::Diff => {
                if let Some(v) = self.diff(m)
                    && v["patch"].as_str().is_some_and(|s| !s.is_empty())
                    && let Some(token) = v["token"].as_str()
                    && ui.button(tr!("work-apply")).primary().small().clicked()
                {
                    self.patch = Some(Command::WorkDiff {
                        task: self.id.clone(),
                        index: self.step,
                        apply: Some(token.into()),
                    })
                }
            }
            Tab::Edit => {
                let manual = self.draft.trigger == Trigger::Manual;
                if ui
                    .button(if self.draft.paused {
                        tr!("work-save-off")
                    } else if manual {
                        tr!("work-confirm")
                    } else {
                        tr!("save")
                    })
                    .primary()
                    .clicked()
                {
                    self.error.clear();
                    if form::validate(&self.draft, m).any() {
                        self.check_fields = true;
                        self.locate_error = true;
                        if self.draft.outbound && !m.work.board.outbound {
                            self.advanced = true;
                        }
                        ui.request_repaint();
                        return;
                    }
                    if manual {
                        self.id.clear()
                    }
                    self.send(
                        Action::Save {
                            revision,
                            rule: self.draft.clone(),
                        },
                        if manual { Tab::Detail } else { Tab::Rules },
                    );
                }
            }
            Tab::Remove => {
                if d::confirm_removal(ui, tr!("delete"), false) {
                    self.send(
                        Action::Delete {
                            revision,
                            id: self.draft.id.clone(),
                        },
                        Tab::Rules,
                    )
                }
            }
            Tab::Run => {
                if ui.button(tr!("work-confirm")).small().primary().clicked() {
                    self.id.clear();
                    self.send(
                        Action::Run {
                            revision,
                            id: self.draft.id.clone(),
                        },
                        Tab::Detail,
                    )
                }
            }
            Tab::Transfer | Tab::Repair => {
                let Some(task) = m.work.board.tasks.iter().find(|t| t.id == self.id) else {
                    return;
                };
                let Some(run) = task.runs.get(self.step) else {
                    return;
                };
                let label = if tab == Tab::Repair {
                    tr!("work-repair").to_owned()
                } else if self.take_over {
                    tr!("work-take-pause").to_owned()
                } else if !self.target.is_empty() {
                    tr!("work-give", name = owner(m, &self.target))
                } else {
                    tr!("work-transfer").to_owned()
                };
                let invalid = if tab == Tab::Repair {
                    self.target.is_empty()
                        || self.note.trim().is_empty()
                        || task.repair_context(self.step, &self.also).is_none()
                } else {
                    task.dependent_started(self.step)
                        || (self.target.is_empty() && (!self.take_over || run.step.bot.is_empty()))
                };
                if ui.button(label).primary().disabled(invalid).clicked() {
                    let change = if tab == Tab::Transfer {
                        Change::Transfer {
                            index: self.step,
                            bot: self.target.clone(),
                            note: self.note.clone(),
                        }
                    } else {
                        Change::RepairStep {
                            index: self.step,
                            also: self.also.clone(),
                            include_edits: self.include_edits,
                            bot: self.target.clone(),
                            prompt: self.note.clone(),
                        }
                    };
                    self.send(
                        Action::Update {
                            revision,
                            id: self.id.clone(),
                            change,
                        },
                        Tab::Detail,
                    )
                }
            }
            _ => (),
        }
    }

    fn back(&mut self, m: &mut Model) {
        self.error.clear();
        m.work.error.clear();
        match self.tab {
            Tab::Transfer | Tab::Repair | Tab::Diff => self.tab = Tab::Detail,
            Tab::Edit if self.edit_from == Some(Tab::New) => {
                self.edit_from = None;
                self.tab = Tab::New;
            }
            Tab::Edit if self.edit_from == Some(Tab::Detail) => {
                self.edit_from = None;
                self.tab = Tab::Detail;
            }
            Tab::New | Tab::Edit => {
                let root = self.root;
                let query = std::mem::take(&mut self.query);
                let filter = self.filter;
                let history = self.history.take();
                let scope = self.scope_bot.take();
                let rule_filters = self.rule_filters.take();
                let offsets = std::mem::take(&mut self.offsets);
                let previous = std::mem::take(self);
                if previous.has_draft() {
                    m.work.park(previous);
                }
                self.open(m, root, String::new());
                self.query = query;
                self.filter = filter;
                self.history = history;
                self.scope_bot = scope;
                self.rule_filters = rule_filters;
                self.offsets = offsets;
            }
            _ => self.tab = self.root,
        }
    }

    fn has_draft(&self) -> bool {
        match self.tab {
            Tab::New => !self.request.trim().is_empty(),
            Tab::Edit => self.original.as_ref().map_or_else(
                || {
                    !self.draft.name.is_empty()
                        || self.draft.steps.len() > 1
                        || self.draft.steps.iter().any(|s| !s.prompt.is_empty())
                },
                |old| old != &self.draft,
            ),
            _ => false,
        }
    }

    fn review(&self, ui: &mut Ui, m: &Model, tab: Tab) {
        ui.text(&self.draft.name)
            .w_fill()
            .type_style(d::SECTION)
            .font_semibold();
        if tab == Tab::Remove {
            note(ui, I::Trash, tr!("work-delete-help"), ui.theme().danger);
            return;
        }
        if tab == Tab::Run && self.draft.paused {
            note(ui, I::Pause, tr!("work-run-anyway"), ui.theme().warning);
        }
        for step in &self.draft.steps {
            ui.column()
                .w_fill()
                .gap(space::SM)
                .bordered()
                .rounded(d::radius::PANEL)
                .p(space::LG)
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            list::portrait(ui, m, &step.bot);
                            ui.text(owner(m, &step.bot))
                                .font_medium()
                                .w_fill()
                                .truncate();
                            ui.text(form::mode(step.mode))
                                .type_style(d::CAPTION)
                                .muted();
                        });
                    hint(ui, &step.folder);
                    ui.text(&step.prompt).type_style(d::BODY).w_fill();
                });
        }
    }

    fn patch_preview(&self, ui: &mut Ui, m: &Model) {
        let Some(v) = self.diff(m) else { return };
        let t = ui.theme();
        if v["applied"] == true {
            note(ui, I::Check, tr!("work-applied"), t.success);
            return;
        }
        ui.text(v["destination"].as_str().unwrap_or_default())
            .w_fill()
            .font_medium();
        let patch = v["patch"].as_str().unwrap_or_default();
        if patch.is_empty() {
            hint(ui, tr!("work-diff-none"));
            return;
        }
        note(ui, I::GitCompare, tr!("work-diff-hint"), t.accent);
        ui.column()
            .w_fill()
            .rounded(d::radius::ROW)
            .bg(t.muted)
            .p(space::MD)
            .children(|ui| {
                ui.text(patch).type_style(d::CODE).w_fill().selectable();
            });
    }
}

impl Tab {
    fn is_root(self) -> bool {
        matches!(self, Self::Inbox | Self::Tasks | Self::Rules)
    }
}

pub(super) fn enter(ui: &mut Ui, m: &mut Model, tab: Tab, text: String, bot: Option<String>) {
    if ui.is_dialog_open(DIALOG) {
        ui.close_dialog(DIALOG);
    }
    if let Some(old) = m.work.panel.take()
        && old.wait.is_none()
        && old.has_draft()
    {
        m.work.park(*old);
    }
    let mut panel = Box::<Panel>::default();
    if let Some(id) = bot {
        panel.create_for(m, &id);
    } else {
        panel.open(m, tab, text);
    }
    m.work.visible = true;
    m.work.panel = Some(panel);
    m.work.return_session = None;
    ui.request_repaint();
}

pub(crate) fn page(ui: &mut Ui, m: &mut Model) {
    let Some(mut panel) = m.work.panel.take() else {
        m.work.visible = false;
        return;
    };
    let t = ui.theme();
    let jump = ui
        .column()
        .fill()
        .items_center()
        .bg(t.background)
        .rounded(d::radius::PANEL)
        .children(|ui| panel.show(ui, m));
    if let Some(id) = jump {
        panel.previous_view = None;
        m.work.return_session = Some(id.clone());
        m.select(id);
        ui.request_repaint();
    }
    m.work.panel = Some(panel);
}
