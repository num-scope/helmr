use super::*;
use form::{owners, pick, prompt};
fn waiting(m: &Model, run: &Run) -> bool {
    run.state == Phase::Waiting
        || m.summaries
            .get(&run.session)
            .is_some_and(|s| s.status == Status::Blocked)
}
fn pending(m: &Model, task: &Task) -> bool {
    task.attention || task.runs.iter().any(|r| waiting(m, r))
}
fn independent(m: &Model) -> impl Iterator<Item = &Summary> {
    let managed = m
        .work
        .board
        .tasks
        .iter()
        .flat_map(|t| &t.runs)
        .flat_map(|r| {
            std::iter::once(&r.session).chain(r.previous.iter().filter(|id| {
                !m.summaries
                    .get(*id)
                    .is_some_and(|s| s.status == Status::Blocked)
            }))
        })
        .collect::<HashSet<_>>();
    m.summaries.values().filter(move |s| {
        s.bot_id.is_some()
            && s.status != Status::Closed
            && (!s.bot_home || s.status == Status::Blocked)
            && !managed.contains(&s.id)
    })
}
pub(in crate::bot) fn inbox_count(m: &Model) -> usize {
    m.work.board.tasks.iter().filter(|t| pending(m, t)).count()
        + independent(m)
            .filter(|s| s.status == Status::Blocked)
            .count()
}
fn reason(m: &Model, id: &str) -> (&'static str, &'static str) {
    match m
        .timelines
        .get(id)
        .and_then(|t| t.pending())
        .map(|i| &i.kind)
    {
        Some(helmr_protocol::Kind::Approval) => (tr!("work-approval"), tr!("work-approve")),
        Some(helmr_protocol::Kind::Question) => (tr!("work-question"), tr!("work-answer")),
        _ => (tr!("work-waiting"), tr!("work-resolve")),
    }
}
fn source(task: &Task) -> &str {
    match task.source.as_str() {
        "Schedule" => tr!("work-timed"),
        "File" => tr!("work-file"),
        "Manual" => tr!("work-manual"),
        "Reconnect" => tr!("work-reconnect"),
        "Chat" => tr!("chats-and-tasks"),
        other => other,
    }
}

impl Panel {
    pub(super) fn tasks(&mut self, ui: &mut Ui, m: &Model) {
        let inbox = self.tab == Tab::Inbox;
        let query = self.query.trim().to_lowercase();
        let mut listed = 0;
        let zone = plan::zone();
        let t = ui.theme();
        ui.column().w_fill().gap(0).children(|ui| {
            for task in &m.work.board.tasks {
                let blocked = task.runs.iter().find(|r| waiting(m, r));
                let state = if blocked.is_some() {
                    Phase::Waiting
                } else {
                    task.state()
                };
                if (inbox && !pending(m, task))
                    || self
                        .history
                        .as_ref()
                        .is_some_and(|(id, _)| id != &task.rule)
                    || !matches_filter(self.filter, state, task.paused)
                    || !(query.is_empty()
                        || task.title.to_lowercase().contains(&query)
                        || task.runs.iter().any(|r| {
                            [owner(m, &r.step.bot), &r.step.folder, &r.result]
                                .iter()
                                .any(|v| v.to_lowercase().contains(&query))
                        }))
                {
                    continue;
                }
                listed += 1;
                if listed > self.limit {
                    break;
                }
                if listed > 1 {
                    ui.separator();
                }
                let Some(first) = blocked
                    .or_else(|| task.runs.iter().find(|r| r.state == Phase::Failed))
                    .or_else(|| task.runs.first())
                else {
                    continue;
                };
                ui.key(&task.id, |ui| {
                    ui.row()
                        .w_fill()
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            let result = (inbox && blocked.is_none())
                                .then(|| {
                                    task.runs
                                        .iter()
                                        .filter(|r| {
                                            !r.result.is_empty() && r.result.trim() != "NO_FINDINGS"
                                        })
                                        .min_by_key(|r| r.state != Phase::Failed)
                                })
                                .flatten();
                            let h = if result.is_some() { 88 } else { 68 };
                            let hit = ui.stack().w_fill().h(h).children(|ui| {
                                let hit = list::row_button(ui, h, tr!("open-task"), &task.title);
                                ui.row()
                                    .fill()
                                    .px(space::SM)
                                    .items_center()
                                    .gap(space::MD)
                                    .children(|ui| {
                                        list::portrait(ui, m, &first.step.bot);
                                        ui.column().w_fill().gap(space::XS).children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .items_center()
                                                .gap(space::SM)
                                                .children(|ui| {
                                                    ui.text(&task.title)
                                                        .type_style(d::CONTROL)
                                                        .font_semibold()
                                                        .w_fill()
                                                        .truncate();
                                                    if let Some(r) = blocked {
                                                        ui.text(reason(m, &r.session).0)
                                                            .type_style(d::CAPTION)
                                                            .text_color(t.warning);
                                                    } else if inbox
                                                        && state == Phase::Done
                                                        && !task.paused
                                                    {
                                                        ui.row()
                                                            .px(space::SM)
                                                            .py(space::XXS)
                                                            .rounded_full()
                                                            .bg(t.accent.alpha(0.11))
                                                            .children(|ui| {
                                                                ui.text(tr!("work-review-needed"))
                                                                    .type_style(d::CAPTION)
                                                                    .font_medium()
                                                                    .text_color(t.accent);
                                                            });
                                                    } else {
                                                        status(ui, state, task.paused);
                                                    }
                                                });
                                            if let Some(run) = result {
                                                ui.text(
                                                    if task
                                                        .notes
                                                        .iter()
                                                        .any(|s| s == "Webhook delivery failed")
                                                    {
                                                        tr!("work-notify-failed")
                                                    } else {
                                                        run.result.trim()
                                                    },
                                                )
                                                .type_style(d::LABEL)
                                                .w_fill()
                                                .truncate();
                                            }
                                            ui.row()
                                                .w_fill()
                                                .items_center()
                                                .gap(space::SM)
                                                .children(|ui| {
                                                    let what = if task.runs.len() == 1 {
                                                        crate::folder(&first.step.folder).to_owned()
                                                    } else {
                                                        tr!("steps", count = task.runs.len())
                                                    };
                                                    ui.text(format!(
                                                        "{}  ·  {what}",
                                                        owner(m, &first.step.bot)
                                                    ))
                                                    .type_style(d::CAPTION)
                                                    .muted()
                                                    .w_fill()
                                                    .truncate();
                                                    ui.text(format_time(task.at, &zone))
                                                        .type_style(d::CAPTION)
                                                        .muted();
                                                });
                                        });
                                        ui.icon(I::ChevronRight)
                                            .size(d::ICON)
                                            .text_color(t.muted_foreground);
                                    });
                                hit
                            });
                            if crate::click(ui, &hit) {
                                self.expanded.clear();
                                self.context_open = false;
                                self.id = task.id.clone();
                                self.tab = Tab::Detail;
                            }
                            if let Some(r) = blocked
                                && !r.session.is_empty()
                                && ui
                                    .button(reason(m, &r.session).1)
                                    .primary()
                                    .small()
                                    .clicked()
                            {
                                self.jump = Some(r.session.clone());
                            }
                        });
                });
            }
        });
        if self.history.is_none() && listed <= self.limit {
            let mut sessions = independent(m)
                .filter(|s| {
                    (!inbox || s.status == Status::Blocked)
                        && matches_filter(
                            self.filter,
                            match s.status {
                                Status::Idle => Phase::Done,
                                Status::Working => Phase::Running,
                                Status::Blocked => Phase::Waiting,
                                _ => Phase::Failed,
                            },
                            false,
                        )
                        && (query.is_empty()
                            || [
                                s.title.as_deref().unwrap_or(""),
                                s.bot_name.as_deref().unwrap_or(""),
                                &s.cwd,
                            ]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&query)))
                })
                .collect::<Vec<_>>();
            sessions.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
            if !sessions.is_empty() && !inbox && listed < self.limit {
                section(ui, I::History, tr!("work-other"));
            }
            for s in sessions {
                listed += 1;
                if listed > self.limit {
                    break;
                }
                ui.key(&s.id, |ui| {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            let hit = ui.stack().w_fill().h(50).children(|ui| {
                                let title = s.title.as_deref().unwrap_or(&s.cwd);
                                let hit = list::row_button(ui, 50, tr!("work-session"), title);
                                ui.row()
                                    .fill()
                                    .px(space::SM)
                                    .items_center()
                                    .gap(space::MD)
                                    .children(|ui| {
                                        list::portrait(ui, m, s.bot_id.as_deref().unwrap_or(""));
                                        ui.column().w_fill().gap(space::XXS).children(|ui| {
                                            ui.text(title).w_fill().truncate().font_medium();
                                            if s.status == Status::Blocked {
                                                let name =
                                                    owner(m, s.bot_id.as_deref().unwrap_or(""));
                                                ui.text(format!(
                                                    "{name}  ·  {}",
                                                    reason(m, &s.id).0
                                                ))
                                                .w_fill()
                                                .truncate()
                                                .type_style(d::CAPTION)
                                                .text_color(t.warning);
                                            } else {
                                                ui.text(format!(
                                                    "{}  ·  {}",
                                                    if s.status == Status::Working
                                                        && s.active_turn_id.is_none()
                                                    {
                                                        tr!("connecting")
                                                    } else if s.status == Status::Working {
                                                        tr!("in-progress")
                                                    } else if s.status == Status::Idle {
                                                        tr!("completed")
                                                    } else {
                                                        tr!("failed")
                                                    },
                                                    s.cwd
                                                ))
                                                .w_fill()
                                                .truncate()
                                                .type_style(d::CAPTION)
                                                .muted();
                                            }
                                        });
                                    });
                                hit
                            });
                            if crate::click(ui, &hit) {
                                self.jump = Some(s.id.clone());
                            }
                            if s.status == Status::Blocked {
                                if ui.button(reason(m, &s.id).1).primary().small().clicked() {
                                    self.jump = Some(s.id.clone());
                                }
                            } else if small(ui, tr!("work-adopt")) {
                                self.id.clear();
                                self.send(
                                    Action::Adopt {
                                        session: s.id.clone(),
                                    },
                                    Tab::Detail,
                                );
                            }
                        });
                });
            }
        }
        if listed > self.limit && ui.button(tr!("work-show-more")).ghost().w_fill().clicked() {
            self.limit += 24
        }
        if listed == 0 {
            if let Some((id, _)) = &self.history
                && !m.work.board.tasks.iter().any(|t| &t.rule == id)
                && let Some(rule) = m.work.board.rules.iter().find(|r| &r.id == id)
            {
                list::empty(ui, I::History, tr!("work-unrun"), tr!("work-history-help"));
                ui.row()
                    .w_fill()
                    .justify_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if let Some((_, msg)) = list::blocked_owner(m, rule) {
                            hint(ui, &msg);
                        }
                        if ui
                            .button(tr!("work-run"))
                            .small()
                            .primary()
                            .disabled(list::blocked_owner(m, rule).is_some())
                            .clicked()
                        {
                            self.reviewing = Some(Tab::Run);
                            self.draft = rule.clone();
                            self.original = Some(rule.clone());
                            ui.open_dialog(CONFIRM);
                        }
                    });
            } else if self.history.is_some() || !query.is_empty() || self.filter != 0 {
                self.no_matches(ui);
            } else if inbox {
                list::empty(ui, I::Inbox, tr!("work-empty"), tr!("work-inbox-hint"));
            } else {
                list::empty(
                    ui,
                    I::ListTree,
                    tr!("work-no-tasks"),
                    tr!("work-tasks-hint"),
                );
            }
        }
    }

    pub(super) fn detail(&mut self, ui: &mut Ui, m: &Model) {
        let Some(task) = m.work.board.tasks.iter().find(|t| t.id == self.id) else {
            hint(ui, tr!("work-no-tasks"));
            return;
        };
        let t = ui.theme();
        ui.column().w_fill().gap(space::SM).children(|ui| {
            ui.row()
                .w_fill()
                .gap(space::MD)
                .items_center()
                .children(|ui| {
                    ui.text(&task.title)
                        .w_fill()
                        .type_style(d::SECTION)
                        .font_semibold();
                    if let Some(run) = task.runs.iter().find(|r| waiting(m, r)) {
                        ui.text(reason(m, &run.session).0)
                            .type_style(d::LABEL)
                            .text_color(t.warning);
                    } else {
                        status(ui, task.state(), task.paused);
                    }
                });
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.icon(I::Clock)
                        .size(d::STATUS_ICON)
                        .text_color(t.muted_foreground);
                    let from = m
                        .work
                        .board
                        .tasks
                        .iter()
                        .find(|other| other.id == task.source)
                        .map_or_else(|| source(task), |other| other.title.as_str());
                    ui.text(format!(
                        "{}   ·   {}",
                        format_time(task.at, &plan::zone()),
                        from
                    ))
                    .type_style(d::CAPTION)
                    .muted()
                    .w_fill()
                    .truncate();
                    if task.attention
                        && !task.runs.iter().any(|r| waiting(m, r))
                        && self.tab == Tab::Detail
                        && ui.button(tr!("work-dismiss")).small().outline().clicked()
                    {
                        self.change(m, Change::Dismiss, self.root)
                    }
                });
        });
        if self.tab != Tab::Detail {
            if let Some(run) = task.runs.get(self.step) {
                self.assign(ui, m, task, run);
            }
            return;
        }
        if let Some(parent) = m.work.board.tasks.iter().find(|t| t.id == task.source)
            && ui
                .button(tr!("work-back-task"))
                .icon(I::ArrowLeft)
                .small()
                .outline()
                .tooltip(&parent.title)
                .clicked()
        {
            self.id = parent.id.clone();
            self.expanded.clear();
            self.context_open = false;
            return;
        }
        if task.notes.iter().any(|s| s == "Webhook delivery failed") {
            note(ui, I::Alert, tr!("work-notify-failed"), t.warning);
        }
        if task
            .runs
            .iter()
            .any(|r| r.state == Phase::Pending || r.handoff)
        {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    let done = task.runs.iter().filter(|r| r.state == Phase::Done).count();
                    ui.text(format!(
                        "{done} / {}  {}",
                        task.runs.len(),
                        tr!("work-step")
                    ))
                    .type_style(d::CAPTION)
                    .muted();
                    ui.spacer();
                    let (label, glyph, action) = if task.paused {
                        (tr!("resume"), I::Play, Change::Resume)
                    } else {
                        (tr!("work-pause"), I::Pause, Change::Pause)
                    };
                    if !(task.paused && task.runs.iter().any(|r| r.step.bot.is_empty()))
                        && ui.button(label).icon(glyph).small().outline().clicked()
                    {
                        self.change(m, action, Tab::Detail);
                    }
                    let active = task.runs.iter().any(|r| {
                        matches!(r.state, Phase::Running | Phase::Preparing | Phase::Waiting)
                    });
                    if !active
                        && d::removal(ui, |ui| {
                            ui.button(tr!("work-cancel")).small().ghost().clicked()
                        })
                    {
                        self.change(m, Change::Cancel, Tab::Detail);
                    }
                });
        }
        if task.paused {
            note(
                ui,
                I::Pause,
                if task.runs.iter().any(|r| r.step.bot.is_empty()) {
                    tr!("work-owned")
                } else {
                    tr!("work-pause-hint")
                },
                t.warning,
            )
        }
        for (index, run) in task.runs.iter().enumerate() {
            ui.key(index, |ui| {
                let collapsible = task.runs.len() > 1
                    && run.state == Phase::Done
                    && !run.handoff
                    && !waiting(m, run);
                let collapsed = collapsible && !self.expanded.contains(&index);
                let (_, row) = ui
                    .column()
                    .w_fill()
                    .bordered()
                    .rounded(d::radius::PANEL)
                    .p(if collapsed { space::MD } else { space::LG })
                    .gap(space::MD)
                    .children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .gap(space::MD)
                            .children(|ui| {
                                list::portrait(ui, m, &run.step.bot);
                                ui.column().w_fill().gap(space::XXS).children(|ui| {
                                    let who = owner(m, &run.step.bot);
                                    let name = if task.runs.len() > 1 {
                                        format!("{} {}  ·  {who}", tr!("work-step"), index + 1)
                                    } else {
                                        who.to_owned()
                                    };
                                    ui.text(name)
                                        .w_fill()
                                        .type_style(d::CONTROL)
                                        .font_semibold()
                                        .truncate();
                                    let cwd = if run.cwd.is_empty() {
                                        &run.step.folder
                                    } else {
                                        &run.cwd
                                    };
                                    if !collapsed {
                                        ui.text(format!("{}  ·  {cwd}", form::mode(run.step.mode)))
                                            .type_style(d::CAPTION)
                                            .w_fill()
                                            .muted()
                                            .selectable();
                                    } else {
                                        ui.text(crate::folder(&run.step.folder))
                                            .type_style(d::CAPTION)
                                            .w_fill()
                                            .truncate()
                                            .muted();
                                    }
                                });
                                if task.runs.len() > 1 {
                                    if run.state == Phase::Pending && !task.ready(run) {
                                        ui.text(tr!("work-blocked"))
                                            .type_style(d::CAPTION)
                                            .text_color(t.warning);
                                    } else {
                                        status(ui, run.state, false);
                                    }
                                }
                                if collapsible
                                    && icon(
                                        ui,
                                        if collapsed {
                                            I::ChevronDown
                                        } else {
                                            I::ChevronUp
                                        },
                                        if collapsed {
                                            tr!("work-expand")
                                        } else {
                                            tr!("work-collapse")
                                        },
                                    )
                                {
                                    if collapsed {
                                        self.expanded.insert(index);
                                    } else {
                                        self.expanded.remove(&index);
                                    }
                                }
                            });
                        if collapsed {
                            return;
                        }
                        if run.state == Phase::Pending && !task.ready(run) {
                            for &n in &run.step.after {
                                if let Some(dep) = task.runs.get(n)
                                    && (dep.state != Phase::Done || dep.handoff)
                                {
                                    let msg = if matches!(
                                        dep.state,
                                        Phase::Failed | Phase::Cancelled | Phase::Skipped
                                    ) {
                                        tr!("work-retry-dep", step = n + 1)
                                    } else {
                                        tr!("work-wait-dep", step = n + 1)
                                    };
                                    if ui.button(msg).icon(I::ArrowUp).small().outline().clicked() {
                                        self.scroll_step = Some(n);
                                        ui.request_repaint();
                                    }
                                }
                            }
                        }
                        if run.handoff {
                            hint(ui, tr!("work-handoff-next"));
                        }
                        if !run.step.after.is_empty()
                            && (run.state != Phase::Pending || task.ready(run))
                        {
                            let deps = run
                                .step
                                .after
                                .iter()
                                .map(|n| (n + 1).to_string())
                                .collect::<Vec<_>>()
                                .join(", ");
                            hint(ui, &format!("{}  {deps}", tr!("work-after")));
                        }
                        if task.title != plan::TITLE && !run.step.prompt.is_empty() {
                            ui.text(&run.step.prompt)
                                .w_fill()
                                .type_style(d::LABEL)
                                .muted()
                                .selectable();
                        }
                        if !run.result.is_empty() {
                            ui.separator();
                            ui.text(tr!("work-finding"))
                                .type_style(d::CAPTION)
                                .font_medium()
                                .muted();
                            if run.result.trim() == "NO_FINDINGS" {
                                note(ui, I::Check, tr!("work-no-issues"), t.success);
                            } else {
                                ui.text(run.result.trim())
                                    .type_style(d::BODY)
                                    .w_fill()
                                    .selectable();
                            }
                        }
                        for (attempt, sid) in run.previous.iter().enumerate() {
                            let mut label = tr!("work-attempt", number = attempt + 1);
                            if let Some(s) = m.summaries.get(sid) {
                                if let Some(name) = &s.bot_name {
                                    label.push_str(&format!("  ·  {name}"));
                                }
                                label.push_str(&format!(
                                    "  ·  {}",
                                    format_time(s.updated_at, &plan::zone())
                                ));
                            }
                            ui.row()
                                .w_fill()
                                .gap(space::SM)
                                .items_center()
                                .children(|ui| {
                                    if ui
                                        .button(label)
                                        .icon(I::History)
                                        .small()
                                        .outline()
                                        .w_fill()
                                        .tooltip(sid)
                                        .clicked()
                                    {
                                        self.jump = Some(sid.clone());
                                    }
                                    if icon(ui, I::Copy, tr!("work-copy-id")) {
                                        ui.copy_text(sid);
                                        ui.toast(tr!("copied"));
                                    }
                                });
                        }
                        if run.step.mode == Mode::Isolate
                            && !run.state.active()
                            && !run.cwd.is_empty()
                            && ui
                                .button(tr!("work-diff"))
                                .icon(I::FileDiff)
                                .w_fill()
                                .outline()
                                .clicked()
                        {
                            self.tab = Tab::Diff;
                            self.step = index;
                            self.patch = Some(Command::WorkDiff {
                                task: task.id.clone(),
                                index,
                                apply: None,
                            });
                        }
                        self.actions(ui, m, task, index);
                    });
                if self.scroll_step == Some(index) && row.rect().h > 0. {
                    ui.scroll_into_view(&row);
                    self.scroll_step = None;
                }
            });
        }
        if !task.notes.is_empty() || !task.context.is_empty() {
            if ui
                .button(format!(
                    "{}  ({})",
                    tr!("work-more-info"),
                    task.notes.len() + usize::from(!task.context.is_empty())
                ))
                .outline()
                .w_fill()
                .icon(I::History)
                .icon_end(if self.context_open {
                    I::ChevronUp
                } else {
                    I::ChevronDown
                })
                .clicked()
            {
                self.context_open = !self.context_open
            }
            if self.context_open {
                for s in &task.notes {
                    hint(ui, s);
                }
                if !task.context.is_empty() {
                    ui.text(&task.context)
                        .w_fill()
                        .type_style(d::LABEL)
                        .selectable();
                }
            }
        }
    }

    fn actions(&mut self, ui: &mut Ui, m: &Model, task: &Task, index: usize) {
        let run = &task.runs[index];
        let busy = matches!(
            run.state,
            Phase::Running | Phase::Waiting | Phase::Preparing
        );
        let locked = task.dependent_started(index);
        if locked {
            hint(ui, tr!("work-dependent-started"));
        }
        let retry = matches!(run.state, Phase::Failed | Phase::Cancelled | Phase::Skipped);
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                if waiting(m, run) && !run.session.is_empty() {
                    let (notice, action) = reason(m, &run.session);
                    if ui
                        .button(action)
                        .primary()
                        .small()
                        .tooltip(notice)
                        .clicked()
                    {
                        self.jump = Some(run.session.clone());
                    }
                } else if !run.session.is_empty()
                    && ui
                        .button(tr!("work-session"))
                        .icon(I::ArrowUpRight)
                        .small()
                        .outline()
                        .clicked()
                {
                    self.jump = Some(run.session.clone());
                }
                ui.spacer();
                if busy || waiting(m, run) {
                    if run.state != Phase::Preparing
                        && ui.button(tr!("work-stop")).small().outline().clicked()
                    {
                        self.stop = Some(run.session.clone());
                    }
                    return;
                }
                if !locked
                    && ui
                        .button(tr!("work-transfer"))
                        .small()
                        .icon(I::ArrowLeftRight)
                        .outline()
                        .clicked()
                {
                    self.assignment(m, index, run, Tab::Transfer);
                }
                if retry {
                    if ui
                        .button(tr!("retry"))
                        .small()
                        .icon(I::RotateCcw)
                        .primary()
                        .clicked()
                    {
                        self.change(m, Change::Retry(index), Tab::Detail)
                    }
                } else if task.title == plan::TITLE && run.state == Phase::Done {
                    if ui.button(tr!("work-use")).small().primary().clicked() {
                        if let Some(rule) = plan::read(m, &run.result) {
                            self.draft = rule;
                            self.original = None;
                            self.request.clear();
                            self.edit_from = Some(Tab::Detail);
                            self.tab = Tab::Edit;
                            self.revision = m.work.board.revision;
                        } else {
                            self.error = tr!("work-plan-error").into();
                        }
                    }
                } else if !run.result.is_empty()
                    && run.result.trim() != "NO_FINDINGS"
                    && ui
                        .button(tr!("work-repair"))
                        .small()
                        .icon(I::GitBranch)
                        .primary()
                        .clicked()
                {
                    self.assignment(m, index, run, Tab::Repair);
                }
            });
    }

    fn assignment(&mut self, m: &Model, index: usize, run: &Run, tab: Tab) {
        self.include_edits = false;
        self.also.clear();
        self.show_context = false;
        self.take_over = false;
        self.tab = tab;
        self.target = if tab == Tab::Transfer {
            String::new()
        } else {
            run.step.bot.clone()
        };
        self.step = index;
        self.revision = m.work.board.revision;
        self.note = if tab == Tab::Repair {
            tr!("work-repair-prompt").into()
        } else {
            String::new()
        };
    }

    fn assign(&mut self, ui: &mut Ui, m: &Model, task: &Task, run: &Run) {
        let repair = self.tab == Tab::Repair;
        let mut choices = owners(m);
        choices.retain(|(id, _)| {
            (repair || id != &run.step.bot)
                && m.bots
                    .iter()
                    .any(|b| b.id == *id && (b.folder.is_empty() || b.folder == run.step.folder))
        });
        let active = !choices.is_empty();
        ui.separator();
        ui.column().w_fill().gap(space::SM).children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    list::portrait(ui, m, &run.step.bot);
                    ui.text(format!(
                        "{} {}  ·  {}",
                        tr!("work-step"),
                        self.step + 1,
                        owner(m, &run.step.bot)
                    ))
                    .w_fill()
                    .truncate()
                    .font_medium();
                });
            let cwd = if repair || run.cwd.is_empty() {
                &run.step.folder
            } else {
                &run.cwd
            };
            ui.text(cwd)
                .type_style(d::LABEL)
                .muted()
                .w_fill()
                .selectable();
            if !repair && !run.result.is_empty() {
                ui.text(&run.result)
                    .w_fill()
                    .type_style(d::LABEL)
                    .truncate();
            }
        });
        if !repair && !run.step.bot.is_empty() {
            if active {
                ui.segmented(&mut self.take_over).w_fill().children(|g| {
                    g.item(false, tr!("work-give-bot")).icon(I::Sparkle);
                    g.item(true, tr!("work-take-over")).icon(I::User);
                });
            } else {
                self.take_over = true;
                hint(ui, tr!("work-no-other"));
            }
        }
        if self.take_over {
            self.target.clear();
        } else if active {
            if !choices.iter().any(|(id, _)| id == &self.target) {
                self.target = choices[0].0.clone();
            }
            pick(
                ui,
                if repair {
                    tr!("work-owner")
                } else {
                    tr!("work-assigned")
                },
                &mut self.target,
                &choices,
            );
        } else {
            self.target.clear();
            note(ui, I::Alert, tr!("work-no-target"), ui.theme().warning);
        }
        if repair {
            note(
                ui,
                I::GitBranch,
                &tr!(
                    "work-repair-scope",
                    step = self.step + 1,
                    project = crate::folder(&run.step.folder)
                ),
                ui.theme().accent,
            );
            if task.runs.len() > 1 {
                ui.column().w_fill().gap(space::XS).children(|ui| {
                    for (i, r) in task.runs.iter().enumerate() {
                        if i == self.step
                            || r.result.trim().is_empty()
                            || r.result.trim() == "NO_FINDINGS"
                        {
                            continue;
                        }
                        let mut selected = self.also.contains(&i);
                        ui.checkbox(
                            &mut selected,
                            tr!(
                                "work-attach",
                                step = i + 1,
                                project = crate::folder(&r.step.folder)
                            ),
                        );
                        if selected && !self.also.contains(&i) {
                            self.also.push(i);
                        }
                        if !selected {
                            self.also.retain(|v| *v != i);
                        }
                    }
                });
            }
            if let Some(text) = task.repair_context(self.step, &self.also) {
                if ui
                    .button(tr!("work-attachments", count = self.also.len() + 1))
                    .w_fill()
                    .outline()
                    .icon_end(if self.show_context {
                        I::ChevronUp
                    } else {
                        I::ChevronDown
                    })
                    .clicked()
                {
                    self.show_context = !self.show_context;
                }
                if self.show_context {
                    panel_scroll(ui).max_h(200).children(|ui| {
                        ui.text(text).type_style(d::BODY).w_fill().selectable();
                    });
                }
            } else {
                note(ui, I::Alert, tr!("work-context-limit"), ui.theme().danger);
            }
            prompt(
                ui,
                tr!("work-fix-request"),
                &mut self.note,
                tr!("work-fix-request"),
            );
            ui.checkbox(&mut self.include_edits, tr!("work-include"));
        } else {
            prompt(
                ui,
                tr!("work-handoff"),
                &mut self.note,
                tr!("work-optional"),
            );
            note(
                ui,
                I::ArrowLeftRight,
                if self.take_over {
                    tr!("work-self-help")
                } else {
                    tr!("work-bot-help")
                },
                ui.theme().accent,
            );
        }
    }
}

fn matches_filter(filter: usize, state: Phase, paused: bool) -> bool {
    match filter {
        0 => true,
        5 => paused,
        _ if paused => false,
        1 => state.active() && state != Phase::Waiting,
        2 => state == Phase::Waiting,
        3 => state == Phase::Done,
        4 => state == Phase::Failed,
        _ => false,
    }
}
