use crate::{
    I, Model,
    design::{self as d, Typography, radius, space},
    settings,
};
use cpui::Ui;
use std::collections::HashMap;

pub const MANAGE: &str = "machines";
pub const ADD: &str = "add-machine";
pub const REMOVE: &str = "remove-machine";
pub type Peers = HashMap<String, Model>;

#[derive(Default)]
pub struct Panel {
    address: String,
    aliases: Vec<String>,
    read_error: bool,
    removing: String,
}

pub(crate) fn name(host: &str) -> &str {
    if host.is_empty() {
        tr!("this-computer")
    } else {
        host
    }
}

fn glyph(host: &str) -> I {
    if host.is_empty() {
        I::Monitor
    } else {
        I::Server
    }
}

// An icon layered above a sibling button would otherwise intercept its clicks.
fn overlay_icon(ui: &mut Ui, icon: I, size: i32, color: cpui::Color) {
    ui.canvas(size, size).pointer_events_none().paint(move |p| {
        p.icon(
            icon,
            cpui::Rect::new(0., 0., size as f32, size as f32),
            color,
        );
    });
}

pub(crate) fn hosts(m: &Model) -> impl Iterator<Item = &str> {
    std::iter::once("").chain(m.prefs.settings.hosts.iter().map(String::as_str))
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Saved,
    Connecting,
    NeedsInstall,
    Installing,
    Connected,
    Disconnected,
}

impl Status {
    fn of(model: Option<&Model>) -> Self {
        match model {
            None => Self::Saved,
            Some(m) if m.online => Self::Connected,
            Some(m) if m.install_request.is_some() => Self::NeedsInstall,
            Some(m) if m.installing => Self::Installing,
            Some(m) if m.connection_error.is_some() => Self::Disconnected,
            _ => Self::Connecting,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Saved => "未连接",
            Self::Connecting => "连接中",
            Self::NeedsInstall => "待安装",
            Self::Installing => "安装中",
            Self::Connected => "已连接",
            Self::Disconnected => "连接失败",
        }
    }

    fn dot(self, ui: &mut Ui) {
        let t = ui.theme();
        let color = match self {
            Self::Connected => t.success,
            Self::Connecting | Self::NeedsInstall | Self::Installing => t.warning,
            Self::Disconnected => t.danger,
            Self::Saved => t.muted_foreground.alpha(0.55),
        };
        ui.column()
            .size(space::SM, space::SM)
            .rounded_full()
            .bg(color)
            .children(|_| {});
    }
}

impl Panel {
    pub fn selector(&mut self, ui: &mut Ui, m: &mut Model, peers: &Peers) {
        let host = &m.prefs.host;
        let state = Status::of(Some(m));
        let collapsed = m.prefs.collapsed;
        let trigger = ui
            .stack()
            .h(d::SMALL_CONTROL)
            .min_w(d::SMALL_CONTROL)
            .justify_center()
            .items_center()
            .children(|ui| {
                let mut theme = ui.theme();
                let ink = theme.foreground;
                theme.muted = ink.alpha(0.07);
                let button = ui.with_theme(theme, |ui| {
                    ui.button("")
                        .small()
                        .w_fill()
                        .ghost()
                        .aria_label(format!("切换主机，{}", name(host)))
                        .aria_description(state.label())
                        .response()
                });
                if collapsed {
                    overlay_icon(ui, glyph(host), d::ICON, ink);
                } else {
                    ui.row()
                        .pl(space::SM)
                        .pr(space::XS)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            overlay_icon(ui, glyph(host), d::ICON, ink);
                            ui.text(name(host)).type_style(d::LABEL).truncate();
                            overlay_icon(ui, I::ChevronDown, d::STATUS_ICON, ink);
                        });
                }
                button
            });
        if !collapsed {
            state.dot(ui);
        }
        ui.dropdown_menu(&trigger).children(|ui| {
            let mut next = None;
            for h in hosts(m) {
                let current = m.prefs.host == h;
                let status = if current {
                    state
                } else {
                    Status::of(peers.get(h))
                };
                let selected = ui.stack().w(d::GROUP_MENU_WIDTH).h(d::ROW).children(|ui| {
                    let hit = ui
                        .menu_item("")
                        .icon(glyph(h))
                        .aria_label(name(h))
                        .aria_description(if current {
                            format!("当前主机，{}", status.label())
                        } else {
                            status.label().to_string()
                        })
                        .disabled(m.online && m.pending.contains("") && !current)
                        .response();
                    ui.row()
                        .fill()
                        .pl(d::ICON + 2 * space::SM)
                        .pr(space::MD)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            ui.text(name(h)).type_style(d::LABEL).w_fill().truncate();
                            if current {
                                let accent = ui.theme().accent;
                                overlay_icon(ui, I::Check, d::STATUS_ICON, accent);
                            } else if status != Status::Saved {
                                status.dot(ui);
                            }
                        });
                    hit.clicked()
                });
                if selected && (!current || status == Status::Disconnected) {
                    next = Some(h.to_owned());
                }
            }
            if let Some(h) = next {
                m.next_host = Some(h);
                ui.request_repaint();
            }
            ui.menu_separator();
            if ui.menu_item("添加主机").icon(I::Plus).clicked() {
                self.open_add(ui);
            }
            if ui.menu_item("管理主机").icon(I::Settings).clicked() {
                ui.open_dialog(MANAGE);
            }
        });
    }

    pub fn manage(&mut self, ui: &mut Ui, m: &mut Model, peers: &Peers) {
        let t = ui.theme();
        let mut switch = None;
        let in_settings = ui.window() == settings::window();
        // Include the separator between hosts, keeping the last action fully visible.
        let row_height = d::DETAIL_ROW + 1;
        let visible_rows = (ui.window_size().1 as i32 / 2 / row_height).max(1);
        let host_count = m.prefs.settings.hosts.len() + 1;
        let rows = |ui: &mut Ui| {
            for (index, h) in hosts(m).enumerate() {
                if index > 0 {
                    ui.separator();
                }
                let current = h == m.prefs.host;
                let model = if current { Some(&*m) } else { peers.get(h) };
                let status = Status::of(model);
                let mut detail = status.label().to_owned();
                if status == Status::Connected
                    && let Some(version) = model.and_then(|p| p.client.server_version())
                {
                    detail.push_str(&format!(" · helmr-core {version}"));
                }
                ui.key(h, |ui| {
                    ui.row()
                        .w_fill()
                        .h(d::DETAIL_ROW)
                        .gap(space::MD)
                        .items_center()
                        .children(|ui| {
                            ui.icon(glyph(h))
                                .size(d::SEND_ICON)
                                .text_color(t.muted_foreground);
                            ui.column().w_fill().gap(space::XXS).children(|ui| {
                                let (_, title) = ui.row().w_fill().children_with_response(|ui| {
                                    ui.text(name(h))
                                        .font_medium()
                                        .type_style(d::CONTROL)
                                        .w_fill()
                                        .truncate();
                                });
                                if title.hovered() {
                                    let font = cpui::Font::ui(t.text_size(d::CONTROL.size))
                                        .weight(cpui::FontWeight::MEDIUM);
                                    if ui.font_system().measure(font, name(h)) > title.rect().w {
                                        ui.tooltip_with(&title, name(h)).side(cpui::Side::Top);
                                    }
                                }
                                ui.row()
                                    .w_fill()
                                    .gap(space::XS)
                                    .items_center()
                                    .children(|ui| {
                                        status.dot(ui);
                                        ui.text(detail)
                                            .type_style(d::CAPTION)
                                            .muted()
                                            .w_fill()
                                            .truncate();
                                    });
                            });
                            if current
                                && !matches!(status, Status::Disconnected | Status::NeedsInstall)
                            {
                                ui.text("当前主机").type_style(d::CAPTION).muted();
                            } else {
                                let action = match status {
                                    Status::Saved => "连接",
                                    Status::NeedsInstall => "查看安装",
                                    Status::Disconnected => "重新连接",
                                    _ => "切换",
                                };
                                if ui
                                    .button(action)
                                    .small()
                                    .outline()
                                    .disabled(m.online && m.pending.contains(""))
                                    .clicked()
                                {
                                    switch = Some(h.to_owned());
                                }
                            }
                            if !current
                                && !h.is_empty()
                                && status != Status::Installing
                                && d::remove_icon(ui, I::Trash, "移除主机")
                            {
                                self.removing = h.to_owned();
                                ui.open_dialog(REMOVE);
                            }
                        });
                    if let Some(error) = model.and_then(|p| p.connection_error.as_deref()) {
                        ui.text(error)
                            .w_fill()
                            .type_style(d::CAPTION)
                            .text_color(t.danger)
                            .mb(space::SM);
                    }
                });
            }
        };
        ui.column()
            .w_fill()
            .py(space::XS)
            .rounded(radius::PANEL)
            .border(1, t.border)
            .bg(if t.is_dark() { t.surface } else { t.background })
            .children(|ui| {
                let list = if !in_settings && host_count > visible_rows as usize {
                    ui.scroll()
                        .h(visible_rows * row_height - 1)
                        .scrollbar(cpui::Scrollbar::Auto)
                } else {
                    ui.column()
                };
                list.w_fill().px(space::LG).gap(0).children(rows);
            });
        ui.row()
            .w_fill()
            .mt(if in_settings { space::MD } else { 0 })
            .justify_end()
            .children(|ui| {
                if ui
                    .button("添加主机")
                    .icon(I::Plus)
                    .small()
                    .outline()
                    .clicked()
                {
                    self.open_add(ui);
                }
            });
        if let Some(host) = switch {
            m.next_host = Some(host);
            if in_settings {
                ui.close_window();
            } else {
                ui.close_dialog(MANAGE);
            }
            ui.waker().wake();
        }
    }

    fn open_add(&mut self, ui: &mut Ui) {
        self.address.clear();
        let hosts = helmr_client::ssh_hosts();
        self.read_error = hosts.is_err();
        self.aliases = hosts.unwrap_or_default();
        ui.open_dialog(ADD);
    }

    fn add_form(&mut self, ui: &mut Ui, m: &Model) -> Option<String> {
        let saved = &m.prefs.settings.hosts;
        let mut selected = None;
        let t = ui.theme();
        if !self.aliases.is_empty() {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("来自 ~/.ssh/config").type_style(d::LABEL).muted();
                ui.spacer();
                ui.text(format!("{} 个别名", self.aliases.len()))
                    .type_style(d::CAPTION)
                    .muted();
            });
            let height = d::NAV_ROW * self.aliases.len().min(4) as i32;
            ui.scroll().w_fill().h(height).children(|ui| {
                ui.column().w_fill().gap(0).pr(space::SM).children(|ui| {
                    for h in &self.aliases {
                        ui.key(h, |ui| {
                            ui.row()
                                .h(d::NAV_ROW)
                                .w_fill()
                                .gap(space::SM)
                                .items_center()
                                .children(|ui| {
                                    ui.icon(I::Server)
                                        .size(d::ICON)
                                        .text_color(t.muted_foreground);
                                    ui.text(h).type_style(d::LABEL).w_fill().truncate();
                                    if saved.iter().any(|s| s.eq_ignore_ascii_case(h)) {
                                        ui.text("已添加").type_style(d::CAPTION).muted();
                                    } else if ui
                                        .button("添加")
                                        .small()
                                        .outline()
                                        .aria_label(format!("添加 {h}"))
                                        .clicked()
                                    {
                                        selected = Some(h.clone());
                                    }
                                });
                        });
                    }
                });
            });
            ui.separator();
        }
        ui.row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                let submit = ui
                    .text_input(&mut self.address)
                    .aria_label("SSH 主机")
                    .placeholder("SSH 别名或 user@host")
                    .w_fill()
                    .clearable()
                    .autofocus()
                    .submitted();
                let alias = self.address.trim();
                let valid = helmr_client::valid_host(alias);
                let exists = saved
                    .iter()
                    .any(|s| s == alias || (!alias.contains('@') && s.eq_ignore_ascii_case(alias)));
                let click = ui
                    .button(if exists { "已添加" } else { "添加" })
                    .primary()
                    .disabled(!valid || exists)
                    .clicked();
                if valid && !exists && (submit || click) {
                    selected = Some(alias.to_owned());
                }
            });
        if !self.address.trim().is_empty() && !helmr_client::valid_host(self.address.trim()) {
            ui.text("请输入 SSH 别名或 user@host，端口请在 SSH 配置中指定")
                .w_fill()
                .type_style(d::CAPTION)
                .text_color(t.danger);
        } else if self.read_error {
            ui.text("无法读取 ~/.ssh/config，可手动输入主机")
                .type_style(d::CAPTION)
                .muted();
        } else {
            ui.text("连接时会自动检测远端服务，缺少时可一键安装")
                .w_fill()
                .type_style(d::CAPTION)
                .muted();
        }
        selected
    }

    pub fn dialogs(&mut self, ui: &mut Ui, m: &mut Model, peers: &Peers) {
        ui.dialog(MANAGE)
            .title("管理主机")
            .children(|ui| self.manage(ui, m, peers));
        if let Some(Some(host)) = ui
            .dialog(ADD)
            .title("添加主机")
            .children(|ui| self.add_form(ui, m))
        {
            m.prefs.settings.hosts.push(host);
            m.prefs.save();
            ui.close_dialog(ADD);
            if ui.window() != settings::window() && !ui.is_dialog_open(MANAGE) {
                ui.open_dialog(MANAGE);
            }
        }
        if ui.with_theme(d::confirmation(ui.theme()), |ui| {
            ui.alert_dialog(REMOVE, format!("移除主机「{}」？", self.removing))
                .description("仅从 Helmr 列表移除并断开连接。SSH 配置和远端任务会保留。")
                .confirm("移除")
                .danger()
                .confirmed()
        }) && self.removing != m.prefs.host
        {
            m.prefs.settings.hosts.retain(|h| h != &self.removing);
            m.prefs.save();
            ui.waker().wake();
        }
    }
}

pub fn setup(ui: &mut Ui, m: &mut Model) {
    let t = ui.theme();
    ui.column()
        .fill()
        .px(space::XL)
        .justify_center()
        .items_center()
        .gap(space::MD)
        .children(|ui| {
            ui.icon(I::Server)
                .size(d::WELCOME_MARK)
                .text_color(t.muted_foreground);
            let Some(request) = m.install_request.as_ref() else {
                ui.text("正在安装并连接")
                    .type_style(d::TITLE)
                    .font_semibold();
                ui.text(&m.prefs.host)
                    .type_style(d::LABEL)
                    .muted()
                    .truncate();
                if ui.button("返回此电脑").ghost().clicked() {
                    m.next_host = Some(String::new());
                }
                return;
            };
            ui.text(if request.incompatible() {
                "安装兼容版本的 helmr-core？"
            } else {
                "在远端安装 helmr-core？"
            })
            .type_style(d::TITLE)
            .font_semibold();
            ui.row()
                .w_fill()
                .justify_center()
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    let limit = (ui.available_width() - 150.).max(80.);
                    ui.column().max_w(limit).children(|ui| {
                        ui.text(&m.prefs.host)
                            .type_style(d::CONTROL)
                            .font_medium()
                            .truncate();
                    });
                    ui.text(request.platform()).type_style(d::LABEL).muted();
                });
            ui.text("将随应用提供的核心复制到远端用户目录并启动")
                .type_style(d::LABEL)
                .muted();
            ui.text(request.directory())
                .type_style(d::CAPTION)
                .muted()
                .selectable();
            ui.row()
                .pt(space::SM)
                .gap(space::SM)
                .justify_center()
                .items_center()
                .children(|ui| {
                    if ui.button("返回此电脑").ghost().clicked() {
                        m.next_host = Some(String::new());
                    }
                    if ui.button("重新检测").outline().clicked() {
                        m.install_request = None;
                        let wake = ui.waker();
                        m.client =
                            crate::client::Client::start(m.prefs.host.clone(), move || wake.wake());
                    }
                    if ui.button("安装并连接").primary().clicked()
                        && let Some(request) = m.install_request.take()
                    {
                        m.installing = true;
                        let wake = ui.waker();
                        m.client = crate::client::Client::install_and_connect(request, move || {
                            wake.wake()
                        });
                    }
                });
        });
}
