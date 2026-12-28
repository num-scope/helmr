use super::{
    Action, Component, ENDPOINT, Mode, PUBLIC_KEY, Ui, Updates, core::Action as CoreAction,
};
use crate::{
    design::{self as d, Typography, space},
    settings::{block, heading},
};
use std::time::SystemTime;
use time::{OffsetDateTime, UtcOffset};

fn row(ui: &mut Ui, title: &str, detail: &str, controls: impl FnOnce(&mut Ui)) {
    let inset = if ui.window_size().1 < 500.0 {
        space::XS
    } else {
        space::SM
    };
    ui.row()
        .w_fill()
        .py(inset)
        .gap(space::MD)
        .items_center()
        .children(|ui| {
            ui.column().w_fill().gap(space::XS).children(|ui| {
                ui.text(title).type_style(d::CONTROL);
                if !detail.is_empty() {
                    ui.text(detail).w_fill().type_style(d::LABEL).muted();
                }
            });
            controls(ui);
        });
}

fn mode_row(ui: &mut Ui, component: Component, mode: &mut Mode, enabled: bool) {
    let old = *mode;
    let (label, detail) = match component {
        Component::Desktop => (
            "桌面端更新",
            match *mode {
                _ if !enabled => "当前构建未启用桌面端更新",
                Mode::Auto => "启动时及每 24 小时检查并下载",
                Mode::Notify => "启动时及每 24 小时检查，手动下载",
                Mode::Off => "仅在点击「立即检查」时查找新版本",
            },
        ),
        Component::Core => (
            "Core 更新",
            match *mode {
                _ if std::env::var_os("HELMR_CORE").is_some() => "使用自定义后台，请自行管理版本",
                _ if !enabled => "当前构建未启用 Core 更新",
                Mode::Auto => "后台每 6 小时检查并安装兼容版本",
                Mode::Notify => "后台每 6 小时检查，手动安装",
                Mode::Off => "仅在手动检查时查找新版本",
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
                        g.item(Mode::Auto, "自动更新");
                        g.item(Mode::Notify, "仅通知");
                        g.item(Mode::Off, "关闭");
                    });
            });
        });
        if enabled && old != selected {
            if helmr_protocol::home().is_some_and(|home| component.save(&home, selected).is_ok()) {
                *mode = selected;
            } else {
                ui.toast("无法保存更新方式，请检查数据目录");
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
        .button("更新日志")
        .outline()
        .small()
        .aria_label(format!("查看 {repo} 更新日志"))
        .clicked()
    {
        crate::media::Media::default()
            .follow(ui, &format!("https://github.com/num-scope/{repo}/releases"));
    }
}

impl Updates {
    fn summary(&self, app: bool, core: bool) -> String {
        if !app && !core {
            return "请使用正式安装包检查更新".into();
        }
        match (self.worker.as_ref().map(|w| w.action), self.core.action()) {
            (Some(Action::Install), _) => return "正在准备重启…".into(),
            (Some(Action::Download), _) => return "正在下载更新…".into(),
            (_, Some(CoreAction::Install)) => return "正在更新 Core…".into(),
            (Some(Action::Check), _) | (_, Some(CoreAction::Check)) => {
                return "正在检查更新…".into();
            }
            _ => {}
        }
        if self.error.is_some() || self.core.error.is_some() {
            return "更新未完成，请查看下方提示".into();
        }
        let available = self.package.is_some() || self.core.available().is_some();
        if let Some(checked) = self.checked {
            let status = if available {
                "有新版本可用"
            } else {
                "已是最新版本"
            };
            return format!("{status} · 上次检查 {}", checked_at(checked));
        }
        if available {
            "有新版本可用".into()
        } else if app && core {
            "同时检查桌面端和本机 Core".into()
        } else {
            "尚未检查更新".into()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, running: Option<&str>) {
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
            row(ui, "检查更新", &self.summary(app, core), |ui| {
                if ui
                    .button("立即检查")
                    .outline()
                    .small()
                    .disabled(busy || !(app || core))
                    .clicked()
                {
                    if app {
                        self.start(ui, Action::Check);
                    }
                    if core {
                        self.core.start(ui, CoreAction::Check);
                    }
                }
            });
        });

        heading(ui, "Helmr");
        block(ui, |ui| {
            let detail = if let Some(error) = self.error {
                error
            } else if let Some(worker) = &self.worker {
                match worker.action {
                    Action::Install => "正在准备重启…",
                    Action::Download => "正在下载并校验更新…",
                    Action::Check => "正在检查桌面端更新…",
                }
            } else {
                match &self.package {
                    Some(p) if !p.downloaded => "下载后可重启安装",
                    Some(_) if self.unsaved => "请先处理未发送的消息和附件，再重启安装",
                    Some(_) => "下载完成，重启后安装",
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
                        let label = if ready { "重启更新至" } else { "下载" };
                        if ui
                            .button(format!(
                                "{label} {}",
                                package.info.TargetFullRelease.Version
                            ))
                            .small()
                            .primary()
                            .disabled(busy || ready && self.unsaved)
                            .clicked()
                        {
                            self.start(
                                ui,
                                if ready {
                                    Action::Install
                                } else {
                                    Action::Download
                                },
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
                Some(CoreAction::Install) => "正在更新引擎，智能体会继续运行…",
                Some(CoreAction::Check) => "正在检查 Core 更新…",
                _ if self.core.error.is_some() => self.core.error.as_deref().unwrap_or_default(),
                _ if self
                    .core
                    .status
                    .as_ref()
                    .is_some_and(|s| s.holder != s.running) =>
                {
                    "新版引擎已接管，托管进程将在空闲后更新"
                }
                _ => "",
            };
            let mut install = false;
            row(ui, &title, detail, |ui| {
                notes(ui, "helmr-core");
                if core && let Some(v) = self.core.available() {
                    install = ui
                        .button(format!("更新至 {v}"))
                        .small()
                        .primary()
                        .disabled(busy)
                        .clicked();
                }
            });
            if install {
                self.core.start(ui, CoreAction::Install);
            }
        });
    }
}
