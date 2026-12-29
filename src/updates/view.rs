use super::{
    Action, Component, DIALOG, ENDPOINT, Mode, PUBLIC_KEY, Ui, Updates, core::Action as CoreAction,
};
use crate::design::{self as d, Typography, space};
use crate::settings::{block, detail_row as row};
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
    if t.date() == OffsetDateTime::now_utc().to_offset(offset).date() {
        format!("{:02}:{:02}", t.hour(), t.minute())
    } else {
        format!("{} {:02}:{:02}", t.date(), t.hour(), t.minute())
    }
}

fn check_status(checked: Option<SystemTime>, available: bool) -> String {
    match checked {
        Some(at) if available => tr!("last-checked", time = checked_at(at)),
        Some(at) => tr!("up-to-date", time = checked_at(at)),
        None if available => String::new(),
        None => tr!("no-checks-yet").into(),
    }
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
        if self.worker.as_ref().is_some_and(|w| w.action.installing()) {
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
        let confirm = self.confirm_core;
        let mut later = false;
        let mut restart = false;
        ui.dialog(DIALOG)
            .title(if confirm.is_some() {
                tr!("core-change-title", v = version.as_str())
            } else {
                tr!("restart-update-title", v = version.as_str())
            })
            .children(|ui| {
                ui.text(confirm.unwrap_or(tr!("restart-update-detail")))
                    .w_fill();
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
                        later = ui
                            .button(if confirm.is_some() {
                                tr!("cancel")
                            } else {
                                tr!("remind-later")
                            })
                            .ghost()
                            .clicked();
                        restart = ui
                            .button(if confirm.is_some() {
                                tr!("restart-with-core")
                            } else {
                                tr!("restart-now")
                            })
                            .primary()
                            .disabled(busy || self.blocked.is_some())
                            .clicked();
                    });
            });
        if later && confirm.is_some() || ui.dialog_dismissed(DIALOG) {
            self.reminder = None;
            self.confirm_core = None;
            ui.close_dialog(DIALOG);
        } else if later {
            let delay = Duration::from_secs(3600);
            *at = Instant::now() + delay;
            ui.close_dialog(DIALOG);
            ui.request_repaint_after(delay);
            ui.toast(tr!("update-reminder-set"));
        } else if restart {
            self.start(
                ui,
                if confirm.is_some() {
                    Action::InstallWithCore
                } else {
                    Action::Install
                },
                proxy,
            );
        }
    }

    pub fn show(&mut self, ui: &mut Ui, running: Option<&str>, proxy: &crate::proxy::Settings) {
        let app = PUBLIC_KEY.is_some() && ENDPOINT.is_some();
        let action = self.worker.as_ref().map(|w| w.action);
        let restarting = action.is_some_and(Action::installing);
        if !restarting {
            self.core.refresh(ui);
        }
        let core = self.core.enabled();
        let core_busy = self.core.action().is_some();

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
        });

        ui.row()
            .w_fill()
            .pt(space::XL)
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                ui.text(tr!("check-for-updates"))
                    .font_semibold()
                    .type_style(d::CONTROL);
                ui.text(tr!("check-only-hint"))
                    .w_fill()
                    .type_style(d::LABEL)
                    .muted();
                if ui
                    .button(tr!("check-now"))
                    .small()
                    .outline()
                    .disabled(!(app || core) || action.is_some() || core_busy)
                    .clicked()
                {
                    if app {
                        self.start(ui, Action::Check, proxy);
                    }
                    if core {
                        self.core.start(ui, CoreAction::Check, proxy);
                    }
                }
            });
        block(ui, |ui| {
            let detail = match action {
                Some(Action::Install | Action::InstallWithCore) => {
                    tr!("preparing-to-restart").into()
                }
                Some(Action::Download) => tr!("verifying-download").into(),
                Some(Action::Check | Action::Automatic) => tr!("checking-for-app-updates").into(),
                None if !app => String::new(),
                None => match self.error {
                    Some(message) => message.into(),
                    None => check_status(self.checked, self.package.is_some()),
                },
            };
            row(
                ui,
                concat!("Helmr ", env!("CARGO_PKG_VERSION")),
                &detail,
                |ui| notes(ui, "helmr"),
            );
            if let Some(package) = &self.package {
                ui.separator();
                let (label, detail, next) = if package.downloaded {
                    (
                        tr!("restart-and-update-to"),
                        self.blocked.unwrap_or(tr!("update-downloaded")),
                        Action::Install,
                    )
                } else {
                    (
                        tr!("download"),
                        tr!("restart-after-download"),
                        Action::Download,
                    )
                };
                let button = format!("{label} {}", package.info.TargetFullRelease.Version);
                let blocked = package.downloaded && (core_busy || self.blocked.is_some());
                row(ui, tr!("update-available"), detail, |ui| {
                    if ui
                        .button(button)
                        .small()
                        .primary()
                        .disabled(action.is_some() || blocked)
                        .clicked()
                    {
                        self.start(ui, next, proxy);
                    }
                });
            }
        });

        block(ui, |ui| {
            let title = if running.is_none() && std::env::var_os("HELMR_CORE").is_some() {
                "Helmr Core".to_owned()
            } else {
                format!("Helmr Core {}", self.core.version(running))
            };
            let detail = match (self.core.action(), &self.core.error) {
                (Some(CoreAction::Install), _) => tr!("installing-core").into(),
                (Some(CoreAction::Check), _) => tr!("checking-for-core-updates").into(),
                _ if !core => String::new(),
                (_, Some(error)) => error.clone(),
                _ if self
                    .core
                    .status
                    .as_ref()
                    .is_some_and(|s| s.holder != s.running) =>
                {
                    tr!("supervisor-update-deferred").into()
                }
                _ => check_status(self.core.checked, self.core.available().is_some()),
            };
            let disabled = !core || core_busy || restarting;
            row(ui, &title, &detail, |ui| notes(ui, "helmr-core"));
            if core && let Some(v) = self.core.available() {
                ui.separator();
                let button = tr!("update-to-v", v = v);
                row(ui, tr!("update-available"), "", |ui| {
                    if ui
                        .button(button)
                        .small()
                        .primary()
                        .disabled(disabled)
                        .clicked()
                    {
                        self.core.start(ui, CoreAction::Install, proxy);
                    }
                });
            }
        });
    }
}
