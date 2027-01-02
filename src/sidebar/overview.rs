//! The active computer keeps its full project tree. Shortcuts to other computers
//! use their own workspace and switch hosts through the normal connection path.
use super::{View, color, d, space};
use crate::{
    I, Model,
    design::Typography,
    machines::{self, Peers},
};
use cpui::Ui;

pub(super) const INLINE_HOST_MIN: f32 = 212.;

pub(super) enum Jump {
    Host(String),
    Project(String, String),
}

impl Jump {
    pub(super) fn open(self, ui: &mut Ui, m: &mut Model, peers: &mut Peers) {
        let host = match &self {
            Self::Host(host) | Self::Project(host, _) => host,
        };
        if (m.online && m.pending.contains(""))
            || peers.get(host).is_some_and(|p| p.pending.contains(""))
        {
            ui.toast(tr!("chat-creation-busy"));
            return;
        }
        let target = if host == &m.prefs.host {
            &mut *m
        } else {
            m.next_host = Some(host.clone());
            ui.request_repaint();
            let Some(peer) = peers.get_mut(host) else {
                return;
            };
            peer
        };
        match self {
            Self::Host(host) => {
                if !target.online {
                    m.next_host = Some(host);
                    ui.request_repaint();
                }
            }
            Self::Project(_, path) => {
                target.prefs.collapsed = false;
                target.prefs.settings.view = View::Spaces;
                target.open_project(path);
            }
        }
    }
}

pub(super) fn entry_name(
    ui: &mut Ui,
    name: &str,
    tint: cpui::Color,
    host: Option<&str>,
    stacked: bool,
) {
    let title = |ui: &mut Ui| {
        ui.text(name)
            .type_style(d::LABEL)
            .w_fill()
            .truncate()
            .text_color(tint);
    };
    let Some(host) = host else { return title(ui) };
    let subtitle = |ui: &mut Ui| {
        ui.text(machines::name(host))
            .type_style(d::CAPTION)
            .truncate()
            .muted();
    };
    if stacked {
        ui.column().w_fill().gap(0).children(|ui| {
            title(ui);
            subtitle(ui);
        });
    } else {
        title(ui);
        ui.row().max_w(78).children(subtitle);
    }
}

fn shortcut(ui: &mut Ui, name: &str, host: Option<&str>, icon: impl FnOnce(&mut Ui)) -> bool {
    let stacked = host.is_some() && ui.available_width() < INLINE_HOST_MIN;
    let height = if stacked { d::SIDEBAR_HEADER } else { d::ROW };
    ui.stack().w_fill().h(height).children(|ui| {
        let label = host.map(|h| format!("{} · {name}", machines::name(h)));
        let mut theme = ui.theme();
        theme.control_height = height as f32;
        let button = ui.with_theme(theme, |ui| {
            ui.button("")
                .ghost()
                .w_fill()
                .aria_label(label.as_deref().unwrap_or(name))
                .response()
        });
        ui.row()
            .fill()
            .pl(d::SMALL_CONTROL + space::XS)
            .pr(d::SIDEBAR_ICON_INSET)
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                ui.row()
                    .w(space::XXL)
                    .justify_center()
                    .items_center()
                    .children(icon);
                entry_name(ui, name, theme.foreground, host, stacked);
            });
        if let Some(label) = label {
            ui.tooltip(&button, label);
        }
        button.clicked()
    })
}

fn heading(ui: &mut Ui, count: usize) {
    ui.row()
        .w_fill()
        .h(d::SMALL_CONTROL)
        .pl(d::SIDEBAR_ICON_INSET)
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            ui.text(tr!("sidebar-projects"))
                .type_style(d::CAPTION)
                .font_medium()
                .muted();
            ui.text(count)
                .aria_label(tr!("project-count", count = count))
                .type_style(d::CAPTION)
                .muted();
        });
}

pub(super) fn show(
    ui: &mut Ui,
    m: &Model,
    peers: &Peers,
    current_count: usize,
    mut current_projects: impl FnMut(&mut Ui),
) -> Option<Jump> {
    let settings = &m.prefs.settings;
    let multiple = !settings.hosts.is_empty();
    let grouped = multiple && settings.group_by_host;
    let flat = multiple && !grouped;
    let mut jump = None;
    if !multiple {
        heading(ui, current_count);
        current_projects(ui);
        return None;
    }
    let hosts: Vec<_> = machines::hosts(m)
        .map(|host| {
            let current = host == m.prefs.host;
            let model = if current { Some(m) } else { peers.get(host) };
            let projects = model
                .filter(|p| !current && p.online)
                .map(|p| p.prefs.workspace.visible_projects())
                .unwrap_or_default();
            (host, current, model, projects)
        })
        .collect();
    if flat {
        heading(
            ui,
            current_count + hosts.iter().map(|h| h.3.len()).sum::<usize>(),
        );
    }
    for (index, (host, current, model, projects)) in hosts.into_iter().enumerate() {
        ui.key(("host", host), |ui| {
            if grouped || (flat && model.is_none_or(|p| !p.online)) {
                if index > 0 && grouped {
                    ui.row().h(space::MD).children(|_| {});
                }
                let t = ui.theme();
                let name = machines::name(host);
                let hit = ui.stack().w_fill().h(d::ROW).children(|ui| {
                    let hit = ui
                        .button("")
                        .ghost()
                        .w_fill()
                        .aria_label(tr!("switch-host-host", host = name))
                        .clicked();
                    ui.row()
                        .fill()
                        .px(d::SIDEBAR_ICON_INSET)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            machines::status_dot(ui, model);
                            ui.text(name)
                                .type_style(d::LABEL)
                                .font_medium()
                                .w_fill()
                                .truncate()
                                .text_color(if current {
                                    t.foreground
                                } else {
                                    t.muted_foreground
                                });
                            if current {
                                ui.icon(I::Check).size(d::STATUS_ICON).text_color(t.accent);
                            }
                        });
                    hit
                });
                if hit {
                    jump = Some(Jump::Host(host.into()));
                }
            }
            if grouped && (current || model.is_some_and(|p| p.online)) {
                heading(
                    ui,
                    if current {
                        current_count
                    } else {
                        projects.len()
                    },
                );
            }
            if current {
                current_projects(ui);
            } else {
                for project in projects {
                    ui.key(&project.folder, |ui| {
                        if shortcut(ui, project.name(), flat.then_some(host), |ui| {
                            let tint = if settings.colors {
                                color(project.color)
                            } else {
                                ui.theme().muted_foreground
                            };
                            ui.icon(I::Folder).size(d::ICON).text_color(tint);
                        }) {
                            jump = Some(Jump::Project(host.to_owned(), project.folder.clone()));
                        }
                    });
                }
            }
        });
    }
    jump
}
