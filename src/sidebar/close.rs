use crate::{I, Model, Status, Summary, design as d, machines, session_title, space};
use cpui::Ui;

pub(crate) const DIALOG: &str = "close-agent";

#[derive(Default)]
pub(crate) struct CloseAgent {
    // The Agents list also shows sessions belonging to inactive SSH connections.
    pub(super) rename: Option<(String, String, String)>,
    target: Option<(String, String)>,
}

impl CloseAgent {
    pub(super) fn request(&mut self, ui: &mut Ui, m: &Model, s: &Summary) {
        self.target = Some((m.prefs.host.clone(), s.id.clone()));
        ui.open_dialog(DIALOG);
    }

    pub(crate) fn menu_item(&mut self, ui: &mut Ui, m: &Model, s: &Summary) {
        if ui
            .menu_item(tr!("close-agent"))
            .icon(I::Close)
            .disabled(!m.online || m.pending.contains(&s.id))
            .clicked()
        {
            self.request(ui, m, s);
        }
    }

    pub(crate) fn dialog(&mut self, ui: &mut Ui, current: &mut Model, peers: &mut machines::Peers) {
        if ui.is_dialog_open("rename-chat")
            && let Some((host, id, title)) = &mut self.rename
        {
            ui.dialog("rename-chat")
                .title(tr!("rename"))
                .children(|ui| {
                    ui.text_input(title)
                        .aria_label(tr!("rename"))
                        .autofocus()
                        .w_fill();
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .gap(space::SM)
                        .children(|ui| {
                            if ui.button(tr!("cancel")).ghost().clicked() {
                                ui.close_dialog("rename-chat");
                            }
                            let name = title.trim();
                            if ui
                                .button(tr!("save"))
                                .primary()
                                .disabled(name.is_empty() || name.len() > 512)
                                .clicked()
                            {
                                let model = if host == &current.prefs.host {
                                    Some(&mut *current)
                                } else {
                                    peers.get_mut(host)
                                };
                                if let Some(m) = model
                                    && let Some(s) = m.summaries.get_mut(id)
                                {
                                    s.title = Some(name.into());
                                    m.prefs.chat_titles.insert(id.clone(), name.into());
                                    m.prefs.save();
                                }
                                ui.close_dialog("rename-chat");
                            }
                        });
                });
        }
        if !ui.is_dialog_open(DIALOG) {
            self.target = None;
            return;
        }
        let Some((host, id)) = self.target.as_ref() else {
            return;
        };
        let model = if *host == current.prefs.host {
            Some(current)
        } else {
            peers.get_mut(host)
        };
        let Some(m) = model else {
            ui.close_dialog(DIALOG);
            return;
        };
        let Some(s) = m.summaries.get(id).filter(|s| s.status != Status::Closed) else {
            ui.close_dialog(DIALOG);
            return;
        };
        let mut confirm = false;
        ui.dialog(DIALOG)
            .title(tr!("close-agent-confirm"))
            .children(|ui| {
                ui.column().w_fill().gap(space::XS).children(|ui| {
                    ui.text(session_title(s))
                        .w_fill()
                        .font_semibold()
                        .line_clamp(2);
                    ui.text(format!(
                        "{} · {}",
                        machines::name(host),
                        m.prefs.workspace.agent_label(&s.cwd)
                    ))
                    .w_fill()
                    .muted()
                    .truncate();
                });
                ui.text(tr!("close-agent-hint")).w_fill();
                if matches!(s.status, Status::Working | Status::Blocked) {
                    ui.text(tr!("close-agent-running")).w_fill();
                }
                if m.has_content(id) {
                    ui.text(tr!("close-agent-draft")).w_fill();
                }
                if !m.online {
                    ui.text(tr!("host-disconnected")).muted();
                }
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button(tr!("cancel")).ghost().clicked() {
                            ui.close_dialog(DIALOG);
                        }
                        confirm = d::confirm_removal(
                            ui,
                            tr!("close-agent"),
                            !m.online || m.pending.contains(id),
                        );
                    });
            });
        if confirm {
            if m.close_agent(id) {
                ui.close_dialog(DIALOG);
            } else {
                ui.toast(tr!("submit-failed"));
            }
        }
    }
}
