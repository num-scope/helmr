use super::compact_status;
use crate::{
    I, Model, Prefs, Status, Summary, agent, click,
    design::{self as d, Typography, radius, space},
    group, session_title,
};
use cpui::{Response, Ui};
use std::collections::HashMap;

const RECENT: usize = 5;

#[derive(Default)]
pub(super) struct SpaceActivity<'a> {
    pub levels: HashMap<&'a str, usize>,
    sessions: HashMap<&'a str, Vec<(&'a Summary, usize)>>,
    pub select: Option<String>,
    pub pin: Option<String>,
    pub expand: Option<(String, bool)>,
}

pub(super) fn draw_guides(ui: &mut Ui, depth: i32) {
    let color = ui.theme().foreground.alpha(0.1);
    for n in 0..depth {
        ui.column()
            .absolute()
            .left(d::SMALL_CONTROL / 2 + n * d::PROJECT_INDENT)
            .inset_y(0)
            .w(1)
            .bg(color)
            .children(|_| {});
    }
}

impl<'a> SpaceActivity<'a> {
    pub fn new(m: &'a Model) -> Self {
        let mut activity = Self::default();
        let workspace = &m.prefs.workspace;
        for s in m.summaries.values().filter(|s| s.status != Status::Closed) {
            let level = group(s, &m.prefs);
            // Only status rolls up to the project. Each conversation belongs to one checkout.
            activity
                .sessions
                .entry(&s.cwd)
                .or_default()
                .push((s, level));
            if m.online {
                let root = workspace.root(&s.cwd);
                let parent = activity.levels.entry(root).or_insert(level);
                *parent = (*parent).min(level);
                if root != s.cwd {
                    let child = activity.levels.entry(&s.cwd).or_insert(level);
                    *child = (*child).min(level);
                }
            }
        }
        for sessions in activity.sessions.values_mut() {
            sessions.sort_unstable_by_key(|(s, _)| {
                (
                    !workspace.pinned.contains(&s.id),
                    std::cmp::Reverse(s.updated_at),
                    &s.id,
                )
            });
        }
        activity
    }

    pub fn has_sessions(&self, folder: &str) -> bool {
        self.sessions.contains_key(folder)
    }

    pub fn summary(&self, ui: &mut Ui, folder: &str) {
        if let Some(&level) = self.levels.get(folder) {
            ui.row()
                .pr(space::SM)
                .children(|ui| compact_status(ui, level));
        }
    }

    pub fn rows(&mut self, ui: &mut Ui, m: &Model, folder: &str, depth: i32, follow: bool) {
        let Some(sessions) = self.sessions.get(folder) else {
            return;
        };
        let p = &m.prefs;
        let t = ui.theme();
        let mut expanded = m.expanded_history.contains(folder);
        if follow
            && !expanded
            && sessions
                .iter()
                .skip(RECENT)
                .any(|(s, _)| s.id == p.selected)
        {
            expanded = true;
            self.expand = Some((folder.into(), true));
        }
        let count = if expanded { sessions.len() } else { RECENT };
        for &(s, level) in sessions.iter().take(count) {
            ui.key(("space-agent", &s.id), |ui| {
                let active = p.selected == s.id;
                let title = session_title(s);
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .h(d::ROW)
                    .pl(d::SMALL_CONTROL + d::PROJECT_INDENT * depth)
                    .pr(space::SM)
                    .gap(space::SM)
                    .items_center()
                    .rounded(radius::ROW)
                    .bg(t.accent.alpha(if active { 0.11 } else { 0. }))
                    .hover(|r| r.bg(t.accent.alpha(if active { 0.13 } else { 0.06 })))
                    .children_with_response(|ui| {
                        draw_guides(ui, depth);
                        agent::mark(ui, &s.provider);
                        let label = ui.text(title).type_style(d::LABEL).w_fill().truncate();
                        if active || matches!(level, 0 | 3) {
                            label.font_medium();
                        } else {
                            label.text_color(t.foreground.mix(t.background, 0.23));
                        }
                        if p.workspace.pinned.contains(&s.id) {
                            ui.icon(I::Pin)
                                .size(d::STATUS_ICON)
                                .text_color(t.muted_foreground);
                        }
                        if m.online {
                            compact_status(ui, level);
                        }
                    });
                if agent_menu(ui, &row, p, s) {
                    self.pin = Some(s.id.clone());
                }
                if active && follow {
                    ui.scroll_into_view(&row);
                }
                if click(ui, &row) {
                    self.select = Some(s.id.clone());
                }
            });
        }
        if sessions.len() > RECENT {
            ui.key(("history-more", folder), |ui| {
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .h(d::ROW)
                    .pl(d::SMALL_CONTROL + d::PROJECT_INDENT * depth)
                    .pr(space::SM)
                    .gap(space::SM)
                    .items_center()
                    .rounded(radius::ROW)
                    .hover(|r| r.bg(t.foreground.alpha(0.06)))
                    .children_with_response(|ui| {
                        draw_guides(ui, depth);
                        ui.icon(if expanded {
                            I::ChevronUp
                        } else {
                            I::ChevronDown
                        })
                        .size(d::STATUS_ICON)
                        .text_color(t.muted_foreground);
                        ui.text(if expanded { "收起" } else { "展开更多" })
                            .type_style(d::LABEL)
                            .muted();
                        if !expanded {
                            ui.text(format!("{}", sessions.len() - RECENT))
                                .type_style(d::CAPTION)
                                .muted();
                        }
                    });
                if click(ui, &row) {
                    self.expand = Some((folder.into(), !expanded));
                    ui.request_repaint();
                }
            });
        }
    }
}

pub(super) fn agent_menu(ui: &mut Ui, row: &Response, p: &Prefs, s: &Summary) -> bool {
    let pinned = p.workspace.pinned.contains(&s.id);
    ui.context_menu(row)
        .children(|ui| {
            let toggle = ui
                .menu_item(if pinned {
                    "取消置顶"
                } else {
                    "置顶智能体"
                })
                .icon(if pinned { I::PinOff } else { I::Pin })
                .clicked();
            ui.menu_separator();
            crate::actions::project_menu(ui, &s.cwd, p);
            toggle
        })
        .unwrap_or(false)
}

pub(super) fn toggle_agent_pin(prefs: &mut Prefs, id: String) {
    if !prefs.workspace.pinned.remove(&id) {
        prefs.workspace.pinned.insert(id);
    }
    prefs.save();
}
