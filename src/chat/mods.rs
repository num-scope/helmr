use super::{
    HashSet, I, Item, Kind, State, Status, Typography, Ui, d, radius, space,
    steps::{Row, Step, is_reply},
};
use crate::{Prefs, Summary, agent, group, icon, session_title, sidebar};
use cpui::Align;

pub(super) struct Panel<'a> {
    pub session: &'a Summary,
    pub prefs: &'a Prefs,
    pub bots: &'a [crate::bot::Preset],
}

impl Panel<'_> {
    pub(super) fn show(
        &self,
        ui: &mut Ui,
        rows: &[Row<'_>],
        expanded: &mut HashSet<String>,
        modal: bool,
    ) -> Option<usize> {
        let mut messages = rows
            .iter()
            .enumerate()
            .filter_map(|(row, entry)| match entry {
                Row::Message { item, .. } => Some((row, *item)),
                _ => None,
            });
        let first = messages.find(|(_, item)| item.kind == Kind::User)?;
        if !messages.clone().any(|(_, item)| is_reply(item)) {
            return None;
        }
        ui.row()
            .absolute()
            .top(space::SM)
            .right(d::SCROLLBAR_GUTTER)
            .children(|ui| {
                let mut theme = d::icon_button_theme(ui.theme(), d::SEND_ICON);
                theme.foreground = theme.muted_foreground;
                theme.control_height = theme.control_height_sm;
                let trigger = ui.with_theme(theme, |ui| {
                    ui.button("Mods")
                        .ghost()
                        .icon(I::Cube)
                        .icon_only()
                        .tooltip(tr!("mods-tooltip"))
                        .disabled(modal)
                        .response()
                });
                let mut panel = ui.theme();
                panel.radius_lg = radius::BUBBLE as f32;
                panel.spacing = 9.;
                ui.with_theme(panel, |ui| {
                    ui.popover(&trigger).align(Align::End).children(|ui| {
                        // Mid-turn instructions share the original plan and tool calls.
                        let request = messages
                            .rfind(|(_, item)| {
                                item.kind == Kind::User && item.meta["steer"] != true
                            })
                            .unwrap_or(first);
                        let jump = self.activity(ui, rows, request, expanded);
                        if jump.is_some() {
                            ui.close_popover();
                        }
                        jump
                    })
                })
                .flatten()
            })
    }
}

fn status(ui: &mut Ui, session: &Summary, prefs: &Prefs, primary: bool) {
    let level = group(session, prefs);
    sidebar::compact_status(ui, level);
    let label = if session.status == Status::Blocked {
        tr!("mods-waiting")
    } else {
        sidebar::groups()
            .get(level)
            .copied()
            .unwrap_or(tr!("closed"))
    };
    if primary {
        ui.text(label).type_style(d::CONTROL).font_semibold();
    } else {
        ui.text(label).muted().type_style(d::CAPTION);
    }
}

fn action(ui: &mut Ui, glyph: I, label: &str) -> bool {
    let mut t = ui.theme();
    t.foreground = t.muted_foreground;
    ui.with_theme(t, |ui| icon(ui, glyph, label))
}

fn section(ui: &mut Ui, key: &str, title: &str, count: impl std::fmt::Display) -> bool {
    let roomy = ui.window_size().1 >= 720.;
    let open = ui.local(key, || roomy);
    let toggle = if open { tr!("collapse") } else { tr!("expand") };
    let t = ui.theme();
    let (arrow, header) = ui
        .row()
        .items_center()
        .gap(space::XS)
        .children_with_response(|ui| {
            ui.text(title).type_style(d::CONTROL).font_semibold();
            ui.row()
                .ml(space::XS)
                .px(6)
                .h(d::LABEL.line)
                .rounded_full()
                .bg(t.muted)
                .items_center()
                .children(|ui| {
                    ui.text(count)
                        .type_style(d::CAPTION)
                        .text_color(t.foreground.mix(t.muted_foreground, 0.8));
                });
            let glyph = if open {
                I::ChevronDown
            } else {
                I::ChevronRight
            };
            action(ui, glyph, &format!("{toggle} · {title}"))
        });
    ui.spacer();
    if arrow || crate::click(ui, &header) {
        ui.local_mut(key, || roomy, |value| *value = !open);
        return !open;
    }
    open
}

impl Panel<'_> {
    fn activity(
        &self,
        ui: &mut Ui,
        rows: &[Row<'_>],
        (start, question): (usize, &Item),
        expanded: &mut HashSet<String>,
    ) -> Option<usize> {
        let mut plan = None;
        let mut calls = Vec::new();
        let mut tasks = Vec::new();
        for (row, entry) in rows.iter().enumerate() {
            match entry {
                Row::Task(task) => tasks.push((row, *task)),
                Row::Steps(steps) if row > start && steps[0].item.turn_id == question.turn_id => {
                    for step in steps {
                        let item = step.item;
                        if item.kind == Kind::Plan
                            && let Some(parts) =
                                item.meta["plan"].as_array().filter(|p| !p.is_empty())
                        {
                            plan = Some((row, step, parts));
                        }
                        if item.kind == Kind::ToolCall {
                            calls.push((row, step));
                        }
                    }
                }
                _ => {}
            }
        }

        let has_details = plan.is_some() || !calls.is_empty() || !tasks.is_empty();
        ui.row()
            .w(if has_details { 328 } else { 212 })
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                status(ui, self.session, self.prefs, true);
                ui.spacer();
                if action(ui, I::Close, tr!("mods-close")) {
                    ui.close_popover();
                }
            });
        if !has_details {
            return None;
        }

        ui.separator();
        let mut jump = None;
        if let Some((row, step, parts)) = plan
            && checklist(ui, parts)
        {
            rows[row].reveal(step, expanded);
            jump = Some(row);
        }
        if !calls.is_empty()
            && tools(ui, &calls)
            && let Some(&(row, step)) = calls
                .iter()
                .rfind(|(_, step)| step.failed())
                .or_else(|| calls.last())
        {
            rows[row].reveal(step, expanded);
            jump = Some(row);
        }
        if !tasks.is_empty() {
            ui.column().w_fill().gap(space::XS).children(|ui| {
                let open = ui
                    .row()
                    .w_fill()
                    .items_center()
                    .children(|ui| section(ui, "tasks", tr!("mods-tasks"), tasks.len()));
                if open {
                    for (row, task) in tasks {
                        ui.row()
                            .w_fill()
                            .gap(space::SM)
                            .items_center()
                            .children(|ui| {
                                if let Some(bot) = task
                                    .bot_id
                                    .as_ref()
                                    .and_then(|id| self.bots.iter().find(|bot| &bot.id == id))
                                {
                                    crate::bot::avatar(ui, bot, d::BODY.line);
                                } else {
                                    agent::mark(ui, &task.provider);
                                }
                                ui.text(self.prefs.agent_name(task))
                                    .type_style(d::LABEL)
                                    .truncate();
                                let title = session_title(task);
                                ui.text(title)
                                    .type_style(d::LABEL)
                                    .muted()
                                    .w_fill()
                                    .truncate()
                                    .tooltip(title);
                                status(ui, task, self.prefs, false);
                                if action(ui, I::ArrowUpRight, tr!("open-task")) {
                                    jump = Some(row);
                                }
                            });
                    }
                }
            });
        }
        jump
    }
}

fn checklist(ui: &mut Ui, parts: &[serde_json::Value]) -> bool {
    let t = ui.theme();
    let done = parts.iter().filter(|p| p["status"] == "completed").count();
    ui.column().w_fill().gap(space::XS).children(|ui| {
        let (open, jump) = ui
            .row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                let open = section(
                    ui,
                    "plan",
                    tr!("mods-checklist"),
                    format!("{done}/{}", parts.len()),
                );
                let segments = parts.len().min(8);
                ui.row().w(64).gap(space::XXS).children(|ui| {
                    for i in 0..segments {
                        let ink = if (i + 1) * parts.len() <= done * segments {
                            t.success
                        } else {
                            t.border_strong
                        };
                        ui.row()
                            .w_fill()
                            .h(space::XS)
                            .rounded_full()
                            .bg(ink)
                            .children(|_| {});
                    }
                });
                (open, action(ui, I::ArrowUpRight, tr!("mods-plan")))
            });
        if !open {
            return jump;
        }
        let first = parts
            .iter()
            .position(|p| p["status"] != "completed")
            .unwrap_or(parts.len())
            .saturating_sub(1)
            .min(parts.len().saturating_sub(4));
        for part in parts.iter().skip(first).take(4) {
            let Some(text) = part["step"].as_str() else {
                continue;
            };
            let (glyph, ink) = match part["status"].as_str() {
                Some("completed") => (I::Success, t.success),
                Some("inProgress") => (I::Clock, t.accent),
                _ => (I::Circle, t.muted_foreground),
            };
            ui.row()
                .h(d::BODY.line)
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.icon(glyph).size(d::ICON).text_color(ink);
                    ui.text(text)
                        .w_fill()
                        .type_style(d::LABEL)
                        .truncate()
                        .tooltip(text);
                });
        }
        jump
    })
}

fn tools(ui: &mut Ui, calls: &[(usize, &Step<'_>)]) -> bool {
    let t = ui.theme();
    let failures = calls.iter().filter(|(_, step)| step.failed()).count();
    ui.column().w_fill().gap(space::XS).children(|ui| {
        let (open, jump) = ui
            .row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                let open = section(ui, "tools", tr!("mods-tools"), calls.len());
                let target = if failures > 0 {
                    ui.text(tr!("mods-tools-failed", failures = failures))
                        .type_style(d::CAPTION)
                        .text_color(t.danger);
                    tr!("mods-failed-call")
                } else {
                    tr!("mods-latest-call")
                };
                (open, action(ui, I::ArrowUpRight, target))
            });
        if !open {
            return jump;
        }
        for (_, step) in calls.iter().rev().take(4) {
            let item = step.item;
            let name = item.meta["title"]
                .as_str()
                .or_else(|| item.text.lines().next())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(tr!("mods-tool"));
            let (glyph, ink) = if step.failed() {
                (I::Alert, t.danger)
            } else {
                match item.state {
                    State::Streaming | State::Pending => (I::Clock, t.accent),
                    State::Cancelled => (I::Ban, t.muted_foreground),
                    _ => (step.glyph(), t.muted_foreground),
                }
            };
            ui.row()
                .h(d::BODY.line)
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.icon(glyph).size(d::ICON).text_color(ink);
                    ui.text(name)
                        .type_style(d::LABEL)
                        .w_fill()
                        .truncate()
                        .tooltip(name);
                    if let Some(ms) = item.meta["duration_ms"].as_u64() {
                        let label = if ms < 1000 {
                            format!("{ms} ms")
                        } else {
                            tr!(
                                "elapsed-seconds",
                                seconds = format!("{:.1}", ms as f32 / 1000.)
                            )
                        };
                        ui.text(label).type_style(d::CAPTION).muted();
                    }
                });
        }
        jump
    })
}
