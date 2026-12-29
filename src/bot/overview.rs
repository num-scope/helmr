use super::*;
use crate::sidebar;
use std::collections::HashMap;

pub(super) fn sessions(m: &Model) -> HashMap<&str, Vec<&Summary>> {
    let mut map = HashMap::<_, Vec<_>>::new();
    for s in m.summaries.values() {
        if s.status != Status::Closed
            && let Some(id) = s.bot_id.as_deref()
        {
            map.entry(id).or_default().push(s);
        }
    }
    for list in map.values_mut() {
        list.sort_by_key(|s| {
            (
                crate::group(s, &m.prefs),
                std::cmp::Reverse(s.updated_at),
                &s.id,
            )
        });
    }
    map
}

pub(super) fn workload(jobs: &[&Summary]) -> Option<String> {
    let waiting = jobs.iter().filter(|s| s.status == Status::Blocked).count();
    let running = jobs.iter().filter(|s| s.status == Status::Working).count();
    let mut parts = Vec::new();
    if waiting > 0 {
        parts.push(tr!("bot-waiting-count", count = waiting));
    }
    if running > 0 {
        parts.push(tr!("bot-working-count", count = running));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub(crate) fn avatar(ui: &mut Ui, bot: &Preset, size: i32) {
    if let Some(portrait) = crew::find(&bot.avatar) {
        portrait.draw(ui, size);
        return;
    }
    let t = ui.theme();
    ui.column()
        .size(size, size)
        .items_center()
        .justify_center()
        .rounded(d::radius::ROW)
        .bg(t.accent.alpha(0.09))
        .overflow_hidden()
        .children(|ui| {
            if bot.avatar.is_empty() {
                match crate::agent::icon(&bot.provider, t.is_dark()) {
                    cpui::IconSource::Bitmap(b) => {
                        let side = size - space::MD;
                        ui.image(&b).size(side, side);
                    }
                    _ => {
                        ui.icon(I::Cpu).size(d::ICON).text_color(t.accent);
                    }
                }
            } else {
                ui.text(&bot.avatar)
                    .type_style(if bot.avatar.chars().count() == 1 {
                        d::SECTION
                    } else {
                        d::CAPTION
                    })
                    .font_medium()
                    .text_color(t.accent);
            }
        });
}

pub(super) fn actions(ui: &mut Ui, bot: &Preset) -> Option<Intent> {
    let mut action = None;
    if ui.menu_item(tr!("open-main-chat")).icon(I::Home).clicked() {
        action = Some(Intent::Home(bot.clone()));
    }
    if ui
        .menu_item(tr!("new-task"))
        .icon(I::Plus)
        .disabled(bot.paused)
        .clicked()
    {
        action = Some(Intent::Task(bot.clone()));
    }
    if ui.menu_item(tr!("view-tasks")).icon(I::Checklist).clicked() {
        action = Some(Intent::Jobs(bot.clone()));
    }
    ui.menu_separator();
    if ui.menu_item(tr!("edit-bot")).icon(I::Edit).clicked() {
        action = Some(Intent::Edit(bot.clone()));
    }
    let more = manage(ui, bot);
    action.or(more)
}

fn manage(ui: &mut Ui, bot: &Preset) -> Option<Intent> {
    let mut action = None;
    if ui
        .menu_item(if bot.paused {
            tr!("resume-bot")
        } else {
            tr!("pause-bot")
        })
        .icon(if bot.paused { I::Play } else { I::Pause })
        .clicked()
    {
        action = Some(Intent::Toggle(bot.clone()));
    }
    ui.menu_separator();
    if d::delete_menu_item(ui, tr!("delete-bot"), false) {
        action = Some(Intent::Remove(bot.clone()));
    }
    action
}

pub(super) fn task_row(
    ui: &mut Ui,
    m: &Model,
    s: &Summary,
    in_dialog: Option<&Preset>,
) -> cpui::Response {
    let compact = in_dialog.is_none();
    let show_context = in_dialog.is_some_and(|b| b.folder != s.cwd || b.provider != s.provider);
    let t = ui.theme();
    let selected = m.prefs.selected == s.id;
    let focus = crate::motion::state(ui, ("task", &s.id), selected);
    let narrow = d::narrow_sidebar(ui);
    let avatar_size = if narrow { d::SMALL_CONTROL } else { d::ROW };
    let inset = d::SIDEBAR_LABEL_INSET + avatar_size - d::STATUS_ICON;
    let (_, r) = ui
        .row()
        .w_fill()
        .h(if show_context {
            d::DETAIL_ROW
        } else if compact {
            d::ROW
        } else {
            d::NAV_ROW
        })
        .pl(if compact { inset } else { space::SM })
        .pr(if compact {
            d::SIDEBAR_ICON_INSET
        } else {
            space::SM
        })
        .items_center()
        .gap(space::SM)
        .rounded(d::radius::ROW)
        .bg(t.accent.alpha(0.10 * focus))
        .hover(|v| v.bg(t.accent.alpha(0.08)))
        .children_with_response(|ui| {
            let level = crate::group(s, &m.prefs);
            if level < 4 {
                sidebar::compact_status(ui, level);
            } else {
                ui.icon(if s.bot_home {
                    I::Home
                } else {
                    I::MessageSquare
                })
                .size(d::STATUS_ICON)
                .text_color(t.muted_foreground);
            }
            ui.column().gap(space::XXS).w_fill().children(|ui| {
                ui.text(if s.bot_home {
                    tr!("main-chat")
                } else {
                    crate::session_title(s)
                })
                .w_fill()
                .truncate()
                .type_style(d::LABEL);
                if show_context {
                    ui.text(format!(
                        "{} · {}",
                        m.prefs.workspace.agent_label(&s.cwd),
                        provider_name(&s.provider)
                    ))
                    .type_style(d::CAPTION)
                    .w_fill()
                    .truncate()
                    .muted();
                }
            });
            if !compact || ui.available_width() > d::SIDEBAR_MIN as f32 {
                ui.text(sidebar::age(s.updated_at))
                    .type_style(d::CAPTION)
                    .muted();
            }
        });
    r
}

#[derive(Default)]
pub(super) struct ResultSearch {
    pub query: String,
    pub(super) cursor: Option<usize>,
    count: usize,
    activate: bool,
    moved: bool,
    composing: bool,
}
impl ResultSearch {
    pub fn input(&mut self, ui: &mut Ui, name: &str, placeholder: &str) {
        let field = ui
            .text_input(&mut self.query)
            .icon(I::Search)
            .w_fill()
            .placeholder(placeholder)
            .aria_label(name)
            .clearable()
            .autofocus()
            .response();
        let ime = !ui.input().preedit.is_empty();
        let keyboard = field.focused() && !self.composing && !ime;
        self.composing = ime;
        self.activate = false;
        self.moved = false;
        if field.changed() {
            self.cursor = (!self.query.trim().is_empty()).then_some(0);
            self.moved = true;
        } else if keyboard && self.count > 0 {
            let n = self.count;
            if ui.take_key(cpui::Key::Down) {
                self.cursor = Some(self.cursor.map_or(0, |i| (i + 1) % n));
                self.moved = true;
            } else if ui.take_key(cpui::Key::Up) {
                self.cursor = Some(self.cursor.map_or(n - 1, |i| (i + n - 1) % n));
                self.moved = true;
            }
            self.activate =
                self.cursor.is_some() && (field.submitted() || ui.take_key(cpui::Key::Enter));
        }
        self.count = 0;
    }
    pub fn next(&mut self) -> bool {
        let active = self.cursor == Some(self.count);
        self.count += 1;
        active
    }
    pub fn picked(&self, ui: &mut Ui, row: &cpui::Response, active: bool) -> bool {
        if active && self.moved {
            ui.scroll_into_view(row);
        }
        crate::click(ui, row) || (active && self.activate)
    }
}

pub(super) fn directory(
    ui: &mut Ui,
    m: &Model,
    search: &mut ResultSearch,
    pick: bool,
) -> Option<Intent> {
    let mut action = None;
    let t = ui.theme();
    ui.row()
        .w_fill()
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            search.input(ui, tr!("search-bots"), tr!("bot-search-placeholder"));
            if ui
                .button(tr!("templates"))
                .small()
                .ghost()
                .icon(I::Layers)
                .clicked()
            {
                action = Some(Intent::Templates);
            }
            if ui
                .button(tr!("new-bot"))
                .primary()
                .icon(I::Plus)
                .small()
                .clicked()
            {
                action = Some(Intent::Edit(Preset::default()));
            }
        });
    let query = search.query.to_lowercase();
    let mut matches = m
        .bots
        .iter()
        .filter(|b| {
            if pick && (b.paused || check(b, m).is_err()) {
                return false;
            }
            let text = format!("{} {} {}", b.name, b.group, editor::summary(m, b)).to_lowercase();
            query.split_whitespace().all(|q| text.contains(q))
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|b| (&b.group, &b.name));
    if matches.is_empty() {
        ui.text(if m.bots.is_empty() {
            tr!("no-bots-yet")
        } else if pick && query.is_empty() {
            tr!("bot-list-unavailable")
        } else {
            tr!("no-matching-bots")
        })
        .muted()
        .type_style(d::LABEL);
    }
    let by_bot = sessions(m);
    let height = list_height(ui);
    panel_scroll(ui).max_h(height).children(|ui| {
        for group in matches.chunk_by(|a, b| a.group == b.group) {
            if !group[0].group.is_empty() {
                ui.text(&group[0].group).muted().type_style(d::CAPTION);
            }
            for &bot in group {
                ui.key(&bot.id, |ui| {
                    let active = search.next();
                    let focus = crate::motion::state(ui, "active", active);
                    let mut clicked = false;
                    let (open, row) = ui
                        .row()
                        .w_fill()
                        .h(d::DETAIL_ROW)
                        .px(space::SM)
                        .gap(space::SM)
                        .items_center()
                        .rounded(d::radius::ROW)
                        .bg(t.accent.alpha(0.10 * focus))
                        .hover(|s| s.bg(t.foreground.alpha(0.05)))
                        .children_with_response(|ui| {
                            avatar(ui, bot, d::ROW);
                            ui.column().w_fill().gap(space::XXS).children(|ui| {
                                ui.text(&bot.name)
                                    .w_fill()
                                    .truncate()
                                    .type_style(d::CONTROL)
                                    .font_medium();
                                ui.text(editor::summary(m, bot))
                                    .type_style(d::CAPTION)
                                    .w_fill()
                                    .truncate()
                                    .muted();
                            });
                            if let Some(jobs) = by_bot.get(bot.id.as_str())
                                && let Some(job) =
                                    jobs.first().filter(|j| crate::group(j, &m.prefs) < 4)
                            {
                                sidebar::compact_status(ui, crate::group(job, &m.prefs));
                            }
                            if pick
                                && let Some(activity) =
                                    by_bot.get(bot.id.as_str()).and_then(|jobs| workload(jobs))
                            {
                                ui.text(activity).type_style(d::CAPTION).muted();
                            } else if bot.paused || bot.every_minutes > 0 {
                                let status = if bot.paused {
                                    tr!("paused")
                                } else if bot.last_error.is_some() {
                                    tr!("task-failed")
                                } else {
                                    editor::interval(bot)
                                };
                                ui.text(status).type_style(d::CAPTION).muted();
                            }
                            if pick {
                                if m.delegate_target()
                                    .map(|d| &d.bot)
                                    .or_else(|| m.choice())
                                    .is_some_and(|b| b.id == bot.id)
                                {
                                    ui.icon(I::Check).size(d::ICON).text_color(t.accent);
                                }
                                return false;
                            }
                            if icon(ui, I::Checklist, tr!("view-chats-and-tasks")) {
                                action = Some(Intent::Jobs(bot.clone()));
                                clicked = true;
                            }
                            let menu = crate::icon_button(ui, I::More, tr!("bot-actions"));
                            ui.dropdown_menu(&menu)
                                .align(cpui::Align::End)
                                .children(|ui| {
                                    if let Some(intent) = actions(ui, bot) {
                                        action = Some(intent);
                                    }
                                })
                                .is_some()
                        });
                    if !clicked && !open && search.picked(ui, &row, active) {
                        action = Some(if pick {
                            Intent::Use(bot.clone())
                        } else {
                            Intent::Edit(bot.clone())
                        });
                    }
                });
            }
        }
    });
    action
}

pub(super) fn jobs(ui: &mut Ui, m: &Model, bot: &Preset) -> Option<Intent> {
    let mut action = None;
    let t = ui.theme();
    ui.row()
        .w_fill()
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            avatar(ui, bot, d::SIDEBAR_HEADER);
            ui.column().w_fill().gap(space::XS).children(|ui| {
                ui.text(&bot.name)
                    .w_fill()
                    .truncate()
                    .type_style(d::SECTION)
                    .font_medium();
                let detail = editor::summary(m, bot);
                ui.text(&detail)
                    .w_fill()
                    .truncate()
                    .type_style(d::CAPTION)
                    .muted();
            });
            if ui
                .button(tr!("new-task"))
                .icon(I::Plus)
                .small()
                .primary()
                .disabled(bot.paused)
                .clicked()
            {
                action = Some(Intent::Task(bot.clone()));
            }
            if icon(ui, I::Edit, tr!("edit-bot")) {
                action = Some(Intent::Edit(bot.clone()));
            }
            let menu = crate::icon_button(ui, I::More, tr!("bot-actions"));
            ui.dropdown_menu(&menu)
                .align(cpui::Align::End)
                .children(|ui| {
                    if let Some(i) = manage(ui, bot) {
                        action = Some(i);
                    }
                });
        });
    let mut tasks = sessions(m).remove(bot.id.as_str()).unwrap_or_default();
    let main = tasks
        .iter()
        .position(|s| s.bot_home)
        .map(|i| tasks.remove(i));
    let height = (list_height(ui) - d::DETAIL_ROW).max(d::DETAIL_ROW * 2);
    panel_scroll(ui).max_h(height).children(|ui| {
        if let Some(session) = main {
            let row = task_row(ui, m, session, Some(bot));
            if crate::click(ui, &row) {
                action = Some(Intent::Jump(session.id.clone()));
            }
        } else if ui
            .button(tr!("open-main-chat"))
            .icon(I::Home)
            .outline()
            .w_fill()
            .disabled(bot.paused)
            .clicked()
        {
            action = Some(Intent::Home(bot.clone()));
        }
        if tasks.is_empty() {
            ui.row()
                .w_fill()
                .h(d::DETAIL_ROW)
                .items_center()
                .justify_center()
                .children(|ui| {
                    ui.text(tr!("no-separate-tasks-yet"))
                        .type_style(d::LABEL)
                        .muted();
                });
        }
        for group in tasks.chunk_by(|a, b| crate::group(a, &m.prefs) == crate::group(b, &m.prefs)) {
            let level = crate::group(group[0], &m.prefs);
            let title = [
                tr!("needs-attention"),
                tr!("in-progress"),
                tr!("failed"),
                tr!("completed"),
                tr!("idle"),
            ][level];
            ui.row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .px(space::SM)
                .items_center()
                .children(|ui| {
                    ui.text(format!("{title}  {}", group.len()))
                        .type_style(d::CAPTION)
                        .muted();
                });
            for s in group {
                let row = task_row(ui, m, s, Some(bot));
                if crate::click(ui, &row) {
                    action = Some(Intent::Jump(s.id.clone()));
                }
            }
        }
    });
    if bot.every_minutes > 0 || bot.paused || bot.last_error.is_some() {
        ui.column()
            .w_fill()
            .gap(space::XS)
            .p(space::MD)
            .bg(t.muted)
            .rounded(d::radius::ROW)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        ui.icon(if bot.paused { I::Pause } else { I::Repeat })
                            .size(d::ICON)
                            .text_color(t.muted_foreground);
                        ui.text(editor::activity(bot))
                            .w_fill()
                            .truncate()
                            .type_style(d::LABEL);
                        if bot.paused && ui.button(tr!("resume")).small().outline().clicked() {
                            action = Some(Intent::Toggle(bot.clone()));
                        }
                    });
                if bot.every_minutes > 0 {
                    ui.text(bot.task.lines().next().unwrap_or_default())
                        .w_fill()
                        .truncate()
                        .muted()
                        .type_style(d::CAPTION);
                }
                if let Some(err) = &bot.last_error {
                    ui.text(err)
                        .w_fill()
                        .type_style(d::CAPTION)
                        .text_color(t.danger);
                }
            });
    }
    action
}
