use super::{Search, Ui, block, hint, switch};
use crate::proxy::{Mode, Settings};

pub(super) struct Form {
    draft: Settings,
    password: String,
}

impl Form {
    pub fn new(settings: &Settings) -> Self {
        Self {
            draft: settings.clone(),
            password: String::new(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, saved: &mut Settings, search: &mut Search) {
        let draft = &mut self.draft;
        block(ui, |ui| {
            search.row(ui, tr!("proxy-mode"), |ui| {
                ui.select(
                    &mut draft.mode,
                    &[
                        (Mode::System, tr!("proxy-system")),
                        (Mode::Direct, tr!("proxy-direct")),
                        (Mode::Custom, tr!("custom")),
                    ],
                )
                .w(180)
                .aria_label(tr!("proxy-mode"));
            });
            if draft.mode != Mode::Custom {
                self.password.clear();
                return;
            }
            let width = (ui.available_width() * 0.62).min(320.);
            ui.separator();
            search.row(ui, tr!("proxy-server"), |ui| {
                ui.text_input(&mut draft.server)
                    .placeholder("http://127.0.0.1:7890")
                    .aria_label(tr!("proxy-server"))
                    .w(width);
            });
            ui.separator();
            search.row(ui, tr!("proxy-auth"), |ui| {
                switch(ui, &mut draft.auth, tr!("proxy-auth"));
            });
            if !draft.auth {
                self.password.clear();
                return;
            }
            ui.separator();
            search.row(ui, tr!("proxy-username"), |ui| {
                ui.text_input(&mut draft.username)
                    .aria_label(tr!("proxy-username"))
                    .w(width);
            });
            ui.separator();
            search.row(ui, tr!("proxy-password"), |ui| {
                ui.text_input(&mut self.password)
                    .password()
                    .revealable()
                    .placeholder(if saved.has_password_for(draft) {
                        tr!("proxy-password-saved")
                    } else {
                        ""
                    })
                    .aria_label(tr!("proxy-password"))
                    .w(width);
            });
        });
        hint(ui, tr!("proxy-scope"));
        let changed = draft.mode != saved.mode
            || draft.mode == Mode::Custom && (draft != saved || !self.password.is_empty());
        if ui
            .button(tr!("save-changes"))
            .small()
            .primary()
            .disabled(!changed)
            .clicked()
        {
            match saved.save(draft.clone(), &self.password) {
                Ok(()) => {
                    *self = Self::new(saved);
                    ui.toast(tr!("proxy-saved"));
                }
                Err(message) => {
                    ui.toast(message);
                }
            }
        }
    }
}
