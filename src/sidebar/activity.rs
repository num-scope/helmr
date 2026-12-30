use super::trailing_status;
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
        for s in m
            .summaries
            .values()
            .filter(|s| !s.chat && s.status != Status::Closed)
        {
            let level = group(s, &m.prefs);
            // Only status rolls up to the project. Each conversation belongs to one checkout.
            activity
                .sessions
                .entry(&s.cwd)
                .or_default()
                .push((s, level));
            if m.online && level < 4 {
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
                .pr(d::SIDEBAR_ICON_INSET)
                .children(|ui| trailing_status(ui, level));
        }
    }

    pub fn rows(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        folder: &str,
        depth: i32,
        follow: bool,
        close: &mut super::close::CloseAgent,
    ) {
        let Some(sessions) = self.sessions.get(folder) else {
            return;
        };
        let p = &m.prefs;
        let t = ui.theme();
        let mut expanded = depth == 0 || m.expanded_history.contains(folder);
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
                let focus = crate::motion::state(ui, "selected", active);
                let title = session_title(s);
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .h(d::ROW)
                    .pl(d::SIDEBAR_LABEL_INSET + d::PROJECT_INDENT * depth)
                    .pr(d::SIDEBAR_ICON_INSET)
                    .gap(space::SM)
                    .items_center()
                    .rounded(radius::ROW)
                    .bg(t.accent.alpha(0.11 * focus))
                    .hover(|r| r.bg(t.accent.alpha(0.06 + 0.07 * focus)))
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
                        if m.online && level < 4 {
                            trailing_status(ui, level);
                        }
                    });
                if agent_menu(ui, &row, m, s, close) {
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
        if depth > 0 && sessions.len() > RECENT {
            ui.key(("history-more", folder), |ui| {
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .h(d::ROW)
                    .pl(d::SIDEBAR_LABEL_INSET + d::PROJECT_INDENT * depth)
                    .pr(d::SIDEBAR_ICON_INSET)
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
                        .size(d::ICON)
                        .text_color(t.muted_foreground);
                        ui.text(if expanded {
                            tr!("collapse")
                        } else {
                            tr!("show-more")
                        })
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

pub(super) fn agent_menu(
    ui: &mut Ui,
    row: &Response,
    m: &Model,
    s: &Summary,
    close: &mut super::close::CloseAgent,
) -> bool {
    let p = &m.prefs;
    let pinned = p.workspace.pinned.contains(&s.id);
    ui.context_menu(row)
        .children(|ui| {
            let toggle = ui
                .menu_item(if pinned {
                    tr!("unpin")
                } else {
                    tr!("pin-agent")
                })
                .icon(if pinned { I::PinOff } else { I::Pin })
                .clicked();
            ui.menu_separator();
            crate::actions::project_menu(ui, &s.cwd, p);
            if s.chat {
                if ui.menu_item(tr!("rename")).icon(I::Edit).clicked() {
                    close.rename =
                        Some((p.host.clone(), s.id.clone(), session_title(s).to_owned()));
                    ui.open_dialog("rename-chat");
                }
            } else {
                super::copy_project_name_item(ui, p.workspace.name(&s.cwd));
            }
            ui.menu_separator();
            close.menu_item(ui, m, s);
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

impl super::Navigation {
    pub(super) fn chats(&mut self, ui: &mut Ui, m: &mut Model) {
        use time::OffsetDateTime;
        let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
        let groups = [
            tr!("chat-pinned"),
            tr!("chat-today"),
            tr!("chat-yesterday"),
            tr!("chat-earlier"),
        ];
        let mut activity = SpaceActivity::default();
        for s in m
            .summaries
            .values()
            .filter(|s| s.chat && s.status != Status::Closed)
        {
            let date = OffsetDateTime::from_unix_timestamp((s.updated_at / 1000) as i64)
                .ok()
                .map(|at| at.to_offset(now.offset()).date());
            let group_name = if m.prefs.workspace.pinned.contains(&s.id) {
                groups[0]
            } else if date == Some(now.date()) {
                groups[1]
            } else if date == now.date().previous_day() {
                groups[2]
            } else {
                groups[3]
            };
            activity
                .sessions
                .entry(group_name)
                .or_default()
                .push((s, group(s, &m.prefs)));
        }
        if activity.sessions.is_empty() {
            ui.column()
                .fill()
                .justify_center()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    super::empty_view_icon(ui, crate::workspace::View::Chats);
                    ui.text(if m.listings_pending > 0 {
                        tr!("syncing-chats")
                    } else {
                        tr!("start-personal-chat")
                    })
                    .muted()
                    .type_style(d::LABEL);
                });
            return;
        }
        let follow = self.shown_chat != m.prefs.selected;
        self.shown_chat.clone_from(&m.prefs.selected);
        self.project_scroll.show(ui, |ui| {
            for label in groups {
                let Some(rows) = activity.sessions.get_mut(label) else {
                    continue;
                };
                rows.sort_unstable_by_key(|(s, _)| (std::cmp::Reverse(s.updated_at), &s.id));
                super::space_heading(ui, label, rows.len());
                activity.rows(ui, m, label, 0, follow, &mut self.close_agent);
            }
        });
        if let Some(id) = activity.pin {
            toggle_agent_pin(&mut m.prefs, id);
        }
        if let Some(id) = activity.select {
            m.select(id);
        }
    }
}
