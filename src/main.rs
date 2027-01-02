#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod actions;
mod agent;
mod bot;
mod chat;
#[cfg(target_os = "macos")]
mod cli_menu;
#[cfg(not(all(test, feature = "scenes")))]
use helmr_client as client;
#[cfg(all(test, feature = "scenes"))]
#[path = "../scenes/render.rs"]
mod scenes;
#[cfg(all(test, feature = "scenes"))]
use scenes::client;
mod design;
#[cfg(all(debug_assertions, target_os = "macos"))]
mod dev;
mod drafts;
mod editor;
use helmr_protocol::git;
#[cfg(target_os = "macos")]
mod ime;
mod machines;
mod markdown;
mod media;
mod models;
mod motion;
mod notifications;
mod proxy;
mod quick;
mod settings;
mod sidebar;
mod state;
mod updates;
mod welcome;
mod window;
mod workspace;
mod worktree;

use cpui::{App, Appearance, Color, CursorIcon, IconName as I, Response, Theme, Ui};
use design::{self as d, Typography, radius, space};
use helmr_protocol::{Status, Summary};
use state::{Model, Prefs};

fn accents() -> [(&'static str, u32, u32); 6] {
    [
        (tr!("iris"), 0x6252c2, 0xbab1ff),
        (tr!("ocean"), 0x1663b8, 0x86bbff),
        (tr!("pine"), 0x00785d, 0x73d7b4),
        (tr!("amber"), 0x995508, 0xf8bd71),
        (tr!("berry"), 0xb03d62, 0xff9fbc),
        (tr!("graphite"), 0x465065, 0xc6ccd8),
    ]
}
fn theme(dark: bool, accent: usize) -> Theme {
    let base = if dark { Theme::dark() } else { Theme::light() };
    let (_, light, night) = accents()[accent % accents().len()];
    let mut t = base.with_accent(Color::hex(if dark { night } else { light }));
    t.background = Color::hex(if dark { 0x191a1e } else { 0xffffff });
    t.foreground = Color::hex(if dark { 0xf2f2f2 } else { 0x222426 });
    t.muted = Color::hex(if dark { 0x25262b } else { 0xf3f4f5 });
    t.muted_foreground = Color::hex(if dark { 0xa7aaaf } else { 0x72767b });
    t.border = Color::hex(if dark { 0x303136 } else { 0xe5e6e7 });
    t.border_strong = Color::hex(if dark { 0x44454b } else { 0xd8dadd });
    d::apply(&mut t);
    t
}

fn main() -> Result<(), cpui::Error> {
    velopack::VelopackApp::build()
        .set_auto_apply_on_startup(false)
        .run();
    #[cfg(target_os = "macos")]
    let _notification_delegate = notifications::macos::install();
    let prefs = Prefs::load();
    let appearance = match prefs.dark {
        None => Appearance::System,
        Some(true) => Appearance::Dark,
        Some(false) => Appearance::Light,
    };
    let window = window::MainWindow::load(helmr_protocol::home());
    let options = window
        .options()
        .fonts(d::fonts(&prefs.settings.ui_font, &prefs.settings.chat_font))
        .zoom(prefs.settings.zoom.clamp(85, 125) as f32 / 100.)
        .integrated_title_bar(true)
        .themes(
            theme(false, prefs.settings.accent),
            theme(true, prefs.settings.accent),
        )
        .appearance(appearance)
        .locale(prefs.settings.language.locale());
    cpui::run(
        options,
        Desktop {
            window,
            initial: Some(prefs),
            ..Default::default()
        },
    )?;
    #[cfg(all(debug_assertions, target_os = "macos"))]
    dev::finish();
    Ok(())
}

#[derive(Default)]
struct Desktop {
    #[cfg(target_os = "macos")]
    cli_menu: cli_menu::Menu,
    window: window::MainWindow,
    initial: Option<Prefs>,
    inactive: std::collections::HashMap<String, Model>,
    model: Option<Model>,
    welcome: welcome::Guide,
    chat: chat::Chat,
    nav: sidebar::Navigation,
    settings: settings::Panel,
    notifications: notifications::Center,
}

fn group(s: &Summary, p: &Prefs) -> usize {
    match s.status {
        Status::Closed => 5,
        Status::Failed if s.open_elsewhere => 0,
        Status::Failed => 2,
        Status::Blocked => 0,
        Status::Working => 1,
        Status::Idle
            if s.last_completed_seq.unwrap_or(0) > p.read.get(&s.id).copied().unwrap_or(0) =>
        {
            3
        }
        _ => 4,
    }
}

fn icon(ui: &mut Ui, i: I, label: &str) -> bool {
    icon_button(ui, i, label).clicked()
}

fn icon_button(ui: &mut Ui, i: I, label: &str) -> Response {
    sized_icon_button(ui, i, label, d::ICON, None)
}

fn sized_icon_button(
    ui: &mut Ui,
    i: impl Into<cpui::IconSource>,
    label: &str,
    size: i32,
    hint: Option<&str>,
) -> Response {
    let mut theme = d::icon_button_theme(ui.theme(), size);
    theme.control_height = theme.control_height_sm;
    ui.with_theme(theme, |ui| {
        ui.button(label)
            .icon(i)
            .icon_only()
            .ghost()
            .tooltip(hint.unwrap_or(label))
            .response()
    })
}
fn click(ui: &mut Ui, r: &Response) -> bool {
    if r.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    r.clicked()
}
fn provider_name(id: &str) -> &str {
    match id {
        "codex" => "Codex",
        "claude" | "claude-code" => "Claude Code",
        "antigravity" => "Antigravity",
        "pi" => "Pi",
        "grok" => "Grok",
        "fake" => "Fake",
        "" => tr!("choose-agent"),
        other => other,
    }
}
fn session_title(s: &Summary) -> &str {
    let title = s
        .title
        .as_deref()
        .unwrap_or("")
        .trim()
        .trim_start_matches('#')
        .trim();
    if title.is_empty() && s.chat {
        tr!("new-personal-chat")
    } else if title.is_empty() {
        tr!("untitled-chat")
    } else {
        title
    }
}

fn folder(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|p| p.to_str())
        .unwrap_or(path)
}

fn compact_path(path: &str) -> String {
    if let Some(home) = std::env::home_dir()
        && let Ok(suffix) = std::path::Path::new(path).strip_prefix(home)
    {
        return format!("~/{}", suffix.display());
    }
    path.to_owned()
}

fn brand(ui: &mut Ui, size: i32) {
    ui.canvas(size, size).paint(|p| {
        let scale = p.size().0 / 100.;
        for (index, row) in include_str!("../assets/mark.txt").lines().enumerate() {
            let mut path = cpui::Path::new();
            let mut points = row
                .split_whitespace()
                .map(|n| n.parse::<f32>().unwrap() * scale);
            path.move_to(points.next().unwrap(), points.next().unwrap());
            while let (Some(x), Some(y)) = (points.next(), points.next()) {
                path.line_to(x, y);
            }
            path.close();
            p.fill_path(
                &path,
                cpui::FillRule::NonZero,
                if index == 0 {
                    p.theme().foreground
                } else {
                    Color::hex(if p.theme().is_dark() {
                        accents()[0].2
                    } else {
                        accents()[0].1
                    })
                },
            );
        }
    });
}

fn chat_panel(
    ui: &mut Ui,
    m: &mut Model,
    nav: &mut sidebar::Navigation,
    chat: &mut chat::Chat,
    modal: bool,
    collapsed: bool,
) {
    let t = ui.theme();
    ui.column()
        .fill()
        .pr(space::SM)
        .pl(if collapsed { space::SM } else { 0 })
        .pb(space::SM)
        .children(|ui| {
            let bar = ui.title_bar_insets();
            let first_tab_active = ui
                .row()
                .w_fill()
                .h(d::TITLE_BAR)
                .drag_window()
                .items_center()
                .when(collapsed, |row| row.pl(bar.left).gap(space::MD))
                .children(|ui| {
                    if collapsed {
                        nav.sidebar_controls(ui, m);
                    }
                    sidebar::tabs(ui, m, &mut nav.close_agent)
                });
            if m.work.visible && !m.installing && m.install_request.is_none() {
                bot::work::page(ui, m);
                return;
            }
            motion::page(
                ui,
                ("chat", &m.prefs.host, &m.prefs.folder, m.compose_key()),
            )
            .fill()
            .bg(t.background)
            .rounded(radius::PANEL)
            .rounded_tl(if first_tab_active && !collapsed {
                0
            } else {
                radius::PANEL
            })
            .children(|ui| {
                if m.install_request.is_some() || m.installing {
                    machines::setup(ui, m);
                } else if m.prefs.settings.view == workspace::View::Bots
                    && m.prefs.settings.show_bots
                    && m.online
                    && m.bots_enabled
                    && m.bots.is_empty()
                    && !m.work.welcome_closed
                {
                    bot::templates::welcome(ui, m);
                } else if (!m.prefs.can_compose()
                    || (!m.online && !m.prefs.host.is_empty() && m.prefs.in_chat))
                    && m.prefs.selected.is_empty()
                {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(space::LG)
                        .children(|ui| {
                            brand(ui, d::WELCOME_MARK);
                            let remote = !m.prefs.host.is_empty();
                            if remote && !m.online {
                                ui.text(if m.connection_error.is_none() {
                                    tr!("remote-connecting")
                                } else {
                                    tr!("remote-connect-failed")
                                })
                                .type_style(d::DISPLAY)
                                .font_semibold();
                                if let Some(error) = &m.connection_error {
                                    ui.text(error).type_style(d::CAPTION).muted();
                                    if ui.button(tr!("reconnect")).outline().clicked() {
                                        m.next_host = Some(m.prefs.host.clone());
                                    }
                                }
                                if ui.button(tr!("back-to-this-computer")).ghost().clicked() {
                                    m.next_host = Some(String::new());
                                }
                            } else {
                                if m.prefs.settings.view == workspace::View::Spaces {
                                    ui.text(tr!("add-a-project"))
                                        .type_style(d::DISPLAY)
                                        .font_semibold();
                                    if ui
                                        .button(if remote {
                                            tr!("remote-path-prompt")
                                        } else {
                                            tr!("select-project-folder")
                                        })
                                        .icon(I::FolderPlus)
                                        .primary()
                                        .clicked()
                                    {
                                        nav.add_project(ui, m);
                                    }
                                }
                                if ui.button(tr!("start-personal-chat")).ghost().clicked() {
                                    nav.select_view(m, workspace::View::Chats);
                                    m.open_chats();
                                }
                            }
                        });
                } else {
                    m.work_return(ui);
                    chat.show(ui, m, modal, &mut nav.git);
                }
            });
        });
}

fn connect(ui: &mut Ui, prefs: Prefs) -> Model {
    let wake = ui.waker();
    Model::new(
        client::Client::start(prefs.host.clone(), move || {
            wake.wake();
        }),
        prefs,
    )
}

impl App for Desktop {
    fn close_requested(&mut self, window: cpui::Window) -> bool {
        if window == cpui::Window::MAIN {
            self.window.save();
        }
        #[cfg(not(target_os = "linux"))]
        self.chat.media.close_player(window);
        true
    }

    fn ui(&mut self, ui: &mut Ui) {
        #[cfg(target_os = "macos")]
        ime::install();
        if ui.window() == cpui::Window::MAIN {
            self.window.track(ui);
        }
        #[cfg(not(target_os = "linux"))]
        if self.chat.media.player_window(ui) {
            return;
        }
        #[cfg(target_os = "linux")]
        self.chat.media.poll_player(ui);
        // All windows share the font cache. Repaint even text whose bounds stayed the same.
        let revision = ui.font_system().revision();
        let (width, height) = ui.window_size();
        ui.custom_area(0, width, height)
            .absolute()
            .pointer_events_none()
            .revision(revision);
        ui.set_toast_position(cpui::ToastPosition::TopCenter);
        if self.model.is_none() {
            let prefs = self.initial.take().unwrap();
            self.model = Some(connect(ui, prefs));
        }
        let m = self.model.as_mut().unwrap();
        motion::sync(ui, &m.prefs.settings);
        #[cfg(target_os = "macos")]
        self.cli_menu.sync(m.prefs.settings.language);
        m.poll();
        self.settings.updates.tick(ui, m, &self.inactive);
        if ui.window() == settings::window() {
            self.notifications.dispatch(ui, m, false);
            self.settings.show(
                ui,
                m,
                &mut self.nav,
                &self.inactive,
                &mut self.notifications,
            );
            if let Some(local) = self.inactive.get_mut("")
                && local.prefs.sync_settings(&m.prefs)
            {
                local.prefs.save();
                local.flush_workspace();
            }
            m.flush_workspace();
            return;
        }
        if (!m.online || !m.pending.contains(""))
            && let Some(host) = m.next_host.take()
            && (host.is_empty() || helmr_client::valid_host(&host))
        {
            if host != m.prefs.host {
                let mut other = self
                    .inactive
                    .remove(&host)
                    .unwrap_or_else(|| connect(ui, Prefs::load_host(&host)));
                other.prefs.sync_settings(&m.prefs);
                let previous = std::mem::replace(m, other);
                self.inactive.insert(previous.prefs.host.clone(), previous);
                self.nav = Default::default();
                self.chat = Default::default();
            }
            if !m.online && m.connection_error.take().is_some() {
                m.error.clear();
                let wake = ui.waker();
                m.client = client::Client::start(host, move || wake.wake());
            }
        }
        self.inactive
            .retain(|host, _| host.is_empty() || m.prefs.settings.hosts.contains(host));
        for idle in self.inactive.values_mut() {
            if idle.prefs.sync_settings(&m.prefs) && idle.prefs.host.is_empty() {
                idle.prefs.save();
            }
            idle.poll();
            // A permission change can be acknowledged after switching hosts.
            if idle.prefs.settings.chat != m.prefs.settings.chat {
                m.prefs.settings.chat.clone_from(&idle.prefs.settings.chat);
                m.prefs.save();
            }
            if idle.prefs.host.is_empty() {
                m.prefs
                    .settings
                    .hosts
                    .clone_from(&idle.prefs.settings.hosts);
            }
            self.notifications.dispatch(ui, idle, false);
        }
        self.notifications.dispatch(ui, m, true);
        self.nav.git.update(ui, m);
        let modal = self.workspace(ui);
        let m = self.model.as_mut().unwrap();
        m.flush_workspace();
        if let Some(local) = self.inactive.get_mut("")
            && local.prefs.sync_settings(&m.prefs)
        {
            local.prefs.save();
            local.flush_workspace();
        }
        #[cfg(all(debug_assertions, target_os = "macos"))]
        dev::reload(
            ui,
            modal,
            std::iter::once(&*m).chain(self.inactive.values()),
        );
        #[cfg(not(all(debug_assertions, target_os = "macos")))]
        let _ = modal;
    }
}

impl Desktop {
    fn workspace(&mut self, ui: &mut Ui) -> bool {
        let m = self.model.as_mut().unwrap();
        if m.prefs.host.is_empty()
            && let Some(step) = m.prefs.onboarding
        {
            self.welcome.show(ui, m, &mut self.nav, step);
            return true;
        }
        let t = ui.theme();
        let preferences = ui.is_window_open(settings::window());
        let modal = preferences
            || [
                quick::DIALOG,
                updates::DIALOG,
                chat::resume::DIALOG,
                "rename-chat",
                "discard-draft",
                sidebar::close::DIALOG,
                media::VIEWER,
                "project",
                "space",
                "space-manager",
                machines::MANAGE,
                machines::ADD,
                machines::REMOVE,
                "enable-bots",
                "remove",
                worktree::DIALOG,
                bot::DIALOG,
                bot::work::CONFIRM,
            ]
            .iter()
            .any(|k| ui.is_dialog_open(*k));
        if !modal && ui.input().preedit.is_empty() {
            if actions::pressed(ui, m, 1) || actions::pressed(ui, m, 9) {
                self.nav.quick.open(ui);
            }
            if actions::pressed(ui, m, 0) {
                m.new_sidebar_chat();
            }
            if actions::pressed(ui, m, 2) {
                m.prefs.collapsed = !m.prefs.collapsed;
                m.prefs.save();
            }
            if actions::pressed(ui, m, 3) {
                self.nav.cycle_view(m);
            }
            for (i, action) in [
                (4, actions::Project::Copy),
                (5, actions::Project::Folder),
                (6, actions::Project::Editor),
            ] {
                if actions::pressed(ui, m, i) {
                    action.run(ui, &m.prefs.folder, &m.prefs);
                }
            }
            if actions::pressed(ui, m, 7) {
                self.nav.git.open(ui, m);
            }
            if actions::pressed(ui, m, 8) && m.bots_enabled && m.prefs.settings.show_bots {
                self.nav.select_view(m, workspace::View::Bots);
            }
        }

        let chrome = Color::hex(if t.is_dark() { 0x101115 } else { 0xf5f5f7 });
        let collapsed = m.prefs.collapsed;
        ui.row().fill().gap(0).bg(chrome).children(|ui| {
            if !collapsed {
                let width = (ui.window_size().0 as i32 - d::CHAT_MIN)
                    .clamp(d::SIDEBAR_MIN, d::SIDEBAR_WIDTH);
                self.nav
                    .show(ui, m, width as f32, &mut self.settings, &mut self.inactive);
            }
            ui.key("workspace", |ui| {
                chat_panel(ui, m, &mut self.nav, &mut self.chat, modal, collapsed)
            });
        });
        if preferences {
            self.settings.backdrop(ui);
        }
        if self
            .nav
            .quick
            .dialog(ui, m, &mut self.inactive, &mut self.nav.git)
        {
            self.nav.reveal_selection();
        }
        if m.history_dialog(ui) {
            self.nav.reveal_selection();
        }
        self.nav.dialogs(ui, m);
        self.nav.close_agent.dialog(ui, m, &mut self.inactive);
        self.nav.machines.dialogs(ui, m, &self.inactive);
        self.nav.git.dialog(ui, m);
        self.chat.bots.dialog(ui, m);
        self.chat.media.viewer(ui);
        ui.dialog("discard-draft")
            .title(tr!("discard-unsent-draft"))
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button(tr!("keep")).ghost().clicked() {
                            ui.close_dialog("discard-draft");
                        }
                        if d::confirm_removal(ui, tr!("discard-draft"), false) {
                            m.discard_draft();
                            ui.close_dialog("discard-draft");
                        }
                    });
            });
        if !preferences {
            self.settings
                .updates
                .restart_dialog(ui, &m.prefs.settings.proxy, modal);
        }
        modal
    }
}
