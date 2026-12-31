use super::{I, Intent, Model, Preset, Typography, d, icon, provider_name, space, work};
use crate::agent;
use cpui::Ui;

pub(super) fn project_name(m: &Model, bot: &Preset) -> String {
    if bot.folder.is_empty() {
        tr!("use-current-project").into()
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
        return tr!("paused").into();
    }
    let Some(at) = bot.next_run else {
        return tr!("on-demand").into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let min = at.saturating_sub(now).div_ceil(60_000);
    let next = match min {
        0 => return tr!("starting-soon").into(),
        1..=59 => tr!("bot-next-minutes", min = min),
        _ => tr!("bot-next-hours", hours = min.div_ceil(60)),
    };
    let interval = interval(bot);
    tr!("bot-interval-next", interval = interval, next = next)
}

pub(super) fn interval(bot: &Preset) -> &'static str {
    match bot.every_minutes {
        60 => tr!("hourly"),
        1440 => tr!("daily"),
        10080 => tr!("weekly"),
        _ => tr!("off"),
    }
}

pub(super) fn issue(m: &Model, b: &Preset) -> Option<&'static str> {
    if !m.online {
        return Some(tr!("host-disconnected"));
    }
    let name = b.name.trim();
    if name.is_empty() {
        return Some(tr!("enter-a-name"));
    }
    if name.chars().count() > 24 || name.contains(char::is_control) {
        return Some(tr!("names-can-contain-up-to-24"));
    }
    if m.bots.iter().any(|p| p.id != b.id && p.name == name) {
        return Some(tr!("a-bot-on-this-host-already"));
    }
    if b.group.trim().len() > 128 {
        return Some(tr!("group-name-is-too-long"));
    }
    if !b.paused
        && let Err(e) = super::check(b, m)
    {
        return Some(e);
    }
    if b.every_minutes > 0 {
        if b.folder.trim().is_empty() {
            return Some(tr!("schedule-needs-project"));
        }
        if b.task.trim().is_empty() {
            return Some(tr!("schedule-needs-task"));
        }
    }
    None
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Section {
    #[default]
    Basics,
    Schedule,
}

#[derive(Default)]
pub(super) struct Form {
    section: Section,
    pub(super) configure: bool,
    model_query: String,
    projects: super::ResultSearch,
}

fn identity(ui: &mut Ui, m: &Model, bot: &mut Preset) {
    ui.row().w_fill().items_center().children(|ui| {
        ui.row()
            .w(d::BOT_LABEL_WIDTH)
            .justify_center()
            .children(|ui| super::crew::picker(ui, bot));
        ui.row().w_fill().gap(space::SM).children(|ui| {
            ui.text_input(&mut bot.name)
                .aria_label(tr!("bot-name"))
                .placeholder(tr!("bot-name"))
                .w_fill()
                .autofocus();
            let groups = m
                .bots
                .iter()
                .map(|b| &b.group)
                .filter(|s| !s.is_empty())
                .collect::<std::collections::BTreeSet<_>>();
            ui.stack().w_fill().h(d::ROW).children(|ui| {
                let entry = ui
                    .text_input(&mut bot.group)
                    .placeholder(tr!("group-optional"))
                    .aria_label(tr!("bot-group"))
                    .w_fill();
                if groups.is_empty() {
                    return;
                }
                entry.icon_end(I::ChevronDown);
                let trigger = ui.row().fill().justify_end().items_center().children(|ui| {
                    ui.button("")
                        .ghost()
                        .w(d::ROW)
                        .aria_label(tr!("select-an-existing-group"))
                        .response()
                });
                ui.dropdown_menu(&trigger)
                    .align(cpui::Align::End)
                    .children(|ui| {
                        if ui.menu_item(tr!("no-group")).clicked() {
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
    });
}

pub(super) fn field<R>(ui: &mut Ui, label: &str, controls: impl FnOnce(&mut Ui) -> R) -> R {
    ui.row().w_fill().items_start().children(|ui| {
        ui.row()
            .w(d::BOT_LABEL_WIDTH)
            .h(d::ROW)
            .items_center()
            .children(|ui| {
                ui.text(label).type_style(d::LABEL);
            });
        ui.column().w_fill().gap(space::SM).children(controls)
    })
}

fn selector(
    ui: &mut Ui,
    label: &str,
    value: &str,
    glyph: impl Into<cpui::IconSource>,
    enabled: bool,
) -> cpui::Response {
    let theme = ui.theme();
    field(ui, label, |ui| {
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
                    s.item(Section::Basics, tr!("bot-details"));
                    s.item(
                        Section::Schedule,
                        if m.work.available && bot.every_minutes == 0 {
                            tr!("work-auto")
                        } else {
                            tr!("schedule")
                        },
                    );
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
                    tr!("this-computer")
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
            super::panel_scroll(ui)
                .h(height)
                .scrollbar(cpui::Scrollbar::Scroll)
                .children(|ui| {
                    crate::motion::page(ui, "section")
                        .w_fill()
                        .gap(space::MD)
                        .children(|ui| match self.section {
                            Section::Basics => self.basics(ui, m, bot),
                            Section::Schedule => self.schedule(ui, m, bot, height),
                        });
                });
        });
    }

    fn basics(&mut self, ui: &mut Ui, m: &mut Model, bot: &mut Preset) {
        let t = ui.theme();
        let menu = selector(
            ui,
            tr!("agent"),
            provider_name(&bot.provider),
            agent::icon(&bot.provider, t.is_dark()),
            !m.providers.is_empty(),
        );
        ui.popover(&menu).w(menu.rect().w).children(|ui| {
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
                ui.text(tr!("host-no-agents"))
                    .muted()
                    .type_style(d::CAPTION);
                if icon(ui, I::Refresh, tr!("check-for-agents-again")) {
                    m.submit(helmr_protocol::Command::Providers {});
                }
            });
        }
        let can_pick = m
            .capabilities
            .get(&bot.provider)
            .is_some_and(|c| c.model_pick)
            && m.catalogs.contains_key(&bot.provider);
        let (label, glyph) = if !bot.model.is_empty() {
            (
                crate::models::model_label(
                    provider_name(&bot.provider),
                    &bot.model,
                    bot.model_source.as_ref(),
                ),
                crate::models::logo(&bot.provider, &bot.model, t.is_dark()),
            )
        } else if bot.provider.is_empty() {
            (tr!("select-an-agent-first").to_owned(), I::Layers.into())
        } else {
            (
                tr!("use-agent-settings").to_owned(),
                agent::icon(&bot.provider, t.is_dark()),
            )
        };
        let trigger = selector(ui, tr!("model"), &label, glyph, can_pick);
        if trigger.clicked() {
            self.model_query.clear();
            m.request_models(&bot.provider, &bot.folder);
        }
        ui.popover(&trigger).w(trigger.rect().w).children(|ui| {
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
            field(ui, tr!("instructions"), |ui| {
                ui.textarea(&mut bot.instructions)
                    .aria_label(tr!("instructions"))
                    .placeholder(tr!("bot-role-placeholder"))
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
            tr!("bot-select-project").to_owned()
        } else {
            name
        };
        let trigger = selector(ui, tr!("bot-project"), &name, glyph, true);
        if trigger.clicked() {
            self.projects = Default::default();
        }
        ui.popover(&trigger).w(trigger.rect().w).children(|ui| {
            if let Some(folder) = projects(ui, m, bot, &mut self.projects) {
                bot.folder = folder;
                ui.close_popover();
            }
        });
    }

    fn schedule(&mut self, ui: &mut Ui, m: &mut Model, bot: &mut Preset, height: i32) {
        if m.work.available && bot.every_minutes == 0 {
            let Some(saved) = m.bots.iter().find(|b| b.id == bot.id && *b == bot) else {
                ui.column()
                    .w_fill()
                    .p(space::MD)
                    .gap(space::SM)
                    .rounded(d::radius::ROW)
                    .bg_muted()
                    .children(|ui| {
                        ui.checkbox(&mut self.configure, tr!("work-configure-next"));
                        ui.text(tr!("work-new-hint"))
                            .type_style(d::LABEL)
                            .w_fill()
                            .muted();
                    });
                return;
            };
            let rules = m
                .work
                .board
                .rules
                .iter()
                .filter(|r| r.steps.iter().any(|s| s.bot == saved.id));
            self.configure = false;
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    if ui
                        .button(tr!("work-new"))
                        .icon(I::Plus)
                        .small()
                        .outline()
                        .clicked()
                    {
                        m.bot_pick = Some(Intent::CreateRule(saved.id.clone()));
                    }
                    if ui
                        .button(tr!("work-manage-bot"))
                        .small()
                        .outline()
                        .icon_end(I::ArrowUpRight)
                        .clicked()
                    {
                        m.bot_pick = Some(Intent::Rules {
                            bot: saved.id.clone(),
                            rule: None,
                        });
                    }
                });
            let mut pick = None;
            for rule in rules {
                let blocked = work::list::blocked_owner(m, rule);
                let when = if let Some((_, msg)) = &blocked {
                    msg.as_str()
                } else if let Some(reason) = work::list::once_status(m, rule) {
                    reason
                } else if rule.paused {
                    tr!("paused")
                } else if rule.trigger == helmr_protocol::work::Trigger::Webhook
                    && !m.work.board.inbound
                {
                    tr!("work-hook-off")
                } else {
                    tr!("work-on")
                };
                let hit = ui.stack().w_fill().h(d::ROW).children(|ui| {
                    let hit = ui
                        .button("")
                        .w_fill()
                        .outline()
                        .aria_label(&rule.name)
                        .response();
                    ui.row()
                        .fill()
                        .px(space::MD)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            ui.text(&rule.name).w_fill().type_style(d::LABEL).truncate();
                            ui.text(when).type_style(d::CAPTION).muted().truncate();
                            ui.icon(I::ChevronRight).size(d::ICON);
                        });
                    hit
                });
                if crate::click(ui, &hit) {
                    pick = Some(rule.id.clone());
                }
            }
            if pick.is_some() {
                m.bot_pick = Some(Intent::Rules {
                    bot: saved.id.clone(),
                    rule: pick,
                });
            }
            return;
        }
        field(ui, tr!("frequency"), |ui| {
            ui.segmented(&mut bot.every_minutes)
                .w_fill()
                .aria_label(tr!("frequency"))
                .children(|g| {
                    g.item(0, tr!("off"));
                    g.item(60, tr!("hourly"));
                    g.item(1440, tr!("daily"));
                    g.item(10080, tr!("weekly"));
                });
        });
        if bot.every_minutes == 0 {
            ui.column()
                .w_fill()
                .h(height - d::ROW - space::MD)
                .justify_center()
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    let muted = ui.theme().muted_foreground;
                    ui.icon(I::Clock).size(space::XXL).text_color(muted);
                    ui.text(tr!("runs-only-when-you-start-a"))
                        .type_style(d::LABEL)
                        .muted();
                });
        } else {
            self.project(ui, m, bot);
            field(ui, tr!("bot-task"), |ui| {
                ui.textarea(&mut bot.task)
                    .aria_label(tr!("bot-task"))
                    .multiline(3)
                    .max_rows(5)
                    .w_fill()
                    .placeholder(tr!("task-to-run-each-time"));
                ui.text(if bot.paused {
                    tr!("bot-schedule-paused")
                } else {
                    tr!("bot-schedule-hint")
                })
                .type_style(d::CAPTION)
                .w_fill()
                .muted();
            });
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
                .placeholder(tr!("search-providers-or-models"))
                .aria_label(tr!("search-models"))
                .icon(I::Search)
                .clearable()
                .autofocus()
                .w_fill();
            if m.catalogs.contains_key(&bot.provider) && icon(ui, I::Refresh, tr!("refresh-models"))
            {
                m.request_models(&bot.provider, &bot.folder);
            }
        });
    let catalog = m.catalog(&bot.provider, &bot.folder);
    let dark = ui.theme().is_dark();
    let follow = query.trim().is_empty()
        && catalog.is_some_and(|c| c.models.iter().any(|m| m.current))
        && ui
            .menu_item(tr!("use-agent-settings"))
            .icon(agent::icon(&bot.provider, dark))
            .checked(bot.model.is_empty())
            .clicked();
    if follow {
        bot.model.clear();
        bot.model_source = None;
    }
    let height = picker_height(ui);
    let selected = super::panel_scroll(ui)
        .max_h(height)
        .children(|ui| crate::models::list(ui, catalog, bot, query));
    follow || selected
}

fn projects(
    ui: &mut Ui,
    m: &Model,
    bot: &Preset,
    search: &mut super::ResultSearch,
) -> Option<String> {
    search.input(ui, tr!("search-projects"), tr!("bot-project-search"));
    let w = &m.prefs.workspace;
    let term = search.query.trim().to_owned();
    let lower = term.to_lowercase();
    let height = picker_height(ui);
    let mut selected = None;
    let theme = ui.theme();
    super::panel_scroll(ui).max_h(height).children(|ui| {
        let mut option = |ui: &mut Ui, folder: &str, label: &str, glyph| {
            let active = search.next();
            let row = ui.key(folder, |ui| {
                ui.stack().w_fill().h(d::ROW).children(|ui| {
                    let button = ui.button("").ghost().w_fill().aria_label(label).response();
                    let focus = crate::motion::state(ui, "project", active);
                    ui.row()
                        .fill()
                        .items_center()
                        .px(space::SM)
                        .gap(space::SM)
                        .rounded(d::radius::ROW)
                        .bg(theme.accent.alpha(0.1 * focus))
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
                option(ui, "", tr!("use-current-project"), I::FolderOpen);
            }
            if !m.prefs.folder.is_empty() {
                let label = tr!("pin-to-project", project = w.agent_label(&m.prefs.folder));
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
            option(
                ui,
                &term,
                &tr!("use-folder-term", term = &term),
                I::FolderOpen,
            );
        } else if last.is_none() && !term.is_empty() {
            ui.text(tr!("no-matching-projects"))
                .muted()
                .type_style(d::LABEL);
        }
    });
    selected
}
