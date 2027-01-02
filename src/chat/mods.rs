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
                    ui.button(tr!("mods-tooltip"))
                        .ghost()
                        .icon(I::Cube)
                        .icon_only()
                        .tooltip(tr!("mods-tooltip"))
                        .disabled(modal)
                        .response()
                });
                let mut panel = ui.theme();
                panel.radius_lg = radius::BUBBLE as f32;
                panel.spacing = 5.;
                ui.with_theme(panel, |ui| {
                    ui.popover(&trigger)
                        .align(Align::End)
                        .w(344)
                        .children(|ui| {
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

const LINE: i32 = d::SMALL_CONTROL;

#[derive(Default, Clone)]
struct View {
    folded: [bool; 3],
    list: Option<usize>,
    // Keep the selected item stable as new calls arrive at the top.
    detail: Option<(usize, String, usize)>,
}

#[derive(Clone, Copy)]
enum Entry<'a> {
    Plan(&'a Step<'a>, usize, &'a serde_json::Value),
    Tool(&'a Step<'a>),
    Task(&'a Summary),
}

struct Section<'a> {
    title: &'static str,
    limit: usize,
    entries: Vec<(usize, Entry<'a>)>,
}

impl<'a> Entry<'a> {
    fn key(self) -> (&'a str, usize) {
        match self {
            Self::Plan(step, index, _) => (&step.item.id, index),
            Self::Tool(step) => (&step.item.id, 0),
            Self::Task(task) => (&task.id, 0),
        }
    }

    fn full(self) -> &'a str {
        match self {
            Self::Plan(_, _, part) => part["step"].as_str().unwrap_or_default(),
            Self::Tool(step) => {
                let item = step.item;
                if item.text.trim().is_empty() {
                    item.meta["path"]
                        .as_str()
                        .or_else(|| item.meta["title"].as_str())
                        .unwrap_or(tr!("mods-tool"))
                } else {
                    &item.text
                }
            }
            Self::Task(task) => session_title(task),
        }
    }

    fn failed(self) -> bool {
        matches!(self, Self::Tool(step) if step.failed())
    }

    fn done(self) -> bool {
        matches!(self, Self::Plan(_, _, part) if part["status"] == "completed")
    }
}

fn status(session: &Summary, prefs: &Prefs) -> &'static str {
    if session.status == Status::Blocked {
        tr!("mods-waiting")
    } else {
        sidebar::groups()
            .get(group(session, prefs))
            .copied()
            .unwrap_or(tr!("closed"))
    }
}

impl Panel<'_> {
    fn activity(
        &self,
        ui: &mut Ui,
        rows: &[Row<'_>],
        (start, question): (usize, &Item),
        expanded: &mut HashSet<String>,
    ) -> Option<usize> {
        let mut plan = Vec::new();
        let mut calls = Vec::new();
        let mut tasks = Vec::new();
        for (row, entry) in rows.iter().enumerate() {
            match entry {
                Row::Task(task) => tasks.push((row, Entry::Task(task))),
                Row::Steps(steps) if row > start && steps[0].item.turn_id == question.turn_id => {
                    for step in steps {
                        let item = step.item;
                        if item.kind == Kind::Plan
                            && let Some(parts) =
                                item.meta["plan"].as_array().filter(|p| !p.is_empty())
                        {
                            plan.clear();
                            plan.extend(
                                parts
                                    .iter()
                                    .enumerate()
                                    .map(|(index, part)| (row, Entry::Plan(step, index, part))),
                            );
                        }
                        if item.kind == Kind::ToolCall {
                            calls.push((row, Entry::Tool(step)));
                        }
                    }
                }
                _ => {}
            }
        }

        if plan.is_empty() && calls.is_empty() && tasks.is_empty() {
            ui.row().items_center().gap(space::SM).children(|ui| {
                sidebar::compact_status(ui, group(self.session, self.prefs));
                ui.text(status(self.session, self.prefs))
                    .type_style(d::LABEL);
            });
            return None;
        }
        calls.reverse();
        let sections = [
            Section {
                title: tr!("mods-checklist"),
                limit: 4,
                entries: plan,
            },
            Section {
                title: tr!("mods-tools"),
                limit: 4,
                entries: calls,
            },
            Section {
                title: tr!("mods-tasks"),
                limit: 2,
                entries: tasks,
            },
        ];
        let key = (&question.session, &question.id);
        let mut view = ui.local(key, View::default);
        let selected = view.detail.as_ref().and_then(|(section, id, part)| {
            sections[*section]
                .entries
                .iter()
                .copied()
                .find(|(_, e)| e.key() == (id.as_str(), *part))
        });
        if let Some((row, entry)) = selected {
            if ui.key(("detail", entry.key()), |ui| detail(ui, entry, &mut view)) {
                if let Entry::Tool(step) | Entry::Plan(step, _, _) = entry {
                    rows[row].reveal(step, expanded);
                }
                return Some(row);
            }
        } else if let Some(index) = view.list.filter(|&i| !sections[i].entries.is_empty()) {
            view.detail = None;
            let entries = &sections[index].entries;
            let height = (ui.window_size().1 - 200.)
                .clamp(84., 308.)
                .min(entries.len() as f32 * LINE as f32);
            ui.key(("list", index), |ui| {
                ui.list(entries.len())
                    .row_height(LINE)
                    .h(height)
                    .scrollbar_gutter()
                    .show(|ui, i| {
                        self.line(ui, index, entries[i].1, &mut view);
                    });
                ui.row().w_fill().items_center().children(|ui| {
                    if back(ui) {
                        view.list = None;
                    }
                    ui.spacer();
                    ui.text(tr!("mods-count", count = entries.len()))
                        .muted()
                        .type_style(d::CAPTION);
                });
            });
        } else {
            view.list = None;
            view.detail = None;
            for (index, section) in sections.iter().enumerate() {
                if !section.entries.is_empty() {
                    ui.key(("section", index), |ui| {
                        ui.column().w_fill().children(|ui| {
                            section.header(ui, index, &mut view);
                            if !view.folded[index] {
                                let first = section
                                    .entries
                                    .iter()
                                    .take_while(|(_, e)| e.done())
                                    .count()
                                    .saturating_sub(1)
                                    .min(section.entries.len().saturating_sub(section.limit));
                                for &(_, entry) in
                                    section.entries.iter().skip(first).take(section.limit)
                                {
                                    ui.key(entry.key(), |ui| {
                                        self.line(ui, index, entry, &mut view)
                                    });
                                }
                            }
                        });
                    });
                }
            }
        }
        ui.local_mut(key, View::default, |slot| *slot = view);
        None
    }

    fn line(&self, ui: &mut Ui, index: usize, entry: Entry<'_>, view: &mut View) {
        let t = ui.theme();
        let (verb, text) = match entry {
            Entry::Tool(step) => tool_label(step, entry.full()),
            Entry::Task(task) => (
                self.prefs.agent_name(task),
                preview(entry.full()).to_owned(),
            ),
            Entry::Plan(..) => ("", preview(entry.full()).to_owned()),
        };
        let label = format!("{} {text}", preview(verb));
        ui.stack().w_fill().h(LINE).children(|ui| {
            if ui
                .button("")
                .small()
                .ghost()
                .w_fill()
                .aria_label(label.trim())
                .clicked()
            {
                view.select(index, entry);
            }
            ui.row()
                .fill()
                .px(space::XS)
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    match entry {
                        Entry::Task(task) => {
                            if let Some(bot) = task
                                .bot_id
                                .as_ref()
                                .and_then(|id| self.bots.iter().find(|bot| &bot.id == id))
                            {
                                crate::bot::avatar(ui, bot, d::BODY.line);
                            } else {
                                agent::mark(ui, &task.provider);
                            }
                        }
                        Entry::Plan(_, _, part) => {
                            let (glyph, ink) = match part["status"].as_str() {
                                Some("completed") => (I::Success, t.success),
                                Some("inProgress") => (I::Clock, t.accent),
                                _ => (I::Circle, t.muted_foreground),
                            };
                            ui.icon(glyph).size(d::ICON).text_color(ink);
                        }
                        Entry::Tool(step) => {
                            let (glyph, ink) = if step.failed() {
                                (I::Alert, t.danger)
                            } else {
                                match step.item.state {
                                    State::Streaming | State::Pending => (I::Clock, t.accent),
                                    State::Cancelled => (I::Ban, t.muted_foreground),
                                    _ => (step.glyph(), t.muted_foreground),
                                }
                            };
                            ui.icon(glyph).size(d::ICON).text_color(ink);
                        }
                    }
                    if !verb.is_empty() {
                        ui.row().max_w(96).children(|ui| {
                            ui.text(preview(verb))
                                .type_style(d::LABEL)
                                .muted()
                                .truncate();
                        });
                    }
                    ui.text(text).type_style(d::LABEL).w_fill().truncate();
                    if let Entry::Task(task) = entry {
                        ui.text(status(task, self.prefs))
                            .muted()
                            .type_style(d::CAPTION);
                    } else {
                        duration(ui, entry, false);
                    }
                });
        });
    }
}

impl View {
    fn select(&mut self, index: usize, entry: Entry<'_>) {
        let (id, part) = entry.key();
        self.detail = Some((index, id.to_owned(), part));
    }
}

impl Section<'_> {
    fn header(&self, ui: &mut Ui, index: usize, view: &mut View) {
        let t = ui.theme();
        let plan = matches!(self.entries[0].1, Entry::Plan(..));
        let count = self.entries.len();
        let done = self.entries.iter().filter(|(_, e)| e.done()).count();
        let failures = self.entries.iter().filter(|(_, e)| e.failed()).count();
        let folded = view.folded[index];
        ui.row()
            .w_fill()
            .h(LINE)
            .gap(space::XS)
            .items_center()
            .children(|ui| {
                let (toggle, area) = ui
                    .row()
                    .items_center()
                    .gap(space::XS)
                    .children_with_response(|ui| {
                        ui.text(self.title).type_style(d::CONTROL).font_semibold();
                        ui.row()
                            .px(6)
                            .h(d::LABEL.line)
                            .rounded_full()
                            .bg(t.muted)
                            .items_center()
                            .children(|ui| {
                                let label = if plan {
                                    format!("{done}/{count}")
                                } else {
                                    count.to_string()
                                };
                                ui.text(label).type_style(d::CAPTION).muted();
                            });
                        let (glyph, action) = if folded {
                            (I::ChevronRight, tr!("expand"))
                        } else {
                            (I::ChevronDown, tr!("collapse"))
                        };
                        icon(ui, glyph, &format!("{action} · {}", self.title))
                    });
                if toggle || crate::click(ui, &area) {
                    view.folded[index] = !folded;
                }
                ui.spacer();
                if plan {
                    let segments = count.min(8);
                    ui.row().w(60).gap(space::XXS).children(|ui| {
                        for i in 0..segments {
                            let ink = if (i + 1) * count <= done * segments {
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
                }
                if failures > 0 {
                    let mut fail_theme = t;
                    fail_theme.foreground = t.danger;
                    if ui.with_theme(fail_theme, |ui| {
                        ui.button(tr!("mods-tools-failed", failures = failures))
                            .small()
                            .ghost()
                            .clicked()
                    }) && let Some((_, entry)) = self.entries.iter().find(|(_, e)| e.failed())
                    {
                        view.select(index, *entry);
                    }
                }
                if count > self.limit
                    && ui
                        .button(tr!("mods-all"))
                        .small()
                        .ghost()
                        .aria_label(format!("{} {}", tr!("mods-all"), self.title))
                        .clicked()
                {
                    view.list = Some(index);
                }
            });
    }
}

// Limit shaping and accessibility labels even for a single, very long argument.
fn preview(text: &str) -> &str {
    let end = text
        .char_indices()
        .nth(80)
        .map_or(text.len(), |(end, _)| end);
    text[..end].lines().next().unwrap_or_default().trim()
}

fn tool_label(step: &Step<'_>, full: &str) -> (&'static str, String) {
    let item = step.item;
    let title = item.meta["title"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(full);
    let path = item.meta["path"].as_str().filter(|s| !s.trim().is_empty());
    let (verb, source) = match step.glyph() {
        I::Terminal => {
            let command = preview(full.trim_start())
                .split_whitespace()
                .take(3)
                .enumerate()
                .filter(|(i, arg)| *i == 0 || !arg.starts_with('-'))
                .map(|(_, word)| word)
                .collect::<Vec<_>>()
                .join(" ");
            return (tr!("mods-run"), command);
        }
        I::FileText => (tr!("read"), path.unwrap_or(title)),
        I::FileDiff => (tr!("edit"), path.unwrap_or(title)),
        I::Search | I::Globe => (tr!("search"), title),
        I::Folder => (tr!("list-directory"), path.unwrap_or(title)),
        _ => ("", title),
    };
    let mut summary = source.trim();
    if path.is_none()
        && let Some(rest) = summary
            .strip_prefix(verb)
            .filter(|s| s.starts_with(char::is_whitespace))
            .map(str::trim_start)
            .filter(|s| !s.is_empty())
    {
        summary = rest;
    }
    if matches!(step.glyph(), I::FileText | I::FileDiff | I::Folder) {
        summary = summary
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(summary);
    }
    (verb, preview(summary).to_owned())
}

fn duration(ui: &mut Ui, entry: Entry<'_>, detail: bool) {
    let Entry::Tool(step) = entry else { return };
    let Some(ms) = step.item.meta["duration_ms"].as_u64() else {
        return;
    };
    let time = match ms {
        ..1000 => format!("{ms} ms"),
        1000..60000 => tr!(
            "elapsed-seconds",
            seconds = format!("{:.1}", ms as f32 / 1000.)
        ),
        _ => format!("{}:{:02}", ms / 60000, ms / 1000 % 60),
    };
    if step.failed() {
        let label = if detail {
            format!("{}{time}", tr!("failed-prefix"))
        } else {
            time
        };
        let color = ui.theme().danger;
        ui.text(label).type_style(d::CAPTION).text_color(color);
    } else {
        ui.text(time).type_style(d::CAPTION).muted();
    }
}

fn back(ui: &mut Ui) -> bool {
    ui.button(tr!("back"))
        .small()
        .ghost()
        .icon(I::ChevronLeft)
        .clicked()
}

fn detail(ui: &mut Ui, entry: Entry<'_>, view: &mut View) -> bool {
    let text = entry.full();
    ui.scroll()
        .w_fill()
        .max_h(180)
        .scrollbar_gutter()
        .children(|ui| {
            let content = ui.text(text).type_style(d::LABEL).w_fill();
            if matches!(entry, Entry::Tool(_)) {
                content.mono().selectable();
            } else {
                content.selectable();
            }
        });
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::XS)
        .children(|ui| {
            if back(ui) {
                view.detail = None;
            }
            ui.spacer();
            duration(ui, entry, true);
            if icon(ui, I::Copy, tr!("mods-copy")) {
                ui.copy_text(text);
                ui.toast(tr!("copied"));
            }
            let jump = if matches!(entry, Entry::Task(_)) {
                tr!("open-task")
            } else {
                tr!("mods-locate")
            };
            ui.button(jump)
                .small()
                .ghost()
                .icon(I::ArrowUpRight)
                .clicked()
        })
}
