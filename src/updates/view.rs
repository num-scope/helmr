use super::{
    Action, Component, DIALOG, ENDPOINT, Mode, PUBLIC_KEY, Ui, Updates, core::Action as CoreAction,
};
use crate::design::{self as d, Typography, space};
use crate::settings::{Search, block, segmented_theme};
use std::time::{Duration, Instant, SystemTime};
use time::{OffsetDateTime, UtcOffset};

fn mode_row(
    ui: &mut Ui,
    component: Component,
    mode: &mut Mode,
    enabled: bool,
    search: &mut Search,
) {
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
    let mut selected = if enabled { old } else { Mode::Off };
    search.detail_row(ui, label, detail, |ui| {
        ui.with_theme(segmented_theme(ui.theme()), |ui| {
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
    });
    if enabled && old != selected {
        if helmr_protocol::home().is_some_and(|home| component.save(&home, selected).is_ok()) {
            *mode = selected;
        } else {
            ui.toast(tr!("update-mode-save-failed"));
        }
    }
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

fn check_status(checked: Option<SystemTime>, available: bool) -> &'static str {
    if available {
        tr!("update-available")
    } else if checked.is_some() {
        tr!("up-to-date")
    } else {
        tr!("no-checks-yet")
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

fn download_label(percent: i16) -> String {
    if percent == 100 {
        tr!("verifying-download").to_owned()
    } else {
        tr!("app-download-progress", percent = percent)
    }
}

fn download_progress(ui: &mut Ui, percent: i16) {
    use cpui::{LineCap, Path, StrokeStyle};
    use std::f32::consts::{FRAC_PI_2, TAU};

    let label = download_label(percent);
    let size = d::SMALL_CONTROL;
    let response = ui
        .canvas(size, size)
        .aria_role(cpui::accesskit::Role::ProgressIndicator)
        .aria_label(&label)
        .aria_range(percent as f64, 0., 100.)
        .paint(|p| {
            let accent = p.theme().accent;
            let center = (size as f32 / 2., size as f32 / 2.);
            let stroke = 1.75;
            let radius = (d::STATUS_ICON as f32 - stroke) / 2.;
            p.circle(center, radius, stroke, accent.alpha(0.2));
            if percent > 0 {
                let mut arc = Path::new();
                arc.arc(
                    center,
                    radius,
                    -FRAC_PI_2,
                    TAU * percent as f32 / 100. - FRAC_PI_2,
                );
                p.stroke_path(&arc, StrokeStyle::new(stroke).cap(LineCap::Round), accent);
            }
        });
    ui.tooltip(&response, &label);
}

impl Updates {
    pub(crate) fn sidebar_button(&mut self, ui: &mut Ui, proxy: &crate::proxy::Settings) {
        let Some(package) = self.package.as_ref().filter(|p| !p.downloaded) else {
            return;
        };
        if let Some(worker) = &self.worker
            && worker.action == Action::Download
        {
            download_progress(ui, worker.percent);
            return;
        }
        let label = tr!(
            "download-app-update",
            v = package.info.TargetFullRelease.Version.as_str()
        );
        let mut theme = d::icon_button_theme(ui.theme(), d::ICON);
        theme.control_height = theme.control_height_sm;
        theme.foreground = theme.accent;
        let clicked = ui.with_theme(theme, |ui| {
            ui.button(&label)
                .icon(crate::I::Download)
                .icon_only()
                .ghost()
                .tooltip(&label)
                .disabled(self.worker.is_some())
                .clicked()
        });
        if clicked {
            self.start(ui, Action::Download, proxy);
        }
    }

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
        let blocker = self.restart_blocker();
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
                if let Some(reason) = blocker {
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
                            .disabled(self.worker.is_some() || blocker.is_some())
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

    pub fn show(
        &mut self,
        ui: &mut Ui,
        running: Option<&str>,
        proxy: &crate::proxy::Settings,
        search: &mut Search,
    ) {
        let app = PUBLIC_KEY.is_some() && ENDPOINT.is_some();
        let action = self.worker.as_ref().map(|w| w.action);
        let restarting = action.is_some_and(Action::installing);
        if !restarting {
            self.core.refresh(ui);
        }
        let core = self.core.enabled();
        let check_app = app && action.is_none();
        let check_core = !restarting && self.core.can_start(CoreAction::Check);

        let downloaded = self.package.as_ref().is_some_and(|p| p.downloaded);
        let blocker = if downloaded {
            self.restart_blocker()
        } else {
            None
        };
        let progress;
        let app_status = match &self.worker {
            Some(w) if w.action.installing() => tr!("preparing-to-restart"),
            Some(w) if w.action == Action::Download => {
                progress = download_label(w.percent);
                &progress
            }
            Some(_) => tr!("checking-for-app-updates"),
            None if !app => "",
            None => self.error.unwrap_or_else(|| {
                if downloaded {
                    tr!("update-downloaded")
                } else {
                    check_status(self.checked, self.package.is_some())
                }
            }),
        };
        let core_status = match (self.core.action(), self.core.error.as_deref()) {
            (Some(CoreAction::Install), _) => tr!("installing-core"),
            (Some(CoreAction::Check), _) => tr!("checking-for-core-updates"),
            _ if !core => "",
            (_, Some(error)) => error,
            _ if self
                .core
                .status
                .as_ref()
                .is_some_and(|s| s.holder != s.running) =>
            {
                tr!("supervisor-update-deferred")
            }
            _ => check_status(self.core.checked, self.core.available().is_some()),
        };
        // Both workers belong to one click, even if they finish in different minutes.
        let checked = self
            .last_manual_check
            .or_else(|| {
                self.checked
                    .filter(|_| app)
                    .max(self.core.checked.filter(|_| core))
            })
            .map(|time| tr!("last-checked", time = checked_at(time)));
        // Share matching results, keeping errors and update actions with each component.
        let common = app
            && core
            && self.error.is_none()
            && self.core.error.is_none()
            && app_status == core_status;
        let summary = match checked {
            _ if !app && !core => tr!("enable-updates-hint").into(),
            Some(time) if common => format!("{app_status} · {time}"),
            Some(time) => time,
            None if common => app_status.into(),
            None => tr!("check-only-hint").into(),
        };
        let app_detail = if common { "" } else { app_status };
        let core_detail = if common { "" } else { core_status }.to_owned();

        block(ui, |ui| {
            let previous = self.mode;
            mode_row(ui, Component::Desktop, &mut self.mode, app, search);
            if previous != self.mode
                && self.worker.is_none()
                && (previous == Mode::Off
                    || self.mode == Mode::Auto
                        && self.package.as_ref().is_some_and(|p| !p.downloaded))
            {
                self.next = None;
            }
            ui.separator();
            mode_row(ui, Component::Core, &mut self.core.mode, core, search);
            ui.separator();
            search.detail_row(ui, tr!("check-for-updates"), &summary, |ui| {
                if ui
                    .button(tr!("check-now"))
                    .outline()
                    .small()
                    .disabled(!check_app && !check_core)
                    .clicked()
                {
                    self.last_manual_check = Some(SystemTime::now());
                    if check_app {
                        self.start(ui, Action::Check, proxy);
                    }
                    if check_core {
                        self.core.start(ui, CoreAction::Check, proxy);
                    }
                }
            });
        });

        search.heading(ui, "Helmr");
        block(ui, |ui| {
            search.detail_row(
                ui,
                concat!("Helmr ", env!("CARGO_PKG_VERSION")),
                app_detail,
                |ui| {
                    notes(ui, "helmr");
                    if let Some(package) = &self.package {
                        let (label, next) = if downloaded {
                            (tr!("restart-and-update-to"), Action::Install)
                        } else {
                            (tr!("download"), Action::Download)
                        };
                        let button = format!("{label} {}", package.info.TargetFullRelease.Version);
                        if ui
                            .button(button)
                            .small()
                            .primary()
                            .disabled(action.is_some() || blocker.is_some())
                            .clicked()
                        {
                            self.start(ui, next, proxy);
                        }
                    }
                },
            );
            if let Some(hint) = blocker {
                ui.column().w_fill().pb(space::XS).children(|ui| {
                    ui.text(hint).w_fill().type_style(d::LABEL).muted();
                });
            }
        });

        search.heading(ui, "Helmr Core");
        block(ui, |ui| {
            let title = if running.is_none() && std::env::var_os("HELMR_CORE").is_some() {
                "Helmr Core".to_owned()
            } else {
                format!("Helmr Core {}", self.core.version(running))
            };
            search.detail_row(ui, &title, &core_detail, |ui| {
                notes(ui, "helmr-core");
                if core
                    && let Some(v) = self.core.available()
                    && ui
                        .button(tr!("update-to-v", v = v))
                        .small()
                        .primary()
                        .disabled(restarting || !self.core.can_start(CoreAction::Install))
                        .clicked()
                {
                    self.core.start(ui, CoreAction::Install, proxy);
                }
            });
        });
    }
}
