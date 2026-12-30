//! A single keyboard route to connected conversations, spaces, projects, bots and local commands.
use crate::{
    I, Model, actions, agent, bot,
    design::{self as d, Typography, radius, space},
    group, session_title,
    workspace::{Scope, View, all_spaces},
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

fn entries(ui: &mut Ui, m: &Model, peers: &HashMap<String, Model>, query: &str) -> Vec<Entry> {
    let t = ui.theme();
    let dark = t.is_dark();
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
            tr!("this-computer")
        } else {
            &p.host
        };
        add(
            Entry {
                title: session_title(s).into(),
                detail: format!(
                    "{} · {} · {host}",
                    if s.chat {
                        format!("{} · {}", tr!("personal-chats"), crate::folder(&s.cwd))
                    } else {
                        p.workspace.agent_label(&s.cwd)
                    },
                    p.agent_name(s)
                ),
                icon: agent::icon(&s.provider, dark),
                label: {
                    let status = crate::sidebar::groups()[group(s, p)];
                    if p.workspace.pinned.contains(&s.id) {
                        tr!("pinned-status", status = status)
                    } else {
                        status.into()
                    }
                },
                target: Target::Chat(p.host.clone(), s.id.clone()),
            },
            &tr!("chat-search-terms", folder = &s.cwd, provider = &s.provider),
        );
    }
    let w = &m.prefs.workspace;
    let mut counts = HashMap::new();
    for project in w.root_projects() {
        *counts.entry(project.space.as_str()).or_insert(0usize) += 1;
    }
    for (index, name) in std::iter::once(all_spaces())
        .chain(w.spaces.iter().map(String::as_str))
        .enumerate()
    {
        let (count, scope) = if index == 0 {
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
                detail: tr!("project-count", count = count),
                icon: I::Layers.into(),
                label: tr!("spaces").into(),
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
                label: tr!("project").into(),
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
                detail: format!(
                    "{} · {}",
                    crate::folder(project),
                    crate::worktree::tree_label(tree)
                ),
                icon: I::GitFork.into(),
                label: tr!("worktree").into(),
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
                        if b.paused {
                            tr!("paused")
                        } else {
                            tr!("main-chat")
                        }
                    ),
                    icon: bot::avatar_icon(b, dark),
                    label: tr!("bots").into(),
                    target: Target::Bot(b.id.clone()),
                },
                &format!("bots {}", b.group),
            );
        }
    }
    for (i, icon) in [
        (
            0,
            IconSource::Bitmap(d::Glyph::Compose.tinted(ui, t.muted_foreground)),
        ),
        (7, I::GitFork.into()),
        (4, actions::Project::Copy.icon(&m.prefs)),
        (5, actions::Project::Folder.icon(&m.prefs)),
        (6, actions::Project::Editor.icon(&m.prefs)),
        (
            8,
            IconSource::Bitmap(d::Glyph::Bot.tinted(ui, t.muted_foreground)),
        ),
    ] {
        if (i == 8 && !(m.bots_enabled && m.prefs.settings.show_bots))
            || (!m.prefs.host.is_empty() && matches!(i, 5 | 6))
            || (m.prefs.folder.is_empty() && i != 8 && !(i == 0 && m.prefs.in_chat))
            || (i == 7 && m.prefs.in_chat)
        {
            continue;
        }
        add(
            Entry {
                title: if i == 0 && m.prefs.in_chat {
                    tr!("new-personal-chat").into()
                } else {
                    actions::binding_label(&m.prefs.settings, i)
                },
                detail: tr!("current-workspace").into(),
                icon,
                label: format!("⌘{}", actions::key(&m.prefs.settings, i)),
                target: Target::Command(i),
            },
            if i == 8 {
                tr!("actions-bots")
            } else {
                tr!("action")
            },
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
    ) -> bool {
        let mut pick = None;
        ui.dialog(DIALOG).title(tr!("search")).children(|ui| {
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
                .placeholder(tr!("search-placeholder"))
                .aria_label(tr!("search"))
                .clearable()
                .autofocus()
                .w_fill()
                .response()
                .changed();
            if changed {
                self.selected = 0;
            }
            let rows = entries(ui, m, peers, self.query.trim());
            let n = rows.len();
            let page = (((ui.window_size().1 - 216.) / d::DETAIL_ROW as f32) as usize).clamp(3, 7);
            if n == 0 {
                ui.text(tr!("search-empty")).type_style(d::LABEL).muted();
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
                            let focus = crate::motion::state(ui, ("result", i), active);
                            let (_, r) = ui
                                .row()
                                .w_fill()
                                .px(space::MD)
                                .h(d::DETAIL_ROW)
                                .rounded(radius::ROW)
                                .items_center()
                                .gap(space::MD)
                                .bg(t.accent.alpha(0.13 * focus))
                                .hover(|s| s.bg(t.foreground.alpha(0.07)))
                                .children_with_response(|ui| {
                                    agent::draw(
                                        ui,
                                        entry.icon,
                                        t.muted_foreground.mix(t.accent, focus),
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
                ui.text(tr!("select-open-esc-close"))
                    .type_style(d::CAPTION)
                    .muted();
            });
        });
        let Some(target) = pick else {
            return false;
        };
        if m.pending.contains("") {
            ui.toast(tr!("chat-creation-busy"));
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
                | Target::Command(0 | 8)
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
            Target::Command(8) => {
                m.prefs.settings.view = View::Bots;
                m.prefs.collapsed = false;
                m.prefs.save();
            }
            Target::Command(index) => {
                let action = match index {
                    4 => actions::Project::Copy,
                    5 => actions::Project::Folder,
                    _ => actions::Project::Editor,
                };
                action.run(ui, &m.prefs.folder, &m.prefs);
            }
        }
        ui.request_repaint();
        navigated
    }
}
