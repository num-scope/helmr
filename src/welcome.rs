use crate::design::{self as d, Typography, radius, space};
use crate::{
    I, Model, agent, brand, compact_path, folder, provider_name, settings, sidebar::Navigation,
};
use cpui::Ui;
use serde::{Deserialize, Serialize};

// Keep the header and footer in place when the step or detection state changes.
const STEP_HEIGHT: i32 = 228;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Agents,
    Project,
}

#[derive(Default)]
pub struct Guide {
    folder: String,
    example: bool,
}

impl Guide {
    pub fn show(&mut self, ui: &mut Ui, m: &mut Model, nav: &mut Navigation, step: Step) {
        let (width, height) = ui.window_size();
        let gap = if height < 580. { space::MD } else { space::XXL };
        ui.column().fill().gap(0).children(|ui| {
            ui.row()
                .w_fill()
                .h(d::SIDEBAR_HEADER)
                .drag_window()
                .children(|_| {});
            ui.scroll().fill().children(|ui| {
                ui.column()
                    .w_fill()
                    .min_h((height as i32 - d::SIDEBAR_HEADER).max(0))
                    .items_center()
                    .justify_center()
                    .pb(d::SIDEBAR_HEADER)
                    .children(|ui| {
                        ui.column()
                            .w((width as i32 - 64).min(480))
                            .gap(gap)
                            .children(|ui| {
                                header(ui, m, step);
                                match step {
                                    Step::Agents => agents(ui, m),
                                    Step::Project => self.project(ui, m, nav),
                                }
                                self.actions(ui, m, step);
                            });
                    });
            });
        });
    }

    fn project(&mut self, ui: &mut Ui, m: &Model, nav: &mut Navigation) {
        if let Some(path) = nav.project_folder(ui) {
            self.folder = path;
        }
        let t = ui.theme();
        crate::motion::page(ui, "project")
            .w_fill()
            .min_h(STEP_HEIGHT)
            .gap(space::MD)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::MD)
                    .h(72)
                    .px(space::LG)
                    .bg(t.muted)
                    .rounded(radius::PANEL)
                    .children(|ui| {
                        ui.icon(I::FolderOpen).size(20).text_color(t.accent);
                        if self.folder.is_empty() {
                            ui.text(tr!("welcome-no-folder"))
                                .w_fill()
                                .muted()
                                .type_style(d::CONTROL);
                        } else {
                            ui.column().w_fill().gap(space::XXS).children(|ui| {
                                ui.text(folder(&self.folder))
                                    .w_fill()
                                    .truncate()
                                    .font_medium()
                                    .type_style(d::CONTROL);
                                ui.text(compact_path(&self.folder))
                                    .w_fill()
                                    .truncate()
                                    .tooltip(&self.folder)
                                    .muted()
                                    .type_style(d::LABEL);
                            });
                        }
                        let label = if self.folder.is_empty() {
                            tr!("welcome-browse")
                        } else {
                            tr!("welcome-change")
                        };
                        if ui.button(label).outline().clicked() {
                            nav.add_project(ui, m);
                        }
                    });
                ui.column()
                    .w_fill()
                    .gap(space::SM)
                    .px(space::LG)
                    .py(space::MD)
                    .rounded(radius::PANEL)
                    .border(1, t.border)
                    .children(|ui| {
                        ui.checkbox(&mut self.example, tr!("welcome-use-example"));
                        ui.text(tr!("welcome-example"))
                            .w_fill()
                            .type_style(d::BODY)
                            .muted();
                    });
                ui.text(tr!("welcome-send"))
                    .w_fill()
                    .type_style(d::LABEL)
                    .muted();
            });
    }

    fn actions(&mut self, ui: &mut Ui, m: &mut Model, step: Step) {
        let mut next = Some(step);
        ui.row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                if ui.button(tr!("start-personal-chat")).ghost().clicked() {
                    m.open_chats();
                    next = None;
                }
                ui.spacer();
                let project = step == Step::Project;
                if project && ui.button(tr!("back")).ghost().clicked() {
                    next = Some(Step::Agents);
                }
                let label = if project {
                    tr!("welcome-open")
                } else {
                    tr!("welcome-next")
                };
                if ui
                    .button(label)
                    .icon_end(I::ArrowRight)
                    .primary()
                    .disabled(project && self.folder.is_empty())
                    .clicked()
                {
                    if !project {
                        next = Some(Step::Project);
                    } else if std::path::Path::new(&self.folder).is_dir() {
                        self.open(m);
                        ui.request_repaint();
                    } else {
                        ui.toast(tr!("invalid-project-folder"));
                    }
                }
            });
        if next != Some(step) {
            if next.is_none() {
                *self = Self::default();
            }
            m.prefs.onboarding = next;
            m.prefs.save();
            ui.request_repaint();
        }
    }

    fn open(&mut self, m: &mut Model) {
        let path = std::mem::take(&mut self.folder);
        m.prefs.onboarding = None;
        m.prefs.workspace.hidden.remove(&path);
        m.prefs.workspace.ensure(&path);
        m.remember_folder(path);
        m.select(String::new());
        if self.example {
            m.drafts
                .entry(m.compose_key().to_owned())
                .or_insert_with(|| tr!("welcome-example").into());
        }
    }
}

fn header(ui: &mut Ui, m: &mut Model, step: Step) {
    let muted = ui.theme().muted_foreground;
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            brand(ui, d::WELCOME_MARK);
            ui.spacer();
            let language = &mut m.prefs.settings.language;
            let previous = *language;
            let original = tr!("default-space");
            ui.icon(I::Globe).size(d::ICON).text_color(muted);
            settings::language_picker(ui, language);
            if *language != previous {
                language.apply(ui);
                let w = &mut m.prefs.workspace;
                if w.projects.is_empty() && w.spaces == [original] && w.hidden.is_empty() {
                    w.rename_space(original, tr!("default-space"));
                }
                m.prefs.save();
                ui.waker().wake();
            }
        });
    let (title, subtitle) = match step {
        Step::Agents => (tr!("welcome-title"), tr!("welcome-description")),
        Step::Project => (tr!("welcome-project"), tr!("welcome-trust")),
    };
    ui.column().w_fill().gap(space::XS).children(|ui| {
        ui.text(title).type_style(d::DISPLAY).font_semibold();
        ui.text(subtitle).w_fill().type_style(d::BODY).muted();
    });
}

fn agents(ui: &mut Ui, m: &mut Model) {
    let t = ui.theme();
    let offline = !m.online && m.connection_error.is_some();
    let checking = !offline && m.agents.supported.is_none();
    crate::motion::page(ui, "agents")
        .w_fill()
        .min_h(STEP_HEIGHT)
        .gap(space::SM)
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.text(tr!("welcome-local"))
                        .w_fill()
                        .font_semibold()
                        .type_style(d::CONTROL);
                    let label = if offline {
                        tr!("reconnect")
                    } else {
                        tr!("check-again")
                    };
                    if ui
                        .button(label)
                        .small()
                        .ghost()
                        .icon(I::Refresh)
                        .disabled(checking)
                        .clicked()
                    {
                        if offline {
                            m.next_host = Some(String::new());
                            ui.waker().wake();
                        } else if m.submit(helmr_protocol::Command::Providers {}) {
                            m.agents.supported = None;
                        } else {
                            ui.toast(tr!("agent-detection-failed"));
                        }
                    }
                });
            ui.column()
                .w_fill()
                .px(space::LG)
                .gap(0)
                .border(1, t.border)
                .rounded(radius::PANEL)
                .children(|ui| {
                    if checking {
                        ui.row()
                            .w_fill()
                            .h((d::SETTINGS_ROW + 1) * settings::agents::GUIDES.len() as i32 - 1)
                            .gap(space::SM)
                            .items_center()
                            .justify_center()
                            .children(|ui| {
                                d::spinner(ui, d::ICON, tr!("checking-agents"));
                                ui.text(tr!("checking-agents")).muted().type_style(d::LABEL);
                            });
                        return;
                    }
                    for (i, (id, guide)) in settings::agents::GUIDES.into_iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        ui.key(id, |ui| {
                            ui.row()
                                .w_fill()
                                .h(d::SETTINGS_ROW)
                                .gap(space::SM)
                                .items_center()
                                .children(|ui| {
                                    agent::mark(ui, id);
                                    ui.text(provider_name(id))
                                        .w_fill()
                                        .type_style(d::CONTROL)
                                        .font_medium();
                                    if !offline && m.providers.iter().any(|name| name == id) {
                                        ui.icon(I::Check).size(d::ICON).text_color(t.success);
                                        ui.text(tr!("agent-detected")).type_style(d::LABEL);
                                    } else if ui
                                        .button(tr!("agent-install-guide"))
                                        .small()
                                        .ghost()
                                        .icon_end(I::ExternalLink)
                                        .clicked()
                                    {
                                        crate::media::Media::default().follow(ui, guide);
                                    }
                                });
                        });
                    }
                });
            ui.text(if offline {
                tr!("welcome-offline")
            } else {
                tr!("welcome-hint")
            })
            .w_fill()
            .muted()
            .type_style(d::LABEL);
        });
}
