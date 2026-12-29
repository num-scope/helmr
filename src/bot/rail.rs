use super::*;
use crate::sidebar;
use std::collections::HashSet;

#[derive(Default)]
pub struct Rail {
    scroll: sidebar::SidebarScroll,
    folded: HashSet<String>,
    hovered: Option<String>,
    filter: usize,
    host: String,
}

impl Rail {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        open: &mut bool,
        close: &mut sidebar::close::CloseAgent,
    ) {
        if self.host != m.prefs.host {
            *self = Self {
                host: m.prefs.host.clone(),
                ..Default::default()
            };
        }
        let t = ui.theme();
        let enabled = m.online && m.bots_enabled && m.prefs.settings.show_bots;
        if !enabled || m.bots.is_empty() {
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .gap(space::SM)
                .children(|ui| {
                    crate::sidebar::empty_view_icon(ui, crate::workspace::View::Bots);
                    let message = if !m.online {
                        tr!("host-disconnected")
                    } else if !m.bots_enabled {
                        tr!("host-bots-disabled")
                    } else if !m.prefs.settings.show_bots {
                        tr!("bots-are-hidden")
                    } else {
                        tr!("no-bots-yet")
                    };
                    ui.text(message).type_style(d::LABEL).muted();
                    if enabled {
                        if ui
                            .button(tr!("new-bot"))
                            .icon(I::Plus)
                            .primary()
                            .small()
                            .clicked()
                        {
                            m.bot_pick = Some(Intent::Edit(Preset::default()));
                        }
                        if ui
                            .button(tr!("browse-templates"))
                            .icon(I::Layers)
                            .ghost()
                            .small()
                            .clicked()
                        {
                            m.bot_pick = Some(Intent::Templates);
                        }
                    } else if m.online && !m.bots_enabled {
                        if ui
                            .button(tr!("enable-bots"))
                            .small()
                            .outline()
                            .disabled(m.saving_bot)
                            .clicked()
                        {
                            ui.open_dialog("enable-bots");
                        }
                        if !m.bot_error.is_empty() {
                            ui.text(&m.bot_error)
                                .w_fill()
                                .type_style(d::CAPTION)
                                .muted();
                        }
                    } else if m.online && ui.button(tr!("show-bots")).small().outline().clicked() {
                        m.prefs.settings.show_bots = true;
                        m.prefs.save();
                    }
                });

            return;
        }
        let mut selected = None;
        let activity = sessions(m);
        let matches = |bot: &Preset, filter: usize| match filter {
            1 => activity
                .get(bot.id.as_str())
                .is_some_and(|jobs| jobs.iter().any(|s| s.status == Status::Blocked)),
            2 => bot.every_minutes > 0 && !bot.paused,
            3 => bot.paused,
            _ => true,
        };
        let narrow = d::narrow_sidebar(ui);
        let filters = [
            tr!("all-bots"),
            tr!("needs-attention"),
            tr!("scheduled"),
            tr!("paused"),
        ];
        let counts =
            std::array::from_fn::<_, 4, _>(|i| m.bots.iter().filter(|bot| matches(bot, i)).count());
        ui.row()
            .w_fill()
            .h(d::SIDEBAR_HEADER)
            .items_center()
            .gap(space::XS)
            .children(|ui| {
                let label = filters[self.filter];
                let trigger = sidebar::Selector::Filter.button(
                    ui,
                    label,
                    Some(&tr!("filter-bots-filter", filter = label)),
                );
                ui.dropdown_menu(&trigger).children(|ui| {
                    for (index, label) in filters.iter().enumerate() {
                        if index == 1 {
                            ui.menu_separator();
                        }
                        if sidebar::filter_item(
                            ui,
                            label,
                            counts[index],
                            tr!("bots"),
                            self.filter == index,
                        ) {
                            self.filter = index;
                        }
                    }
                });
                ui.spacer();
                let mut theme = ui.theme();
                theme.spacing = d::SIDEBAR_ICON_INSET as f32 / 1.25;
                if ui.with_theme(theme, |ui| {
                    ui.button(tr!("manage"))
                        .aria_label(tr!("manage-bots"))
                        .ghost()
                        .small()
                        .clicked()
                }) {
                    *open = true;
                }
            });
        let active = if m.prefs.selected.is_empty() {
            m.choice().map(|b| b.id.as_str())
        } else {
            m.summaries
                .get(&m.prefs.selected)
                .and_then(|s| s.bot_id.as_deref())
        };
        let mut ordered: Vec<_> = m
            .bots
            .iter()
            .filter(|bot| matches(bot, self.filter))
            .collect();
        ordered.sort_by_key(|b| (&b.group, &b.name));
        let mut toggle = None;

        let mut jump = None;
        let mut hovered = None;
        self.scroll.show(ui, |ui| {
            if ordered.is_empty() {
                ui.column()
                    .w_fill()
                    .pt(space::XXL)
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        ui.text(tr!("no-bots-match-this-filter"))
                            .type_style(d::CAPTION)
                            .muted();
                        if ui.button(tr!("view-all")).ghost().small().clicked() {
                            self.filter = 0;
                        }
                    });
            }
            let tree = ordered.iter().any(|b| {
                activity
                    .get(b.id.as_str())
                    .is_some_and(|jobs| jobs.iter().any(|s| !s.bot_home))
            });
            for group in ordered.chunk_by(|a, b| a.group == b.group) {
                let key = &group[0].group;
                if !key.is_empty() {
                    let folded = m.prefs.workspace.collapsed_bot_groups.contains(key);
                    let (_, header) = ui
                        .row()
                        .w_fill()
                        .h(d::SMALL_CONTROL)
                        .pl(d::SIDEBAR_ICON_INSET)
                        .gap(space::SM)
                        .items_center()
                        .rounded(d::radius::ROW)
                        .hover(|s| s.bg(t.foreground.alpha(0.05)))
                        .children_with_response(|ui| {
                            ui.icon(if folded {
                                I::ChevronRight
                            } else {
                                I::ChevronDown
                            })
                            .size(d::ICON)
                            .text_color(t.muted_foreground);
                            ui.text(key)
                                .w_fill()
                                .truncate()
                                .type_style(d::CAPTION)
                                .muted();
                            if folded {
                                let jobs = group
                                    .iter()
                                    .filter_map(|b| activity.get(b.id.as_str()))
                                    .flatten()
                                    .map(|s| crate::group(s, &m.prefs));
                                if let Some(priority) = jobs.min().filter(|&v| v < 4) {
                                    sidebar::compact_status(ui, priority);
                                }
                            }
                            sidebar::sidebar_count(ui, group.len(), None);
                        });
                    if crate::click(ui, &header) {
                        toggle = Some(key.clone());
                    }
                    if folded {
                        continue;
                    }
                }
                for &bot in group {
                    let jobs = activity
                        .get(bot.id.as_str())
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    let tasks = jobs.iter().copied().filter(|s| !s.bot_home);
                    let task_count = tasks.clone().count();
                    let current = active == Some(&bot.id)
                        && (self.folded.contains(&bot.id)
                            || !tasks.clone().take(4).any(|s| s.id == m.prefs.selected));
                    let expanded = !self.folded.contains(&bot.id);
                    let reveal = current || self.hovered.as_ref() == Some(&bot.id);
                    ui.key(&bot.id, |ui| {
                        let mut fold = false;
                        let (opened, row) = ui
                            .row()
                            .w_fill()
                            .h(d::DETAIL_ROW)
                            .pl(if tree { 0 } else { d::SIDEBAR_ICON_INSET })
                            .gap(space::SM)
                            .items_center()
                            .rounded(d::radius::ROW)
                            .bg(t.accent.alpha(if current { 0.11 } else { 0. }))
                            .hover(|s| s.bg(t.accent.alpha(if current { 0.13 } else { 0.06 })))
                            .children_with_response(|ui| {
                                if tree {
                                    ui.row()
                                        .w(d::SMALL_CONTROL)
                                        .mr(-d::SIDEBAR_ICON_INSET)
                                        .items_center()
                                        .children(|ui| {
                                            if task_count > 0 {
                                                let label = tr!(
                                                    "bot-task-count",
                                                    action = if expanded {
                                                        tr!("collapse")
                                                    } else {
                                                        tr!("expand")
                                                    },
                                                    task_count = task_count
                                                );
                                                fold = ui
                                                    .button(&label)
                                                    .aria_label(&label)
                                                    .tooltip(&label)
                                                    .icon(if expanded {
                                                        I::ChevronDown
                                                    } else {
                                                        I::ChevronRight
                                                    })
                                                    .icon_only()
                                                    .small()
                                                    .ghost()
                                                    .clicked();
                                            }
                                        });
                                }
                                avatar(ui, bot, if narrow { d::SMALL_CONTROL } else { d::ROW });
                                let detail = if let Some(activity) = workload(jobs) {
                                    if bot.paused {
                                        format!("{} · {activity}", tr!("paused"))
                                    } else {
                                        activity
                                    }
                                } else if bot.paused {
                                    tr!("paused").into()
                                } else if bot.last_error.is_some() {
                                    tr!("scheduled-task-failed").into()
                                } else if bot.every_minutes > 0 {
                                    if narrow {
                                        editor::interval(bot).into()
                                    } else {
                                        editor::activity(bot)
                                    }
                                } else if narrow {
                                    if bot.folder.is_empty() {
                                        provider_name(&bot.provider).to_owned()
                                    } else {
                                        crate::folder(&bot.folder).to_owned()
                                    }
                                } else {
                                    format!(
                                        "{} · {}",
                                        editor::project_name(m, bot),
                                        provider_name(&bot.provider)
                                    )
                                };
                                let mut controls = |ui: &mut Ui| {
                                    let status = jobs
                                        .iter()
                                        .find(|s| {
                                            !expanded
                                                || s.bot_home
                                                || !tasks
                                                    .clone()
                                                    .take(4)
                                                    .any(|task| task.id == s.id)
                                        })
                                        .map(|s| crate::group(s, &m.prefs))
                                        .filter(|g| *g < 4);
                                    if reveal {
                                        if bot.paused {
                                            if icon(ui, I::Play, tr!("resume-bot")) {
                                                selected = Some(Intent::Toggle(bot.clone()));
                                            }
                                        } else if icon(ui, I::Plus, tr!("new-task")) {
                                            selected = Some(Intent::Task(bot.clone()));
                                        }
                                    }
                                    let menu = ui
                                        .stack()
                                        .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
                                        .items_center()
                                        .justify_center()
                                        .children(|ui| {
                                            let menu = sidebar::row_actions(
                                                ui,
                                                tr!("bot-actions"),
                                                reveal,
                                            );
                                            if !reveal {
                                                if let Some(level) = status {
                                                    sidebar::trailing_status(ui, level);
                                                } else if bot.last_error.is_some() && !bot.paused {
                                                    sidebar::trailing_icon(ui, I::Alert, t.warning);
                                                }
                                            }
                                            menu
                                        });
                                    ui.dropdown_menu(&menu)
                                        .side(cpui::Side::Right)
                                        .children(|ui| {
                                            if let Some(action) = actions(ui, bot) {
                                                selected = Some(action);
                                            }
                                        })
                                        .is_some()
                                };
                                let name = |ui: &mut Ui| {
                                    ui.text(&bot.name)
                                        .type_style(d::LABEL)
                                        .font_medium()
                                        .w_fill()
                                        .truncate();
                                };
                                let subtitle = |ui: &mut Ui| {
                                    ui.text(&detail)
                                        .type_style(d::CAPTION)
                                        .muted()
                                        .w_fill()
                                        .truncate();
                                };
                                if narrow {
                                    ui.column().w_fill().gap(0).children(|ui| {
                                        name(ui);
                                        ui.row()
                                            .w_fill()
                                            .h(d::SMALL_CONTROL)
                                            .items_center()
                                            .children(|ui| {
                                                subtitle(ui);
                                                controls(ui)
                                            })
                                    })
                                } else {
                                    ui.column().w_fill().gap(space::XXS).children(|ui| {
                                        name(ui);
                                        subtitle(ui);
                                    });
                                    controls(ui)
                                }
                            });
                        if row.hovered() || opened {
                            hovered = Some(bot.id.clone());
                        }
                        ui.context_menu(&row).children(|ui| {
                            if let Some(action) = actions(ui, bot) {
                                selected = Some(action);
                            }
                        });
                        if !fold && selected.is_none() && !opened && crate::click(ui, &row) {
                            selected = Some(if bot.paused && home(m, &bot.id).is_none() {
                                Intent::Jobs(bot.clone())
                            } else {
                                Intent::Home(bot.clone())
                            });
                        }

                        if task_count > 0 && expanded {
                            for job in tasks.take(4) {
                                let row = task_row(ui, m, job, None);
                                ui.context_menu(&row)
                                    .children(|ui| close.menu_item(ui, m, job));
                                if crate::click(ui, &row) {
                                    jump = Some(job.id.clone());
                                }
                            }
                            if task_count > 4
                                && ui
                                    .button(tr!("bot-view-all-tasks", task_count = task_count))
                                    .ghost()
                                    .small()
                                    .w_fill()
                                    .clicked()
                            {
                                selected = Some(Intent::Jobs(bot.clone()));
                            }
                        }
                        if fold {
                            ui.request_repaint();
                            if expanded {
                                self.folded.insert(bot.id.clone());
                            } else {
                                self.folded.remove(&bot.id);
                            }
                        }
                    });
                }
            }
        });
        if hovered != self.hovered {
            self.hovered = hovered;
            ui.request_repaint();
        }
        if let Some(key) = toggle {
            let groups = &mut m.prefs.workspace.collapsed_bot_groups;
            if !groups.remove(&key) {
                groups.insert(key);
            }
            m.prefs.save();
            ui.request_repaint();
        }
        if let Some(session) = jump {
            m.select(session);
        }
        if let Some(intent) = selected {
            m.bot_pick = Some(intent);
        }
    }
}
