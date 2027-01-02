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

pub(crate) fn status_dot(ui: &mut Ui, model: Option<&Model>) {
    let status = Status::of(model);
    let (_, dot) = ui.row().children_with_response(|ui| status.dot(ui));
    ui.tooltip(&dot, status.label());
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
            Self::Saved => tr!("disconnected"),
            Self::Connecting => tr!("connecting"),
            Self::NeedsInstall => tr!("install-required"),
            Self::Installing => tr!("installing"),
            Self::Connected => tr!("connected"),
            Self::Disconnected => tr!("connection-failed"),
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
        let collapsed = m.prefs.collapsed || m.prefs.settings.activity_bar;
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
                        .aria_label(tr!("switch-host-host", host = name(host)))
                        .aria_description(state.label())
                        .response()
                });
                if collapsed {
                    d::overlay_icon(ui, glyph(host), d::ICON, ink);
                } else {
                    crate::sidebar::Selector::Host(glyph(host)).label(ui, name(host));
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
                            tr!("current-host-status", status = status.label())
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
                                d::overlay_icon(ui, I::Check, d::STATUS_ICON, accent);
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
            if ui.menu_item(tr!("add-host")).icon(I::Plus).clicked() {
                self.open_add(ui);
            }
            if ui
                .menu_item(tr!("manage-hosts"))
                .icon(I::Settings)
                .clicked()
            {
                ui.open_dialog(MANAGE);
            }
        });
    }

    pub fn manage(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        peers: &Peers,
        search: &mut settings::Search,
    ) {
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
                            search.mark(ui, &[name(h), &detail]);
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
                                ui.text(tr!("current-host")).type_style(d::CAPTION).muted();
                            } else {
                                let action = match status {
                                    Status::Saved => tr!("connect"),
                                    Status::NeedsInstall => tr!("review-installation"),
                                    Status::Disconnected => tr!("reconnect"),
                                    _ => tr!("switch"),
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
                                && d::remove_icon(ui, I::Trash, tr!("remove-host"))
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
                search.mark(ui, &[tr!("add-host")]);
                if ui
                    .button(tr!("add-host"))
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
                ui.text(tr!("from-ssh-config")).type_style(d::LABEL).muted();
                ui.spacer();
                ui.text(tr!("ssh-alias-count", count = self.aliases.len()))
                    .type_style(d::CAPTION)
                    .muted();
            });
            let height = d::NAV_ROW * self.aliases.len().min(4) as i32;
            d::panel_scroll(ui).h(height).children(|ui| {
                ui.column().w_fill().gap(0).children(|ui| {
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
                                        ui.text(tr!("added")).type_style(d::CAPTION).muted();
                                    } else if ui
                                        .button(tr!("bot-add"))
                                        .small()
                                        .outline()
                                        .aria_label(tr!("add-h", h = h))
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
                    .aria_label(tr!("ssh-host"))
                    .placeholder(tr!("ssh-alias-or-user-host"))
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
                    .button(if exists { tr!("added") } else { tr!("bot-add") })
                    .primary()
                    .disabled(!valid || exists)
                    .clicked();
                if valid && !exists && (submit || click) {
                    selected = Some(alias.to_owned());
                }
            });
        if !self.address.trim().is_empty() && !helmr_client::valid_host(self.address.trim()) {
            ui.text(tr!("enter-an-ssh-alias-or-user"))
                .w_fill()
                .type_style(d::CAPTION)
                .text_color(t.danger);
        } else if self.read_error {
            ui.text(tr!("ssh-config-unreadable"))
                .type_style(d::CAPTION)
                .muted();
        } else {
            ui.text(tr!("remote-core-hint"))
                .w_fill()
                .type_style(d::CAPTION)
                .muted();
        }
        selected
    }

    pub fn dialogs(&mut self, ui: &mut Ui, m: &mut Model, peers: &Peers) {
        ui.dialog(MANAGE)
            .title(tr!("manage-hosts"))
            .children(|ui| self.manage(ui, m, peers, &mut settings::Search::default()));
        if let Some(Some(host)) = ui
            .dialog(ADD)
            .title(tr!("add-host"))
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
            ui.alert_dialog(REMOVE, tr!("remove-host-confirm", host = &self.removing))
                .description(tr!("remove-host-description"))
                .confirm(tr!("remove"))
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
                ui.text(tr!("installing-and-connecting"))
                    .type_style(d::TITLE)
                    .font_semibold();
                ui.text(&m.prefs.host)
                    .type_style(d::LABEL)
                    .muted()
                    .truncate();
                if ui.button(tr!("back-to-this-computer")).ghost().clicked() {
                    m.next_host = Some(String::new());
                }
                return;
            };
            ui.text(if request.incompatible() {
                tr!("install-compatible-core")
            } else {
                tr!("install-remote-core")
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
            ui.text(tr!("install-core-description"))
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
                    if ui.button(tr!("back-to-this-computer")).ghost().clicked() {
                        m.next_host = Some(String::new());
                    }
                    if ui.button(tr!("check-again")).outline().clicked() {
                        m.install_request = None;
                        let wake = ui.waker();
                        m.client =
                            crate::client::Client::start(m.prefs.host.clone(), move || wake.wake());
                    }
                    if ui.button(tr!("install-and-connect")).primary().clicked()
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
