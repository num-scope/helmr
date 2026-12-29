use super::{
    Action, Component, DIALOG, ENDPOINT, Mode, PUBLIC_KEY, Ui, Updates, core::Action as CoreAction,
};
use crate::design::{self as d, space};
use crate::settings::{block, detail_row as row, heading};
use std::time::{Duration, Instant, SystemTime};
use time::{OffsetDateTime, UtcOffset};

fn mode_row(ui: &mut Ui, component: Component, mode: &mut Mode, enabled: bool) {
    let old = *mode;
    let (label, detail) = match component {
        Component::Desktop => (
            tr!("app-updates"),
            match *mode {
                _ if !enabled => tr!("app-updates-disabled"),
                Mode::Auto => tr!("automatic-app-hint"),
                Mode::Notify => tr!("notify-app-hint"),
                Mode::Off => tr!("manual-app-hint"),
            },
        ),
        Component::Core => (
            tr!("core-updates"),
            match *mode {
                _ if std::env::var_os("HELMR_CORE").is_some() => {
                    tr!("custom-core-hint")
                }
                _ if !enabled => tr!("core-updates-disabled"),
                Mode::Auto => tr!("automatic-core-hint"),
                Mode::Notify => tr!("notify-core-hint"),
                Mode::Off => tr!("manual-core-hint"),
            },
        ),
    };
    row(ui, label, detail, |ui| {
        let mut t = ui.theme();
        if t.is_dark() {
            t.muted = t.background;
            t.surface = t.border_strong;
        } else {
            t.muted = t.border;
        }
        let mut selected = if enabled { old } else { Mode::Off };
        ui.with_theme(t, |ui| {
            ui.row().disabled(!enabled).children(|ui| {
                ui.segmented(&mut selected)
                    .small()
                    .aria_label(label)
                    .children(|g| {
                        g.item(Mode::Auto, tr!("automatic"));
                        g.item(Mode::Notify, tr!("notify-only"));
                        g.item(Mode::Off, tr!("off"));
                    });
            });
        });
        if enabled && old != selected {
            if helmr_protocol::home().is_some_and(|home| component.save(&home, selected).is_ok()) {
                *mode = selected;
            } else {
                ui.toast(tr!("update-mode-save-failed"));
            }
        }
    });
}

fn checked_at(at: SystemTime) -> String {
    let utc = OffsetDateTime::from(at);
    let Ok(offset) = UtcOffset::local_offset_at(utc) else {
        return format!("{:02}:{:02} UTC", utc.hour(), utc.minute());
    };
    let t = utc.to_offset(offset);
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn notes(ui: &mut Ui, repo: &str) {
    if ui
        .button(tr!("release-notes"))
        .outline()
        .small()
        .aria_label(tr!("view-release-notes", repo = repo))
        .clicked()
    {
        crate::media::Media::default()
            .follow(ui, &format!("https://github.com/num-scope/{repo}/releases"));
    }
}

impl Updates {
    pub fn restart_dialog(&mut self, ui: &mut Ui, proxy: &crate::proxy::Settings, modal: bool) {
        if self
            .worker
            .as_ref()
            .is_some_and(|w| w.action == Action::Install)
        {
            ui.open_dialog(DIALOG);
            ui.dialog(DIALOG)
                .title(tr!("preparing-to-restart"))
                .children(|ui| {
                    d::spinner(ui, d::ICON, tr!("preparing-to-restart"));
                });
            return;
        }
        let Some((version, at)) = &mut self.reminder else {
            if ui.is_dialog_open(DIALOG) {
                ui.close_dialog(DIALOG);
            }
            return;
        };
        let remaining = at.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            ui.request_repaint_after(remaining);
            return;
        }
        if !ui.is_dialog_open(DIALOG) {
            if modal || !ui.input().preedit.is_empty() {
                return;
            }
            ui.open_dialog(DIALOG);
        }
        let busy = self.worker.is_some() || self.core.action().is_some();
        let mut later = false;
        let mut restart = false;
        ui.dialog(DIALOG)
            .title(tr!("restart-update-title", v = version.as_str()))
            .children(|ui| {
                ui.text(tr!("restart-update-detail")).w_fill();
                if let Some(reason) = self.blocked {
                    ui.text(reason).w_fill().muted();
                }
                ui.row()
                    .w_fill()
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        notes(ui, "helmr");
                        ui.spacer();
                        later = ui.button(tr!("remind-later")).ghost().clicked();
                        restart = ui
                            .button(tr!("restart-now"))
                            .primary()
                            .disabled(busy || self.blocked.is_some())
                            .clicked();
                    });
            });
        if later {
            let delay = Duration::from_secs(3600);
            *at = Instant::now() + delay;
            ui.close_dialog(DIALOG);
            ui.request_repaint_after(delay);
            ui.toast(tr!("update-reminder-set"));
        } else if restart {
            self.start(ui, Action::Install, proxy);
        } else if ui.dialog_dismissed(DIALOG) {
            self.reminder = None;
        }
    }

    fn summary(&self, app: bool, core: bool) -> String {
        if !app && !core {
            return tr!("update-check-needs-installer").into();
        }
        match (self.worker.as_ref().map(|w| w.action), self.core.action()) {
            (Some(Action::Install), _) => return tr!("preparing-to-restart").into(),
            (Some(Action::Download), _) => return tr!("downloading-update").into(),
            (_, Some(CoreAction::Install)) => return tr!("updating-core").into(),
            (Some(Action::Check), _) | (_, Some(CoreAction::Check)) => {
                return tr!("checking-for-updates").into();
            }
            _ => {}
        }
        if self.error.is_some() || self.core.error.is_some() {
            return tr!("update-incomplete").into();
        }
        let available = self.package.is_some() || self.core.available().is_some();
        if let Some(checked) = self.checked {
            let status = if available {
                tr!("update-available")
            } else {
                tr!("up-to-date")
            };
            return tr!("last-checked", status = status, time = checked_at(checked));
        }
        if available {
            tr!("update-available").into()
        } else if app && core {
            tr!("update-check-hint").into()
        } else {
            tr!("no-checks-yet").into()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, running: Option<&str>, proxy: &crate::proxy::Settings) {
        self.core.refresh(ui);
        let app = PUBLIC_KEY.is_some() && ENDPOINT.is_some();
        let core = self.core.enabled();
        let busy = self.worker.is_some() || self.core.action().is_some();
        block(ui, |ui| {
            let previous = self.mode;
            mode_row(ui, Component::Desktop, &mut self.mode, app);
            if previous != self.mode
                && self.worker.is_none()
                && (previous == Mode::Off
                    || self.mode == Mode::Auto
                        && self.package.as_ref().is_some_and(|p| !p.downloaded))
            {
                self.next = None;
            }
            ui.separator();
            mode_row(ui, Component::Core, &mut self.core.mode, core);
            ui.separator();
            row(
                ui,
                tr!("check-for-updates"),
                &self.summary(app, core),
                |ui| {
                    if ui
                        .button(tr!("check-now"))
                        .outline()
                        .small()
                        .disabled(busy || !(app || core))
                        .clicked()
                    {
                        if app {
                            self.start(ui, Action::Check, proxy);
                        }
                        if core {
                            self.core.start(ui, CoreAction::Check, proxy);
                        }
                    }
                },
            );
        });

        heading(ui, "Helmr");
        block(ui, |ui| {
            let detail = if let Some(error) = self.error {
                error
            } else if let Some(worker) = &self.worker {
                match worker.action {
                    Action::Install => tr!("preparing-to-restart"),
                    Action::Download => tr!("verifying-download"),
                    Action::Check => tr!("checking-for-app-updates"),
                }
            } else {
                match &self.package {
                    Some(p) if !p.downloaded => tr!("restart-after-download"),
                    Some(_) => self.blocked.unwrap_or(tr!("update-downloaded")),
                    None => "",
                }
            };
            row(
                ui,
                concat!("Helmr ", env!("CARGO_PKG_VERSION")),
                detail,
                |ui| {
                    notes(ui, "helmr");
                    if let Some(package) = &self.package {
                        let ready = package.downloaded;
                        let label = if ready {
                            tr!("restart-and-update-to")
                        } else {
                            tr!("download")
                        };
                        if ui
                            .button(format!(
                                "{label} {}",
                                package.info.TargetFullRelease.Version
                            ))
                            .small()
                            .primary()
                            .disabled(busy || ready && self.blocked.is_some())
                            .clicked()
                        {
                            self.start(
                                ui,
                                if ready {
                                    Action::Install
                                } else {
                                    Action::Download
                                },
                                proxy,
                            );
                        }
                    }
                },
            );
        });

        heading(ui, "Helmr Core");
        block(ui, |ui| {
            let title = if running.is_none() && std::env::var_os("HELMR_CORE").is_some() {
                "Helmr Core".to_owned()
            } else {
                format!("Helmr Core {}", self.core.version(running))
            };
            let detail = match self.core.action() {
                Some(CoreAction::Install) => tr!("installing-core"),
                Some(CoreAction::Check) => tr!("checking-for-core-updates"),
                _ if self.core.error.is_some() => self.core.error.as_deref().unwrap_or_default(),
                _ if self
                    .core
                    .status
                    .as_ref()
                    .is_some_and(|s| s.holder != s.running) =>
                {
                    tr!("supervisor-update-deferred")
                }
                _ => "",
            };
            let mut install = false;
            row(ui, &title, detail, |ui| {
                notes(ui, "helmr-core");
                if core && let Some(v) = self.core.available() {
                    install = ui
                        .button(tr!("update-to-v", v = v))
                        .small()
                        .primary()
                        .disabled(busy)
                        .clicked();
                }
            });
            if install {
                self.core.start(ui, CoreAction::Install, proxy);
            }
        });
    }
}
