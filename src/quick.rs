//! A single keyboard route to connected conversations, spaces, projects, bots and local commands.
use crate::{
    I, Model, actions, agent, bot,
    design::{self as d, Typography, radius, space},
    group, session_title,
    workspace::{ALL_SPACES, Scope, View},
    worktree,
};
use cpui::{IconSource, Key, Ui};
use helmr_protocol::Status;
use std::collections::HashMap;

pub const DIALOG: &str = "quick-switch";

#[derive(Default)]
pub struct Palette {
    query: String,
    selected: usize,
    composing: bool,
}

enum Target {
    Chat(String, String),
    Space(Scope),
    Project(String),
    Worktree(String),
    Bot(String),
    Command(usize),
}

struct Entry {
    title: String,
    detail: String,
    icon: IconSource,
    label: String,
    target: Target,
}

fn entries(m: &Model, peers: &HashMap<String, Model>, query: &str, dark: bool) -> Vec<Entry> {
    let lower = query.to_lowercase();
    let words = lower.split_whitespace().collect::<Vec<_>>();
    let mut result = Vec::new();
    let mut add = |entry: Entry, keywords: &str| {
        let name = entry.title.to_lowercase();
        let haystack = format!("{name} {} {} {keywords}", entry.detail, entry.label).to_lowercase();
        if words.iter().all(|w| haystack.contains(w)) {
            let rank = if words.is_empty() || name == lower {
                0
            } else if name.starts_with(&lower) {
                1
            } else if words.iter().all(|w| name.contains(w)) {
                2
            } else {
                3
            };
            result.push((rank, entry));
        }
    };
    let mut chats = Vec::new();
    for machine in std::iter::once(m).chain(peers.values().filter(|p| p.online)) {
        let p = &machine.prefs;
        for s in machine
            .summaries
            .values()
            .filter(|s| s.status != Status::Closed)
        {
            chats.push((p, s));
        }
    }
    chats.sort_by_key(|(p, s)| {
        (
            group(s, p) != 0,
            !p.workspace.pinned.contains(&s.id),
            std::cmp::Reverse(s.updated_at),
            &s.id,
        )
    });
    for (p, s) in chats {
        let host = if p.host.is_empty() {
            "此电脑"
        } else {
            &p.host
        };
        add(
            Entry {
                title: session_title(s).into(),
                detail: format!(
                    "{} · {} · {host}",
                    p.workspace.agent_label(&s.cwd),
                    p.agent_name(s)
                ),
                icon: agent::icon(&s.provider, dark),
                label: {
                    let status = crate::sidebar::GROUPS[group(s, p)];
                    if p.workspace.pinned.contains(&s.id) {
                        format!("置顶 · {status}")
                    } else {
                        status.into()
                    }
                },
                target: Target::Chat(p.host.clone(), s.id.clone()),
            },
            &format!("会话 智能体 Agent chat {} {}", s.cwd, s.provider),
        );
    }
    let w = &m.prefs.workspace;
    let mut counts = HashMap::new();
    for project in w.root_projects() {
        *counts.entry(project.space.as_str()).or_insert(0usize) += 1;
    }
    for name in std::iter::once(ALL_SPACES).chain(w.spaces.iter().map(String::as_str)) {
        let (count, scope) = if name == ALL_SPACES {
            (w.root_projects().count(), Scope::All)
        } else {
            (
                counts.get(name).copied().unwrap_or_default(),
                Scope::Space(name.into()),
            )
        };
        add(
            Entry {
                title: name.into(),
                detail: format!("{count} 个项目"),
                icon: I::Layers.into(),
                label: "空间".into(),
                target: Target::Space(scope),
            },
            "spaces",
        );
    }
    for s in w.root_projects() {
        add(
            Entry {
                title: s.name().to_owned(),
                detail: format!("{} · {}", s.space, crate::compact_path(&s.folder)),
                icon: I::Folder.into(),
                label: "项目".into(),
                target: Target::Project(s.folder.clone()),
            },
            &format!("projects {}", s.folder),
        );
    }
    let mut trees = w
        .worktrees
        .values()
        .filter_map(|link| {
            let tree = link.tree.as_ref()?;
            Some((link.project.as_str(), tree))
        })
        .collect::<Vec<_>>();
    trees.sort_unstable_by_key(|(project, tree)| (*project, tree.path.as_str()));
    for (project, tree) in trees {
        add(
            Entry {
                title: crate::folder(&tree.path).to_owned(),
                detail: format!("{} · {}", crate::folder(project), tree.label()),
                icon: I::GitFork.into(),
                label: "工作树".into(),
                target: Target::Worktree(tree.cwd.clone()),
            },
            &format!("worktree {}", tree.cwd),
        );
    }
    if m.bots_enabled && m.prefs.settings.show_bots {
        for b in &m.bots {
            add(
                Entry {
                    title: b.name.clone(),
                    detail: format!(
                        "{} · {}",
                        crate::provider_name(&b.provider),
                        if b.paused { "已暂停" } else { "主对话" }
                    ),
                    icon: agent::icon(&b.provider, dark),
                    label: "机器人".into(),
                    target: Target::Bot(b.id.clone()),
                },
                &format!("bots {}", b.group),
            );
        }
    }
    for (i, icon) in [
        (0, I::MessageSquare.into()),
        (7, I::GitFork.into()),
        (4, actions::Project::Copy.icon()),
        (5, actions::Project::Folder.icon()),
        (6, actions::Project::WinC.icon()),
        (8, I::MessageSquare.into()),
    ] {
        if (i == 8 && !(m.bots_enabled && m.prefs.settings.show_bots))
            || (i == 6 && !cfg!(target_os = "macos"))
            || (!m.prefs.host.is_empty() && matches!(i, 5 | 6))
            || (m.prefs.folder.is_empty() && i != 8)
        {
            continue;
        }
        add(
            Entry {
                title: actions::BINDINGS[i].0.into(),
                detail: "当前工作区".into(),
                icon,
                label: format!("⌘{}", actions::key(&m.prefs.settings, i)),
                target: Target::Command(i),
            },
            if i == 8 { "操作 bots" } else { "操作" },
        );
    }
    result.sort_by_key(|x| x.0);
    result.into_iter().map(|(_, entry)| entry).collect()
}

impl Palette {
    pub fn open(&mut self, ui: &mut Ui) {
        *self = Self::default();
        ui.open_dialog(DIALOG);
    }

    pub fn dialog(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        peers: &mut HashMap<String, Model>,
        git: &mut worktree::Panel,
        bots: &mut bot::Panel,
    ) -> bool {
        let mut pick = None;
        ui.dialog(DIALOG).title("搜索").children(|ui| {
            let t = ui.theme();
            let ime = !ui.input().preedit.is_empty();
            let keyboard = !self.composing && !ime;
            self.composing = ime;
            let up = keyboard && ui.take_key(Key::Up);
            let down = keyboard && ui.take_key(Key::Down);
            let enter = keyboard && ui.take_key(Key::Enter);
            let changed = ui
                .text_input(&mut self.query)
                .icon(I::Search)
                .placeholder("搜索空间、项目、会话、机器人或操作")
                .aria_label("搜索")
                .clearable()
                .autofocus()
                .w_fill()
                .response()
                .changed();
            if changed {
                self.selected = 0;
            }
            let rows = entries(m, peers, self.query.trim(), t.is_dark());
            let n = rows.len();
            let page = (((ui.window_size().1 - 216.) / d::DETAIL_ROW as f32) as usize).clamp(3, 7);
            if n == 0 {
                ui.text("没有匹配项，试试空间名、项目名或操作名称")
                    .type_style(d::LABEL)
                    .muted();
                return;
            }
            self.selected = self.selected.min(n - 1);
            if up {
                self.selected = (self.selected + n - 1) % n;
            }
            if down {
                self.selected = (self.selected + 1) % n;
            }
            ui.scroll()
                .w_fill()
                .h((page.min(n) as i32) * d::DETAIL_ROW)
                .children(|ui| {
                    ui.column().w_fill().gap(0).children(|ui| {
                        for (i, entry) in rows.into_iter().enumerate() {
                            let active = i == self.selected;
                            let (_, r) = ui
                                .row()
                                .w_fill()
                                .px(space::MD)
                                .h(d::DETAIL_ROW)
                                .rounded(radius::ROW)
                                .items_center()
                                .gap(space::MD)
                                .bg(t.accent.alpha(if active { 0.13 } else { 0. }))
                                .hover(|s| s.bg(t.foreground.alpha(0.07)))
                                .children_with_response(|ui| {
                                    agent::draw(
                                        ui,
                                        entry.icon,
                                        if active { t.accent } else { t.muted_foreground },
                                    );
                                    ui.column().w_fill().gap(space::XXS).children(|ui| {
                                        ui.text(&entry.title)
                                            .truncate()
                                            .w_fill()
                                            .type_style(d::CONTROL)
                                            .font_medium();
                                        ui.text(&entry.detail)
                                            .truncate()
                                            .w_fill()
                                            .type_style(d::CAPTION)
                                            .muted();
                                    });
                                    ui.text(&entry.label).type_style(d::CAPTION).muted();
                                });
                            if active && (up || down || changed) {
                                ui.scroll_into_view(&r);
                            }
                            if crate::click(ui, &r) || active && enter {
                                pick = Some(entry.target);
                            }
                        }
                    });
                });
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(format!("{} / {n}", self.selected + 1))
                    .type_style(d::CAPTION)
                    .muted();
                ui.spacer();
                ui.text("↑ ↓ 选择     ↵ 打开     Esc 关闭")
                    .type_style(d::CAPTION)
                    .muted();
            });
        });
        let Some(target) = pick else {
            return false;
        };
        if m.pending.contains("") {
            ui.toast("正在创建对话，请稍后再试");
            return false;
        }
        ui.close_dialog(DIALOG);
        let navigated = matches!(
            &target,
            Target::Chat(..)
                | Target::Space(..)
                | Target::Project(..)
                | Target::Worktree(..)
                | Target::Bot(..)
                | Target::Command(0)
        );
        match target {
            Target::Chat(host, id) => {
                if host == m.prefs.host {
                    m.select(id);
                } else if let Some(peer) = peers.get_mut(&host) {
                    peer.select(id);
                    m.next_host = Some(host);
                }
            }
            Target::Space(scope) => {
                m.prefs.settings.view = View::Spaces;
                m.prefs.collapsed = false;
                m.switch_space(scope);
            }
            Target::Project(folder) => m.open_project(folder),
            Target::Worktree(folder) => m.open_checkout(folder),
            Target::Bot(id) => {
                m.bot_pick = m
                    .bots
                    .iter()
                    .find(|b| b.id == id)
                    .cloned()
                    .map(bot::Intent::Home)
            }
            Target::Command(0) => m.new_chat(),
            Target::Command(7) => git.open(ui, m),
            Target::Command(8) => bots.open(ui),
            Target::Command(index) => {
                let action = match index {
                    4 => actions::Project::Copy,
                    5 => actions::Project::Folder,
                    _ => actions::Project::WinC,
                };
                action.run(ui, &m.prefs.folder, !m.prefs.host.is_empty());
            }
        }
        ui.request_repaint();
        navigated
    }
}
