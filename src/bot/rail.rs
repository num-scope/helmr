use super::*;
use crate::sidebar;
use std::collections::HashSet;

#[derive(Default)]
pub struct Rail {
    folded: HashSet<String>,
    hovered: Option<String>,
    filter: usize,
    host: String,
}

impl Rail {
    pub fn show(&mut self, ui: &mut Ui, m: &mut Model, open: &mut bool) {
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
                        "主机未连接"
                    } else if !m.bots_enabled {
                        "此主机已停用机器人"
                    } else if !m.prefs.settings.show_bots {
                        "机器人已隐藏"
                    } else {
                        "还没有机器人"
                    };
                    ui.text(message).type_style(d::LABEL).muted();
                    if enabled {
                        if ui
                            .button("新建机器人")
                            .icon(I::Plus)
                            .primary()
                            .small()
                            .clicked()
                        {
                            m.bot_pick = Some(Intent::Edit(Preset::default()));
                        }
                        if ui
                            .button("浏览模板")
                            .icon(I::Layers)
                            .ghost()
                            .small()
                            .clicked()
                        {
                            m.bot_pick = Some(Intent::Templates);
                        }
                    } else if m.online && !m.bots_enabled {
                        if ui
                            .button("启用机器人")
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
                    } else if m.online && ui.button("显示机器人").small().outline().clicked() {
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
        let narrow = ui.window_size().0 < (d::HOST_BRANCH_MIN + d::CHAT_MIN) as f32;
        let filters = ["全部机器人", "待处理", "定时运行", "已暂停"];
        let counts =
            std::array::from_fn::<_, 4, _>(|i| m.bots.iter().filter(|bot| matches(bot, i)).count());
        ui.row()
            .w_fill()
            .h(d::SIDEBAR_HEADER)
            .items_center()
            .gap(space::XS)
            .children(|ui| {
                let trigger = ui
                    .button(filters[self.filter])
                    .icon_end(I::ChevronDown)
                    .ghost()
                    .small()
                    .aria_label(format!("筛选机器人 · {}", filters[self.filter]))
                    .response();
                ui.dropdown_menu(&trigger).children(|ui| {
                    for (index, label) in filters.iter().enumerate() {
                        if index == 1 {
                            ui.menu_separator();
                        }
                        if sidebar::filter_item(
                            ui,
                            label,
                            counts[index],
                            "机器人",
                            self.filter == index,
                        ) {
                            self.filter = index;
                        }
                    }
                });
                ui.spacer();
                if ui
                    .button("管理")
                    .aria_label("管理机器人")
                    .ghost()
                    .small()
                    .clicked()
                {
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
        sidebar::scrolling_list(ui).children(|ui| {
            if ordered.is_empty() {
                ui.column()
                    .w_fill()
                    .pt(space::XXL)
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        ui.text("没有符合条件的机器人")
                            .type_style(d::CAPTION)
                            .muted();
                        if ui.button("查看全部").ghost().small().clicked() {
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
                        .px(space::SM)
                        .gap(space::XS)
                        .items_center()
                        .rounded(d::radius::ROW)
                        .hover(|s| s.bg(t.foreground.alpha(0.05)))
                        .children_with_response(|ui| {
                            ui.icon(if folded {
                                I::ChevronRight
                            } else {
                                I::ChevronDown
                            })
                            .size(d::STATUS_ICON)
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
                            ui.text(group.len()).muted().type_style(d::CAPTION);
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
                            .pl(if tree { 0 } else { space::SM })
                            .gap(if narrow { space::XS } else { space::SM })
                            .items_center()
                            .rounded(d::radius::ROW)
                            .bg(t.accent.alpha(if current { 0.11 } else { 0. }))
                            .hover(|s| s.bg(t.accent.alpha(if current { 0.13 } else { 0.06 })))
                            .children_with_response(|ui| {
                                if tree {
                                    ui.row().w(space::XL).items_center().children(|ui| {
                                        if task_count > 0 {
                                            let label = format!(
                                                "{} {task_count} 个任务",
                                                if expanded { "收起" } else { "展开" }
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
                                                .w(space::XL)
                                                .clicked();
                                        }
                                    });
                                }
                                avatar(ui, bot, if narrow { d::SMALL_CONTROL } else { d::ROW });
                                let detail = if bot.paused {
                                    "已暂停".into()
                                } else if bot.last_error.is_some() {
                                    "定时任务异常".into()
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
                                            if icon(ui, I::Play, "恢复机器人") {
                                                selected = Some(Intent::Toggle(bot.clone()));
                                            }
                                        } else if icon(ui, I::Plus, "新任务") {
                                            selected = Some(Intent::Task(bot.clone()));
                                        }
                                    }
                                    let menu = ui
                                        .stack()
                                        .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
                                        .items_center()
                                        .justify_center()
                                        .children(|ui| {
                                            let menu =
                                                sidebar::row_actions(ui, "机器人操作", reveal);
                                            if !reveal {
                                                if let Some(level) = status {
                                                    sidebar::compact_status(ui, level);
                                                } else if bot.last_error.is_some() && !bot.paused {
                                                    ui.icon(I::Alert)
                                                        .size(d::STATUS_ICON)
                                                        .text_color(t.warning);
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
                                if task_row(ui, m, job, None) {
                                    jump = Some(job.id.clone());
                                }
                            }
                            if task_count > 4
                                && ui
                                    .button(format!("查看全部 {task_count} 个任务"))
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
