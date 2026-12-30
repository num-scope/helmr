use super::*;
use cpui::Color;

pub(super) fn row_button(
    ui: &mut Ui,
    height: i32,
    label: &str,
    description: &str,
) -> cpui::Response {
    let mut theme = ui.theme();
    theme.control_height = height as f32;
    ui.with_theme(theme, |ui| {
        ui.button("")
            .w_fill()
            .ghost()
            .aria_label(label)
            .aria_description(description)
            .response()
    })
}

pub(super) fn mark(ui: &mut Ui, glyph: I, color: Color, side: i32) {
    ui.column()
        .size(side, side)
        .items_center()
        .justify_center()
        .bg(color.alpha(0.10))
        .rounded(d::radius::ROW)
        .children(|ui| {
            ui.icon(glyph)
                .size(if side > 32 { 19 } else { d::ICON })
                .text_color(color);
        });
}

pub(super) fn section(ui: &mut Ui, glyph: I, label: &str) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            ui.icon(glyph).size(d::ICON).text_color(t.muted_foreground);
            ui.text(label).type_style(d::CONTROL).font_semibold();
        });
}

pub(super) fn note(ui: &mut Ui, glyph: I, text: &str, color: Color) {
    ui.row()
        .w_fill()
        .gap(space::SM)
        .p(space::MD)
        .rounded(d::radius::ROW)
        .bg(color.alpha(0.075))
        .children(|ui| {
            ui.icon(glyph).size(d::ICON).text_color(color);
            ui.text(text).type_style(d::LABEL).w_fill();
        });
}

pub(super) fn portrait(ui: &mut Ui, m: &Model, id: &str) {
    if let Some(bot) = m.bots.iter().find(|b| b.id == id) {
        avatar(ui, bot, d::ROW)
    } else {
        mark(ui, I::User, ui.theme().muted_foreground, d::ROW)
    }
}

pub(super) fn status(ui: &mut Ui, state: Phase, paused: bool) {
    let t = ui.theme();
    let (label, color) = if paused {
        (tr!("paused"), t.muted_foreground)
    } else {
        (
            phase(state),
            match state {
                Phase::Done => t.success,
                Phase::Running | Phase::Preparing => t.accent,
                Phase::Waiting => t.warning,
                Phase::Failed => t.danger,
                _ => t.muted_foreground,
            },
        )
    };
    ui.row()
        .items_center()
        .gap(space::XS)
        .px(space::SM)
        .py(space::XXS)
        .rounded_full()
        .bg(color.alpha(0.09))
        .children(|ui| {
            if !paused && matches!(state, Phase::Running | Phase::Preparing) {
                d::spinner(ui, 12, label);
            } else {
                ui.column()
                    .size(6, 6)
                    .rounded_full()
                    .bg(color)
                    .children(|_| {});
            }
            ui.text(label).type_style(d::CAPTION).font_medium();
        });
}

pub(super) fn trigger_icon(kind: Trigger) -> I {
    match kind {
        Trigger::Schedule => I::Calendar,
        Trigger::Patrol => I::ShieldCheck,
        Trigger::Failure => I::Alert,
        Trigger::Review => I::FileSearch,
        Trigger::Commit => I::GitCommit,
        Trigger::File => I::FileDiff,
        Trigger::Webhook => I::Link,
        Trigger::Finished => I::GitMerge,
        Trigger::Reconnect => I::Refresh,
        Trigger::Manual => I::Play,
    }
}

pub(super) fn empty(ui: &mut Ui, glyph: I, title: &str, body: &str) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .py(space::XXL)
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            mark(ui, glyph, t.accent, 44);
            ui.text(title).type_style(d::SECTION).font_medium();
            ui.text(body).type_style(d::LABEL).muted();
        });
}

pub(in crate::bot) fn blocked_owner(m: &Model, r: &Rule) -> Option<(usize, String)> {
    r.steps
        .iter()
        .enumerate()
        .find_map(|(i, s)| match m.bots.iter().find(|b| b.id == s.bot) {
            Some(b) if b.paused => Some((
                i,
                tr!("work-owner-off", step = i + 1, name = b.name.as_str()),
            )),
            Some(_) => None,
            None => Some((i, tr!("work-owner-gone", step = i + 1))),
        })
}

pub(in crate::bot) fn once_status(m: &Model, r: &Rule) -> Option<&'static str> {
    if !r.timed() || !r.schedule.trim().starts_with("ONCE ") {
        return None;
    }
    match r.next_after(form::now()) {
        Ok(None)
            if !r.id.is_empty()
                && m.work.board.tasks.iter().any(|t| {
                    t.rule == r.id
                        && !matches!(t.state(), Phase::Skipped | Phase::Cancelled)
                        && t.source == "Schedule"
                        && format_time(t.at, &r.zone).as_str() >= r.schedule.trim()[5..].trim()
                }) =>
        {
            Some(tr!("work-ran"))
        }
        Ok(None) => Some(tr!("work-expired")),
        Err(_) => Some(tr!("work-next-invalid")),
        _ => None,
    }
}

impl Panel {
    fn draft_title(&self) -> &str {
        if self.tab == Tab::New {
            &self.request
        } else if self.draft.name.trim().is_empty() {
            self.title()
        } else {
            &self.draft.name
        }
    }
    fn in_scope(&self, rule: &Rule) -> bool {
        self.scope_bot
            .as_ref()
            .is_none_or(|id| rule.steps.iter().any(|s| s.bot == *id))
    }
    pub(super) fn back_rules(&mut self) {
        self.history = None;
        self.tab = Tab::Rules;
        self.root = Tab::Rules;
        (self.query, self.filter) = self.rule_filters.take().unwrap_or_default();
    }
    pub(super) fn toolbar(&mut self, ui: &mut Ui, m: &mut Model) {
        let t = ui.theme();
        let count = match self.tab {
            Tab::Rules => m
                .work
                .board
                .rules
                .iter()
                .filter(|r| self.in_scope(r))
                .count(),
            Tab::Inbox => tasks::inbox_count(m),
            _ => 0,
        };
        if count > 0 {
            ui.row()
                .bg(t.muted)
                .px(space::SM)
                .py(space::XXS)
                .rounded_full()
                .children(|ui| {
                    ui.text(count.to_string())
                        .type_style(d::CAPTION)
                        .font_medium()
                        .muted();
                });
        }
        ui.spacer();
        if self.tab == Tab::Rules {
            if ui.button(tr!("work-new")).primary().icon(I::Plus).clicked() {
                if let Some(id) = self.scope_bot.clone() {
                    self.create_for(m, &id);
                } else {
                    self.open(m, Tab::New, String::new());
                }
            }
        } else if self.tab == Tab::Tasks && self.history.is_none() {
            if ui
                .button(tr!("work-plan"))
                .primary()
                .icon(I::Plus)
                .clicked()
            {
                self.draft = plan::default_rule(m);
                self.draft.trigger = Trigger::Manual;
                self.check_fields = false;
                self.guessed = false;
                self.tab = Tab::Edit;
                self.edit_from = None;
                self.original = None;
                self.advanced = false;
                self.custom_path = None;
                self.revision = m.work.board.revision;
            }
        } else if self.tab == Tab::Inbox
            && ui
                .button(tr!("work-manage"))
                .icon(I::Clock)
                .outline()
                .small()
                .clicked()
        {
            self.open(m, Tab::Rules, String::new());
        }
    }

    pub(super) fn filters(&mut self, ui: &mut Ui, m: &mut Model) {
        if let Some(id) = m.work.dismissed.clone().filter(|_| self.tab != Tab::Rules) {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.text(tr!("work-removed")).w_fill().muted();
                    if small(ui, tr!("work-undo")) {
                        self.send(
                            Action::Update {
                                id,
                                revision: m.work.board.revision,
                                change: Change::Restore,
                            },
                            self.tab,
                        );
                    }
                    if icon(ui, I::Close, tr!("work-hide-error")) {
                        m.work.dismissed = None;
                    }
                });
        }
        if m.work.discarded.is_some() {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.text(tr!("work-discarded")).w_fill().muted();
                    if small(ui, tr!("work-undo"))
                        && let Some(saved) = m.work.discarded.take()
                    {
                        m.work.park(*saved);
                        self.draft_index = 0;
                    }
                    if icon(ui, I::Close, tr!("work-hide-error")) {
                        m.work.discarded = None;
                    }
                });
        }
        let count = m.work.saved.len();
        if count > 0 {
            self.draft_index = self.draft_index.min(count - 1);
            let index = count - 1 - self.draft_index;
            let saved = &m.work.saved[index];
            let name = saved.draft_title();
            let mut resume = false;
            let mut discard = false;
            ui.row()
                .w_fill()
                .gap(space::SM)
                .items_center()
                .px(space::MD)
                .py(space::SM)
                .bg_muted()
                .rounded(d::radius::ROW)
                .children(|ui| {
                    if count > 1 {
                        let anchor = ui
                            .button(format!("{}/{}", self.draft_index + 1, count))
                            .small()
                            .outline()
                            .icon_end(I::ChevronDown)
                            .tooltip(tr!("work-drafts"))
                            .response();
                        ui.dropdown_menu(&anchor).children(|ui| {
                            for (i, draft) in m.work.saved.iter().rev().enumerate() {
                                let title =
                                    draft.draft_title().chars().take(30).collect::<String>();
                                if ui
                                    .menu_item(format!("{} · {title}", i + 1))
                                    .checked(i == self.draft_index)
                                    .clicked()
                                {
                                    self.draft_index = i;
                                }
                            }
                        });
                    } else {
                        ui.icon(I::Edit).size(d::STATUS_ICON);
                    }
                    ui.text(format!("{} · {}", tr!("draft"), name))
                        .w_fill()
                        .truncate();
                    resume = small(ui, tr!("keep-editing"));
                    discard = icon(ui, I::Close, tr!("discard-draft"));
                });
            if resume {
                *self = m.work.saved.remove(index);
                return;
            }
            if discard {
                m.work.discarded = Some(Box::new(m.work.saved.remove(index)));
            }
        }
        if self.tab == Tab::Rules
            && let Some(bot) = &self.scope_bot
            && ui
                .button(tr!("work-scope", name = owner(m, bot)))
                .outline()
                .small()
                .icon_end(I::Close)
                .clicked()
        {
            self.scope_bot = None;
        }
        if let Some((_, name)) = &self.history {
            let hit = ui.stack().w_fill().h(d::ROW).children(|ui| {
                let hit = ui
                    .button("")
                    .w_fill()
                    .outline()
                    .aria_label(tr!("work-reset"))
                    .response();
                ui.row()
                    .fill()
                    .px(space::MD)
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        ui.icon(I::History).size(d::STATUS_ICON);
                        ui.text(name).w_fill().type_style(d::LABEL).truncate();
                        ui.icon(I::Close).size(d::STATUS_ICON);
                    });
                hit
            });
            if crate::click(ui, &hit) {
                self.history = None;
            }
        }
        if let Some((id, _)) = &self.history
            && !m.work.board.tasks.iter().any(|t| &t.rule == id)
        {
            return;
        }
        let rules = self.tab == Tab::Rules;
        if (rules && !m.work.board.rules.iter().any(|r| self.in_scope(r)))
            || (self.tab == Tab::Inbox && tasks::inbox_count(m) == 0 && self.query.is_empty())
        {
            return;
        }
        ui.row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                let search = if rules {
                    tr!("work-find-rules")
                } else {
                    tr!("work-find-tasks")
                };
                ui.text_input(&mut self.query)
                    .icon(I::Search)
                    .clearable()
                    .placeholder(search)
                    .aria_label(search)
                    .w_fill();
                if self.tab != Tab::Inbox {
                    let labels: &[&str] = if rules {
                        &[tr!("work-any"), tr!("work-on"), tr!("paused")]
                    } else {
                        &[
                            tr!("work-any"),
                            tr!("in-progress"),
                            tr!("waiting"),
                            tr!("completed"),
                            tr!("failed"),
                            tr!("paused"),
                        ]
                    };
                    let anchor = ui
                        .button(labels.get(self.filter).unwrap_or(&labels[0]))
                        .icon(I::Filter)
                        .icon_end(I::ChevronDown)
                        .outline()
                        .response();
                    ui.dropdown_menu(&anchor).children(|ui| {
                        for (index, label) in labels.iter().enumerate() {
                            if ui.menu_item(label).checked(self.filter == index).clicked() {
                                self.filter = index;
                                self.limit = 24;
                            }
                        }
                    });
                }
            });
    }

    pub(super) fn no_matches(&mut self, ui: &mut Ui) {
        empty(ui, I::Search, tr!("work-none"), tr!("work-adjust"));
        ui.row().w_fill().justify_center().children(|ui| {
            if small(ui, tr!("work-reset")) {
                self.query.clear();
                self.history = None;
                self.filter = 0;
                self.scope_bot = None;
            }
        });
    }

    pub(super) fn rules(&mut self, ui: &mut Ui, m: &mut Model) {
        let mut pick = None;
        let board = &m.work.board;
        if !board.rules.iter().any(|r| self.in_scope(r)) {
            empty(
                ui,
                I::CalendarCheck,
                tr!("work-no-rules"),
                tr!("work-first"),
            );
            self.examples(ui, m);
            return;
        }
        let query = self.query.trim().to_lowercase();
        let t = ui.theme();
        let mut listed = 0;
        ui.column().w_fill().gap(0).children(|ui| {
            for rule in &board.rules {
                if !self.in_scope(rule)
                    || (self.filter == 1 && rule.paused)
                    || (self.filter == 2 && !rule.paused)
                {
                    continue;
                }
                if !query.is_empty()
                    && ![
                        rule.name.as_str(),
                        trigger(rule.trigger),
                        rule.filter.as_str(),
                    ]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
                    && !rule.steps.iter().any(|s| {
                        [owner(m, &s.bot), &s.folder, &s.prompt]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&query))
                    })
                {
                    continue;
                }
                if listed > 0 {
                    ui.separator();
                }
                listed += 1;
                ui.key(&rule.id, |ui| {
                    let step = &rule.steps[0];
                    let mut go = None;
                    let mut enabled = !rule.paused;
                    let blocked = blocked_owner(m, rule);
                    let expired = once_status(m, rule);
                    let mut reschedule = false;
                    let hook_off = rule.trigger == Trigger::Webhook && !board.inbound;
                    let color = if rule.paused {
                        t.muted_foreground
                    } else {
                        match rule.trigger {
                            Trigger::Failure => t.danger,
                            Trigger::Commit | Trigger::Review | Trigger::File => t.success,
                            Trigger::Reconnect | Trigger::Webhook | Trigger::Finished => t.warning,
                            _ => t.accent,
                        }
                    };
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::XS)
                        .py(space::SM)
                        .children(|ui| {
                            let hit = ui.stack().w_fill().h(74).children(|ui| {
                                let hit = row_button(ui, 74, tr!("edit"), &rule.name);
                                ui.row()
                                    .fill()
                                    .items_center()
                                    .px(space::SM)
                                    .gap(space::MD)
                                    .children(|ui| {
                                        mark(ui, trigger_icon(rule.trigger), color, d::NAV_ROW);
                                        ui.column().w_fill().gap(space::XS).children(|ui| {
                                            ui.text(&rule.name)
                                                .type_style(d::CONTROL)
                                                .font_semibold()
                                                .w_fill()
                                                .truncate();
                                            let meta = if rule.steps.len() > 1 {
                                                tr!("steps", count = rule.steps.len())
                                            } else {
                                                crate::folder(&step.folder).to_owned()
                                            };
                                            ui.text(format!(
                                                "{}  ·  {}  ·  {meta}",
                                                trigger(rule.trigger),
                                                owner(m, &step.bot)
                                            ))
                                            .type_style(d::CAPTION)
                                            .muted()
                                            .w_fill()
                                            .truncate();
                                            let when = if let Some((_, msg)) = &blocked {
                                                msg.clone()
                                            } else if let Some(msg) = expired {
                                                msg.to_owned()
                                            } else if hook_off {
                                                tr!("work-hook-off").into()
                                            } else if rule.paused {
                                                tr!("paused").to_owned()
                                            } else if let Some(at) = rule.next {
                                                format!(
                                                    "{}  {}  {}",
                                                    tr!("work-preview"),
                                                    format_time(at, &rule.zone),
                                                    rule.zone
                                                )
                                            } else if rule.trigger == Trigger::Finished {
                                                board
                                                    .rules
                                                    .iter()
                                                    .find(|r| r.id == rule.filter)
                                                    .map(|r| r.name.clone())
                                                    .unwrap_or_default()
                                            } else if rule.trigger == Trigger::Webhook {
                                                format!("/hooks/{}", rule.id)
                                            } else if rule.filter.is_empty() {
                                                tr!("work-listening").into()
                                            } else {
                                                rule.filter.clone()
                                            };
                                            ui.text(&when)
                                                .type_style(d::CAPTION)
                                                .text_color(if blocked.is_some() || hook_off {
                                                    t.warning
                                                } else {
                                                    t.muted_foreground
                                                })
                                                .w_fill()
                                                .truncate();
                                        });
                                    });
                                hit
                            });
                            if crate::click(ui, &hit) {
                                go = Some(Tab::Edit);
                            }
                            ui.tooltip(&hit, format!("{} · {}", tr!("edit"), rule.name));
                            if expired.is_some() {
                                if small(ui, tr!("work-reschedule")) {
                                    reschedule = true;
                                    go = Some(Tab::Edit);
                                }
                            } else {
                                let toggle = if enabled { tr!("pause") } else { tr!("resume") };
                                ui.switch(&mut enabled, "")
                                    .aria_label(toggle)
                                    .tooltip(toggle);
                            }
                            if enabled == rule.paused && hook_off && enabled {
                                go = Some(Tab::Edit);
                            } else if enabled == rule.paused {
                                let mut updated = rule.clone();
                                updated.paused = !enabled;
                                self.send(
                                    Action::Save {
                                        revision: board.revision,
                                        rule: updated,
                                    },
                                    Tab::Rules,
                                );
                            }
                            if let Some((i, msg)) = &blocked {
                                if ui
                                    .button("")
                                    .small()
                                    .ghost()
                                    .icon(I::User)
                                    .aria_label(tr!("work-owner-edit"))
                                    .tooltip(format!("{} · {msg}", tr!("work-owner-edit")))
                                    .clicked()
                                {
                                    if let Some(b) =
                                        m.bots.iter().find(|b| b.id == rule.steps[*i].bot)
                                    {
                                        pick = Some(Intent::Edit(b.clone()));
                                    } else {
                                        go = Some(Tab::Edit);
                                    }
                                }
                            } else if icon(
                                ui,
                                I::Play,
                                if rule.paused {
                                    tr!("work-run-anyway")
                                } else {
                                    tr!("work-run")
                                },
                            ) {
                                go = Some(Tab::Run)
                            }
                            let more = ui
                                .button("")
                                .small()
                                .ghost()
                                .icon(I::More)
                                .aria_label(tr!("work-menu"))
                                .tooltip(tr!("work-menu"))
                                .response();
                            ui.dropdown_menu(&more).children(|ui| {
                                if ui.menu_item(tr!("edit")).icon(I::Edit).clicked() {
                                    go = Some(Tab::Edit)
                                }
                                if ui.menu_item(tr!("work-history")).icon(I::History).clicked() {
                                    self.rule_filters = Some((self.query.clone(), self.filter));
                                    self.history = Some((rule.id.clone(), rule.name.clone()));
                                    self.query.clear();
                                    self.filter = 0;
                                    self.tab = Tab::Tasks;
                                    self.root = Tab::Tasks;
                                }
                                if board.inbound
                                    && rule.trigger == Trigger::Webhook
                                    && ui.menu_item(tr!("copy-path")).icon(I::Copy).clicked()
                                {
                                    ui.copy_text(format!("/hooks/{}", rule.id));
                                    ui.toast(tr!("copied"));
                                }
                                ui.menu_separator();
                                if d::delete_menu_item(ui, tr!("delete"), false) {
                                    go = Some(Tab::Remove)
                                }
                            });
                        });
                    if let Some(tab) = go {
                        if tab == Tab::Edit {
                            self.tab = tab;
                        } else {
                            self.reviewing = Some(tab);
                            ui.open_dialog(CONFIRM);
                        }
                        self.calendar = Default::default();
                        self.original = Some(rule.clone());
                        self.draft = rule.clone();
                        if reschedule {
                            form::reschedule(&mut self.draft);
                        }
                        self.check_fields = false;
                        self.guessed = false;
                        self.edit_from = None;
                        self.request.clear();
                        self.advanced = rule.changed_only || rule.queue || rule.outbound;
                        self.custom_path = None;
                        self.revision = board.revision;
                    }
                });
            }
        });
        if pick.is_some() {
            m.bot_pick = pick;
        }
        if listed == 0 {
            self.no_matches(ui);
        }
    }
}
