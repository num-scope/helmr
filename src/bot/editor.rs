use super::{I, Model, Preset, Typography, d, icon, provider_name, space};
use crate::agent;
use cpui::Ui;

pub(super) fn project_name(m: &Model, bot: &Preset) -> String {
    if bot.folder.is_empty() {
        "跟随当前项目".into()
    } else if let Some(branch) = m.available_trees.get(&bot.folder)
        && m.prefs.workspace.get(&bot.folder).is_none()
    {
        format!("{} · {branch}", m.prefs.workspace.name(&m.prefs.folder))
    } else {
        m.prefs.workspace.agent_label(&bot.folder)
    }
}

pub(super) fn summary(m: &Model, bot: &Preset) -> String {
    let agent = provider_name(&bot.provider);
    let detail = if bot.model.is_empty() {
        agent.to_owned()
    } else {
        crate::models::model_label(agent, &bot.model, bot.model_source.as_ref())
    };
    format!("{} · {detail}", project_name(m, bot))
}

pub(super) fn activity(bot: &Preset) -> String {
    if bot.paused {
        return "已暂停".into();
    }
    let Some(at) = bot.next_run else {
        return "按需运行".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let min = at.saturating_sub(now).div_ceil(60_000);
    let next = match min {
        0 => return "即将执行".into(),
        1..=59 => format!("{min} 分钟后"),
        _ => format!("{} 小时后", min.div_ceil(60)),
    };
    let interval = interval(bot);
    format!("{interval} · {next}运行")
}

pub(super) fn interval(bot: &Preset) -> &'static str {
    match bot.every_minutes {
        60 => "每小时",
        1440 => "每天",
        10080 => "每周",
        _ => "关闭",
    }
}

pub(super) fn issue(m: &Model, b: &Preset) -> Option<&'static str> {
    if !m.online {
        return Some("主机未连接");
    }
    let name = b.name.trim();
    if name.is_empty() {
        return Some("请填写名称");
    }
    if name.chars().count() > 24 || name.contains(char::is_control) {
        return Some("名称最多 24 个字符，不能包含控制字符");
    }
    if m.bots.iter().any(|p| p.id != b.id && p.name == name) {
        return Some("此主机已有同名机器人");
    }
    if b.avatar.trim().chars().count() > 2 {
        return Some("头像最多 2 个字符");
    }
    if b.group.trim().len() > 128 {
        return Some("分组名过长");
    }
    if !b.paused
        && let Err(e) = super::check(b, m)
    {
        return Some(e);
    }
    if b.every_minutes > 0 {
        if b.folder.trim().is_empty() {
            return Some("定时任务需要固定项目");
        }
        if b.task.trim().is_empty() {
            return Some("请填写定时任务内容");
        }
    }
    None
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Section {
    #[default]
    Basics,
    Memory,
    Schedule,
}

#[derive(Default)]
pub(super) struct Form {
    section: Section,
    model_query: String,
    projects: super::ResultSearch,
}

fn identity(ui: &mut Ui, m: &Model, bot: &mut Preset) {
    let t = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            let trigger = if bot.avatar.is_empty() {
                ui.button("选择头像")
                    .aria_label("选择头像")
                    .icon(if bot.provider.is_empty() {
                        I::Smile.into()
                    } else {
                        agent::icon(&bot.provider, t.is_dark())
                    })
                    .icon_only()
                    .outline()
                    .response()
            } else {
                ui.button(format!("{:.2}", bot.avatar))
                    .aria_label("选择头像")
                    .outline()
                    .response()
            };
            ui.popover(&trigger).w(d::SIDEBAR_WIDTH).children(|ui| {
                ui.text_input(&mut bot.avatar)
                    .placeholder("输入头像，最多两个字符")
                    .aria_label("自定义头像")
                    .clearable()
                    .w_fill();
                ui.row().w_fill().gap(space::XS).children(|ui| {
                    for a in ["🔍", "🧭", "🛠", "📝", "💡", "🚀"] {
                        if ui.button(a).small().ghost().w_fill().clicked() {
                            bot.avatar = a.into();
                            ui.close_popover();
                        }
                    }
                });
                if ui.menu_item("使用智能体图标").icon(I::Cpu).clicked() {
                    bot.avatar.clear();
                }
            });
            ui.text_input(&mut bot.name)
                .aria_label("机器人名称")
                .placeholder("机器人名称")
                .w_fill()
                .autofocus();
            let groups = m
                .bots
                .iter()
                .map(|b| &b.group)
                .filter(|s| !s.is_empty())
                .collect::<std::collections::BTreeSet<_>>();
            ui.stack().w(d::BOT_GROUP_WIDTH).h(d::ROW).children(|ui| {
                let entry = ui
                    .text_input(&mut bot.group)
                    .placeholder("分组（可选）")
                    .aria_label("机器人分组")
                    .w_fill();
                if groups.is_empty() {
                    return;
                }
                entry.icon_end(I::ChevronDown);
                let trigger = ui.row().fill().justify_end().items_center().children(|ui| {
                    ui.button("")
                        .ghost()
                        .w(d::ROW)
                        .aria_label("选择已有分组")
                        .response()
                });
                ui.dropdown_menu(&trigger)
                    .align(cpui::Align::End)
                    .children(|ui| {
                        if ui.menu_item("不分组").clicked() {
                            bot.group.clear();
                        }
                        for group in groups {
                            if ui.menu_item(group).clicked() {
                                bot.group = group.clone();
                            }
                        }
                    });
            });
        });
}

fn selector(
    ui: &mut Ui,
    label: &str,
    value: &str,
    glyph: impl Into<cpui::IconSource>,
    enabled: bool,
) -> cpui::Response {
    let theme = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            ui.text(label)
                .w(d::LABEL.size * 4 + space::SM)
                .type_style(d::LABEL);
            ui.stack().w_fill().h(d::ROW).children(|ui| {
                let button = ui
                    .button("")
                    .w_fill()
                    .outline()
                    .disabled(!enabled)
                    .aria_label(format!("{label} · {value}"))
                    .response();
                ui.row()
                    .fill()
                    .items_center()
                    .px(space::MD)
                    .gap(space::SM)
                    .opacity(if enabled { 1. } else { 0.55 })
                    .children(|ui| {
                        agent::draw(ui, glyph.into(), theme.muted_foreground);
                        ui.text(value).type_style(d::LABEL).truncate().w_fill();
                        if enabled {
                            ui.icon(I::ChevronDown)
                                .size(d::STATUS_ICON)
                                .text_color(theme.muted_foreground);
                        }
                    });
                button
            })
        })
}

impl Form {
    pub(super) fn show(&mut self, ui: &mut Ui, m: &mut Model, bot: &mut Preset) {
        identity(ui, m, bot);
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::XS)
            .children(|ui| {
                ui.segmented(&mut self.section).small().children(|s| {
                    s.item(Section::Basics, "基本信息");
                    s.item(Section::Memory, "长期记忆");
                    s.item(Section::Schedule, "定时任务");
                });
                ui.spacer();
                let muted = ui.theme().muted_foreground;
                ui.icon(if m.prefs.host.is_empty() {
                    I::Monitor
                } else {
                    I::Server
                })
                .size(d::STATUS_ICON)
                .text_color(muted);
                ui.text(if m.prefs.host.is_empty() {
                    "此电脑"
                } else {
                    &m.prefs.host
                })
                .type_style(d::CAPTION)
                .truncate()
                .muted();
            });
        let height = (ui.window_size().1 as i32 - 4 * d::DETAIL_ROW - d::SMALL_CONTROL)
            .clamp(3 * d::ROW, 4 * d::DETAIL_ROW - space::XS);
        ui.key(self.section, |ui| {
            ui.scroll()
                .w_fill()
                .h(height)
                .mr(-d::SIDEBAR_LIST_INSET)
                .scrollbar(cpui::Scrollbar::Scroll)
                .scrollbar_gutter()
                .children(|ui| {
                    ui.column()
                        .w_fill()
                        .gap(space::MD)
                        .children(|ui| match self.section {
                            Section::Basics => self.basics(ui, m, bot),
                            Section::Memory => {
                                if bot.memory.is_empty()
                                    && m.capabilities
                                        .get(&bot.provider)
                                        .is_some_and(|c| !c.instructions)
                                {
                                    ui.text("当前智能体不支持长期记忆")
                                        .type_style(d::LABEL)
                                        .muted();
                                    return;
                                }
                                ui.textarea(&mut bot.memory)
                                    .aria_label("长期记忆")
                                    .placeholder("希望它在每次对话中记住的背景、习惯与约定")
                                    .multiline(7)
                                    .max_rows(9)
                                    .w_fill()
                                    .autofocus();
                                ui.text("记忆会随新会话明文保存并发送给模型，请勿填写密钥。")
                                    .type_style(d::CAPTION)
                                    .muted()
                                    .w_fill();
                            }
                            Section::Schedule => self.schedule(ui, m, bot, height),
                        });
                });
        });
    }

    fn basics(&mut self, ui: &mut Ui, m: &mut Model, bot: &mut Preset) {
        let t = ui.theme();
        let menu = selector(
            ui,
            "智能体",
            provider_name(&bot.provider),
            agent::icon(&bot.provider, t.is_dark()),
            !m.providers.is_empty(),
        );
        ui.popover(&menu).w(d::BOT_PICKER_WIDTH).children(|ui| {
            ui.column().w_fill().gap(space::XXS).children(|ui| {
                for provider in &m.providers {
                    let selected = provider == &bot.provider;
                    if agent::menu_item(ui, provider, selected) {
                        ui.close_popover();
                        if selected {
                            continue;
                        }
                        bot.provider = provider.clone();
                        bot.model.clear();
                        bot.model_source = None;
                    }
                }
            });
        });
        if m.providers.is_empty() {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("此主机没有可用的智能体")
                    .muted()
                    .type_style(d::CAPTION);
                if icon(ui, I::Refresh, "重新检测智能体") {
                    m.submit(helmr_protocol::Command::Providers {});
                }
            });
        }
        let can_pick = m
            .capabilities
            .get(&bot.provider)
            .is_some_and(|c| c.model_pick)
            && m.catalogs.contains_key(&bot.provider);
        let label = if !bot.model.is_empty() {
            crate::models::model_label(
                provider_name(&bot.provider),
                &bot.model,
                bot.model_source.as_ref(),
            )
        } else if bot.provider.is_empty() {
            "请先选择智能体".to_owned()
        } else {
            "跟随智能体配置".to_owned()
        };
        let trigger = selector(ui, "模型", &label, I::Layers, can_pick);
        if trigger.clicked() {
            self.model_query.clear();
            m.request_models(&bot.provider, &bot.folder);
        }
        ui.popover(&trigger).w(d::BOT_PICKER_WIDTH).children(|ui| {
            if models(ui, m, bot, &mut self.model_query) {
                ui.close_popover();
            }
        });
        self.project(ui, m, bot);
        if m.capabilities
            .get(&bot.provider)
            .is_none_or(|c| c.instructions)
            || !bot.instructions.is_empty()
        {
            ui.row().w_fill().gap(space::SM).children(|ui| {
                ui.row().h(d::ROW).items_center().children(|ui| {
                    ui.text("职责指令")
                        .type_style(d::LABEL)
                        .w(d::LABEL.size * 4 + space::SM);
                });
                ui.textarea(&mut bot.instructions)
                    .aria_label("职责指令")
                    .placeholder("描述机器人负责的工作和要求（可选）")
                    .multiline(3)
                    .max_rows(5)
                    .w_fill();
            });
        }
    }

    fn project(&mut self, ui: &mut Ui, m: &Model, bot: &mut Preset) {
        let name = project_name(m, bot);
        let glyph = if m.prefs.workspace.worktrees.contains_key(&bot.folder)
            || (m.available_trees.contains_key(&bot.folder)
                && m.prefs.workspace.get(&bot.folder).is_none())
        {
            I::GitFork
        } else {
            I::Folder
        };
        let name = if bot.folder.is_empty() && bot.every_minutes > 0 {
            "选择固定项目或工作树".to_owned()
        } else {
            name
        };
        let trigger = selector(ui, "工作项目", &name, glyph, true);
        if trigger.clicked() {
            self.projects = Default::default();
        }
        ui.popover(&trigger).w(d::BOT_PICKER_WIDTH).children(|ui| {
            if let Some(folder) = projects(ui, m, bot, &mut self.projects) {
                bot.folder = folder;
                ui.close_popover();
            }
        });
    }

    fn schedule(&mut self, ui: &mut Ui, m: &Model, bot: &mut Preset, height: i32) {
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                ui.text("运行频率").type_style(d::LABEL).font_medium();
                ui.spacer();
                ui.segmented(&mut bot.every_minutes).small().children(|g| {
                    g.item(0, "关闭");
                    g.item(60, "每小时");
                    g.item(1440, "每天");
                    g.item(10080, "每周");
                });
            });
        if bot.every_minutes == 0 {
            ui.column()
                .w_fill()
                .h(height - d::SMALL_CONTROL - space::MD)
                .justify_center()
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    let muted = ui.theme().muted_foreground;
                    ui.icon(I::Clock).size(space::XXL).text_color(muted);
                    ui.text("仅在你发起对话或任务时运行")
                        .type_style(d::LABEL)
                        .muted();
                });
        } else {
            self.project(ui, m, bot);
            ui.textarea(&mut bot.task)
                .aria_label("定时任务")
                .multiline(3)
                .max_rows(5)
                .w_fill()
                .placeholder("每次需要执行的任务");
            ui.text(if bot.paused {
                "机器人已暂停，恢复后才会按计划运行。"
            } else {
                "保存后开始计时，关闭窗口后仍会运行。"
            })
            .type_style(d::CAPTION)
            .w_fill()
            .muted();
        }
    }
}

fn picker_height(ui: &Ui) -> i32 {
    (ui.window_size().1 as i32 / 2 - 2 * d::ROW).clamp(3 * d::ROW, 7 * d::ROW)
}

fn models(ui: &mut Ui, m: &mut Model, bot: &mut Preset, query: &mut String) -> bool {
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            ui.text_input(query)
                .placeholder("搜索供应商或模型")
                .aria_label("搜索模型")
                .icon(I::Search)
                .clearable()
                .autofocus()
                .w_fill();
            if m.catalogs.contains_key(&bot.provider) && icon(ui, I::Refresh, "刷新模型") {
                m.request_models(&bot.provider, &bot.folder);
            }
        });
    let catalog = m.catalog(&bot.provider, &bot.folder);
    let dark = ui.theme().is_dark();
    let follow = query.trim().is_empty()
        && catalog.is_some_and(|c| c.models.iter().any(|m| m.current))
        && ui
            .menu_item("跟随智能体配置")
            .icon(agent::icon(&bot.provider, dark))
            .checked(bot.model.is_empty())
            .clicked();
    if follow {
        bot.model.clear();
        bot.model_source = None;
    }
    let height = picker_height(ui);
    let selected = ui
        .scroll()
        .w_fill()
        .max_h(height)
        .scrollbar_gutter()
        .children(|ui| crate::models::list(ui, catalog, bot, Some(query)));
    follow || selected
}

fn projects(
    ui: &mut Ui,
    m: &Model,
    bot: &Preset,
    search: &mut super::ResultSearch,
) -> Option<String> {
    search.input(ui, "搜索项目", "搜索空间、项目、分支或输入绝对路径");
    let w = &m.prefs.workspace;
    let term = search.query.trim().to_owned();
    let lower = term.to_lowercase();
    let height = picker_height(ui);
    let mut selected = None;
    let theme = ui.theme();
    ui.scroll()
        .w_fill()
        .max_h(height)
        .scrollbar_gutter()
        .children(|ui| {
            let mut option = |ui: &mut Ui, folder: &str, label: &str, glyph| {
                let active = search.next();
                let row = ui.key(folder, |ui| {
                    ui.stack().w_fill().h(d::ROW).children(|ui| {
                        let button = ui.button("").ghost().w_fill().aria_label(label).response();
                        ui.row()
                            .fill()
                            .items_center()
                            .px(space::SM)
                            .gap(space::SM)
                            .rounded(d::radius::ROW)
                            .bg(theme.accent.alpha(if active { 0.1 } else { 0. }))
                            .children(|ui| {
                                ui.icon(glyph)
                                    .size(d::ICON)
                                    .text_color(theme.muted_foreground);
                                ui.text(label).w_fill().truncate().type_style(d::LABEL);
                                if bot.folder == folder {
                                    ui.icon(I::Check)
                                        .size(d::STATUS_ICON)
                                        .text_color(theme.accent);
                                }
                            });
                        button
                    })
                });
                if row.clicked() || search.picked(ui, &row, active) {
                    selected = Some(folder.to_owned());
                }
            };
            if term.is_empty() && (bot.every_minutes == 0 || !m.prefs.folder.is_empty()) {
                if bot.every_minutes == 0 {
                    option(ui, "", "跟随当前项目", I::FolderOpen);
                }
                if !m.prefs.folder.is_empty() {
                    let label = format!("固定到 {}", w.agent_label(&m.prefs.folder));
                    option(ui, &m.prefs.folder, &label, I::Pin);
                }
                ui.separator();
            }
            let roots = w
                .root_projects()
                .map(|p| (p.folder.as_str(), p.space.as_str()))
                .collect::<std::collections::HashMap<_, _>>();
            let mut items = w
                .root_projects()
                .map(|p| (p.space.as_str(), p.folder.as_str(), p.folder.as_str(), None))
                .collect::<Vec<_>>();
            let current = w.root(&m.prefs.folder);
            for (path, link) in &w.worktrees {
                if let Some(&space) = roots.get(link.project.as_str())
                    && (link.project != current || m.available_trees.contains_key(path))
                {
                    items.push((space, &link.project, path, Some(link.branch.as_str())));
                }
            }
            if let Some(&space) = roots.get(current) {
                for (path, branch) in &m.available_trees {
                    if !w.worktrees.contains_key(path) && !roots.contains_key(path.as_str()) {
                        items.push((space, current, path, Some(branch.as_str())));
                    }
                }
            }
            let order = w
                .spaces
                .iter()
                .enumerate()
                .map(|(i, n)| (n.as_str(), i))
                .collect::<std::collections::HashMap<_, _>>();
            items.sort_by_key(|&(space, root, folder, branch)| {
                (
                    order.get(space).copied().unwrap_or(usize::MAX),
                    root,
                    branch,
                    folder,
                )
            });
            let mut last = None;
            let mut exact_path = false;
            for (space, root, folder, branch) in items {
                if term.is_empty() && folder == m.prefs.folder {
                    continue;
                }
                let label = if let Some(branch) = branch {
                    format!(
                        "{} · {} · {branch}",
                        crate::folder(root),
                        crate::folder(folder)
                    )
                } else {
                    crate::folder(root).to_owned()
                };
                let haystack = format!("{space} {label} {folder}").to_lowercase();
                if !lower.split_whitespace().all(|part| haystack.contains(part)) {
                    continue;
                }
                if last != Some(space) {
                    ui.row()
                        .w_fill()
                        .h(d::SMALL_CONTROL)
                        .px(space::SM)
                        .items_center()
                        .children(|ui| {
                            ui.text(space)
                                .type_style(d::CAPTION)
                                .muted()
                                .w_fill()
                                .truncate();
                        });
                    last = Some(space);
                }
                exact_path |= folder == term;
                option(
                    ui,
                    folder,
                    &label,
                    if branch.is_some() {
                        I::GitFork
                    } else {
                        I::Folder
                    },
                );
            }
            if !exact_path && std::path::Path::new(&term).is_absolute() {
                option(ui, &term, &format!("使用目录 {term}"), I::FolderOpen);
            } else if last.is_none() && !term.is_empty() {
                ui.text("没有匹配的项目").muted().type_style(d::LABEL);
            }
        });
    selected
}
