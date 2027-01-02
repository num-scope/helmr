use crate::design::{self as d, Typography, radius, space};
use crate::{I, Model, icon, sidebar::Navigation};
use cpui::{Appearance, Color, Key, KeyCode, Options, Place, Shortcut, Theme, Ui, Window};
pub(crate) mod agents;
mod fonts;
mod network;
mod search;
mod sidebar;
pub(crate) use search::Search;

#[derive(Default, PartialEq, Eq, Hash, Clone, Copy)]
enum Section {
    #[default]
    General,
    Appearance,
    Keys,
    Alerts,
    Network,
    Updates,
    Agents,
    Machines,
    Bots,
}

impl Section {
    const ALL: [Self; 9] = [
        Self::General,
        Self::Appearance,
        Self::Keys,
        Self::Alerts,
        Self::Agents,
        Self::Bots,
        Self::Machines,
        Self::Network,
        Self::Updates,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::General => tr!("general"),
            Self::Appearance => tr!("appearance"),
            Self::Keys => tr!("shortcuts"),
            Self::Alerts => tr!("notifications"),
            Self::Network => tr!("network"),
            Self::Updates => tr!("updates"),
            Self::Agents => tr!("agent-settings"),
            Self::Machines => tr!("hosts"),
            Self::Bots => crate::workspace::View::Bots.name(),
        }
    }

    fn matches(self, query: &str) -> bool {
        if query.is_empty() || self.name().to_lowercase().contains(query) {
            return true;
        }
        let terms = match self {
            Self::General => {
                tr!("general-search-terms")
            }
            Self::Updates => {
                tr!("updates-search-terms")
            }
            Self::Appearance => return search::appearance_target(query).is_some(),
            Self::Keys => {
                tr!("shortcuts-search-terms")
            }
            Self::Alerts => {
                tr!("notifications-search-terms")
            }
            Self::Machines => tr!("hosts-search-terms"),
            Self::Network => tr!("network-search-terms"),
            Self::Agents => tr!("agent-search-terms"),
            Self::Bots => tr!("bots-search-terms"),
        };
        terms.contains(query)
    }
}

pub fn window() -> Window {
    Window::named("settings")
}

#[derive(Default)]
pub struct Panel {
    agent_host: Option<String>,
    fonts: fonts::Picker,
    network: Option<network::Form>,
    pub(crate) updates: crate::updates::Updates,
    section: Section,
    query: String,
    recording: Option<usize>,
    conflict: String,
    dismiss: bool,
}

fn settings_theme(mut t: Theme) -> Theme {
    let dark = t.is_dark();
    t.surface = if dark { t.muted } else { t.background };
    t.muted = t.surface.mix(t.foreground, if dark { 0.08 } else { 0.055 });
    t.muted_foreground = t
        .muted_foreground
        .mix(t.foreground, if dark { 0.04 } else { 0.16 });
    t.border = t
        .surface
        .mix(t.foreground, if dark { 0.095 } else { 0.115 });
    t.border_strong = t.surface.mix(t.foreground, if dark { 0.20 } else { 0.18 });
    t
}

pub(crate) fn block(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let t = ui.theme();
    ui.column()
        .w_fill()
        .mt(space::SM)
        .px(space::LG)
        .py(space::XS)
        .rounded(radius::PANEL)
        .bg(t.surface)
        .border(1, t.border)
        .gap(0)
        .children(body);
}

impl Search {
    fn row(&mut self, ui: &mut Ui, title: &str, control: impl FnOnce(&mut Ui)) {
        ui.row()
            .w_fill()
            .h(d::SETTINGS_ROW)
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                self.mark(ui, &[title]);
                ui.text(title).w_fill().type_style(d::CONTROL);
                control(ui);
            });
    }

    pub(crate) fn detail_row(
        &mut self,
        ui: &mut Ui,
        title: &str,
        detail: &str,
        controls: impl FnOnce(&mut Ui),
    ) {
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
                self.mark(ui, &[title, detail]);
                ui.column().w_fill().gap(space::XS).children(|ui| {
                    ui.text(title).type_style(d::CONTROL);
                    if !detail.is_empty() {
                        ui.text(detail).w_fill().type_style(d::LABEL).muted();
                    }
                });
                controls(ui);
            });
    }

    pub(crate) fn heading(&mut self, ui: &mut Ui, title: &str) {
        ui.row().w_fill().mt(space::XL).children(|ui| {
            self.mark(ui, &[title]);
            ui.text(title).font_semibold().type_style(d::CONTROL);
        });
    }
}

fn switch(ui: &mut Ui, on: &mut bool, label: &str) {
    let mut t = ui.theme();
    if t.is_dark() {
        // Deepen the track so the white thumb stays distinct for every accent.
        let (light, _) = accent_pair(t);
        t.accent = t.accent.mix(light, 0.56);
        t.accent_hover = t.accent.mix(t.foreground, 0.08);
    }
    t.accent_foreground = t.switch_thumb_off;
    t.border_strong = t.surface.mix(t.foreground, 0.27);
    ui.with_theme(t, |ui| {
        ui.switch(on, "").aria_label(label);
    });
}

impl Panel {
    pub fn sidebar_buttons(&mut self, ui: &mut Ui, proxy: &crate::proxy::Settings) {
        ui.key("desktop-update", |ui| {
            self.updates.sidebar_button(ui, proxy)
        });
        if !icon(ui, I::Gear, tr!("settings")) {
            return;
        }
        self.recording = None;
        self.conflict.clear();
        self.query.clear();
        self.dismiss = false;
        self.agent_host = None;
        self.network = None;
        let options = Options::new(tr!("settings"))
            .size(858, 580)
            .min_size(680, 448)
            .parent(Window::MAIN)
            .centered()
            .integrated_title_bar(true);
        ui.open_window(window(), options);
    }

    pub fn backdrop(&mut self, ui: &mut Ui) {
        // Consume the first click back in Chat so it cannot activate a control underneath.
        let (width, height) = ui.window_size();
        let (_, backdrop) = ui
            .overlay(Place::Center)
            .size(width, height)
            .children_with_response(|_| {});
        if backdrop.clicked() || ui.key_pressed(Key::Escape) {
            self.dismiss = true;
            ui.waker().wake();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        nav: &mut Navigation,
        peers: &crate::machines::Peers,
        notifications: &mut crate::notifications::Center,
    ) {
        let editing = [crate::machines::ADD, crate::machines::REMOVE]
            .into_iter()
            .any(|key| ui.is_dialog_open(key));
        let restarting = ui.is_dialog_open(crate::updates::DIALOG);
        if !editing && !restarting && ui.input().preedit.is_empty() {
            if ui.shortcut_pressed(Shortcut::command('w')) {
                self.dismiss = true;
            } else if ui.key_pressed(Key::Escape) {
                ui.take_key(Key::Escape);
                if self.recording.take().is_some() {
                    self.conflict.clear();
                } else if !self.query.is_empty() {
                    self.query.clear();
                } else {
                    self.dismiss = true;
                }
            }
        }
        if self.dismiss {
            self.network = None;
            ui.close_window();
            return;
        }

        let before = m.prefs.settings.clone();
        let previous_dark = m.prefs.dark;
        let t = settings_theme(ui.theme());
        let focus_search = !editing
            && !restarting
            && self.recording.is_none()
            && ui.shortcut_pressed(Shortcut::command('f'));
        ui.with_theme(t, |ui| {
            let backdrop = if t.is_dark() {
                t.background
            } else {
                t.background.mix(t.muted, 0.5)
            };
            ui.row().fill().bg(backdrop).children(|ui| {
                let found = self.sidebar(ui, t, focus_search);
                ui.vertical_separator();
                self.content(ui, m, nav, peers, notifications, found);
            });
            nav.machines.dialogs(ui, m, peers);
            self.updates
                .restart_dialog(ui, &m.prefs.settings.proxy, editing);
        });
        if before.accent != m.prefs.settings.accent
            || before.reduce_motion != m.prefs.settings.reduce_motion
        {
            crate::motion::sync(ui, &m.prefs.settings);
        }
        if before.language != m.prefs.settings.language {
            m.prefs.settings.language.apply(ui);
            self.query.clear();
            ui.set_title(tr!("settings"));
        }
        if before != m.prefs.settings || previous_dark != m.prefs.dark {
            m.prefs.save();
            ui.waker().wake();
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, mut t: Theme, focus_search: bool) -> bool {
        let dark = t.is_dark();
        let width = (ui.window_size().0 * 0.30).min(d::SETTINGS_SIDEBAR as f32);
        t.row_height = d::SMALL_CONTROL as f32;
        t.font_size = d::CONTROL.size as f32;
        t.radius_sm = radius::ROW as f32;
        let pane = if dark {
            t.background.mix(t.surface, 0.45)
        } else {
            t.muted
        };
        let mut selected = t;
        selected.muted = pane.mix(t.accent, if dark { 0.19 } else { 0.13 });
        selected.foreground = t.foreground.mix(t.accent, if dark { 0.45 } else { 0.60 });
        t.muted = pane.mix(t.foreground, 0.11);
        t.foreground = t.foreground.mix(pane, 0.12);
        ui.column()
            .w(width)
            .h_fill()
            .bg(pane)
            .px(d::SETTINGS_INSET)
            .children(|ui| {
                let bar = ui.title_bar_insets();
                let search_margin = if bar.left > 0. {
                    ui.row()
                        .w_fill()
                        .h(bar.height.max(d::SETTINGS_HEADER as f32))
                        .drag_window()
                        .children(|_| {});
                    0
                } else {
                    (d::SETTINGS_HEADER - d::SMALL_CONTROL) / 2
                };
                let mut field = t;
                field.spacing = (space::XS + space::XXS) as f32;
                field.control_height = d::SMALL_CONTROL as f32;
                if dark {
                    field.surface = pane.mix(t.foreground, 0.08);
                }
                let search = ui.with_theme(field, |ui| {
                    ui.text_input(&mut self.query)
                        .icon(I::Search)
                        .placeholder(tr!("search-settings"))
                        .aria_label(tr!("search-settings"))
                        .clearable()
                        .my(search_margin)
                        .w_fill()
                        .response()
                });
                if focus_search {
                    ui.focus(&search);
                }
                let query = self.query.trim().to_lowercase();
                let results = Section::ALL.into_iter().filter(|s| s.matches(&query));
                let Some(first) = results.clone().next() else {
                    return false;
                };
                if search.changed()
                    && !query.is_empty()
                    && let Some(named) = results
                        .clone()
                        .find(|s| s.name().to_lowercase().contains(&query))
                {
                    self.section = named;
                } else if !results.clone().any(|s| s == self.section) {
                    self.section = first;
                }
                ui.with_theme(t, |ui| {
                    ui.scroll().fill().children(|ui| {
                        ui.column()
                            .w_fill()
                            .pt(d::SETTINGS_INSET)
                            .gap(space::XXS)
                            .children(|ui| {
                                for section in results {
                                    let icon: cpui::IconSource = match section {
                                        Section::General => I::Settings.into(),
                                        Section::Appearance => I::Sun.into(),
                                        Section::Keys => I::Keyboard.into(),
                                        Section::Alerts => I::Bell.into(),
                                        Section::Network => I::Globe.into(),
                                        Section::Updates => I::Refresh.into(),
                                        Section::Agents => I::Cpu.into(),
                                        Section::Bots => {
                                            let color = if section == self.section {
                                                selected.foreground
                                            } else {
                                                t.muted_foreground
                                            };
                                            cpui::IconSource::Bitmap(
                                                d::Glyph::Bot.tinted(ui, color),
                                            )
                                        }
                                        Section::Machines => I::Server.into(),
                                    };
                                    ui.key(section, |ui| {
                                        let theme =
                                            if section == self.section { selected } else { t };
                                        ui.with_theme(theme, |ui| {
                                            ui.sidebar_item(
                                                &mut self.section,
                                                section,
                                                section.name(),
                                            )
                                            .icon(icon);
                                        });
                                    });
                                }
                            });
                    });
                });
                true
            })
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        nav: &mut Navigation,
        peers: &crate::machines::Peers,
        notifications: &mut crate::notifications::Center,
        found: bool,
    ) {
        let t = ui.theme();
        ui.column().fill().children(|ui| {
            ui.row()
                .w_fill()
                .h(d::SETTINGS_HEADER)
                .drag_window()
                .items_center()
                .px(space::XL)
                .gap(space::XS)
                .children(|ui| {
                    ui.text(tr!("settings")).type_style(d::CONTROL).muted();
                    ui.icon(I::ChevronRight)
                        .size(d::STATUS_ICON)
                        .text_color(t.muted_foreground);
                    ui.text(if found {
                        self.section.name()
                    } else {
                        tr!("search-results")
                    })
                    .type_style(d::CONTROL);
                });
            if !found {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        ui.text(tr!("no-matching-settings"))
                            .type_style(d::CONTROL)
                            .muted();
                    });
                return;
            }
            if self.section != Section::Keys {
                self.recording = None;
                self.conflict.clear();
            }
            if self.section != Section::Agents {
                self.agent_host = None;
            }
            if self.section != Section::Network {
                self.network = None;
            }
            let mut search = Search::new(ui, self.section, &self.query);
            ui.key(self.section, |ui| {
                ui.scroll().fill().children(|ui| {
                    crate::motion::page(ui, "section")
                        .w_fill()
                        .px(space::XL)
                        .pt(space::MD)
                        .pb(space::XL)
                        .gap(0)
                        .children(|ui| {
                            let title = match self.section {
                                Section::General => Some(tr!("interface-language")),
                                Section::Keys | Section::Machines | Section::Agents => None,
                                Section::Appearance => Some(tr!("theme-and-colors")),
                                Section::Alerts => Some(tr!("system-notifications")),
                                Section::Network => Some(tr!("network-proxy")),
                                Section::Updates => Some(tr!("update-mode")),
                                Section::Bots => Some(if m.prefs.host.is_empty() {
                                    tr!("this-computer")
                                } else {
                                    &m.prefs.host
                                }),
                            };
                            if let Some(title) = title {
                                ui.text(title).font_semibold().type_style(d::CONTROL);
                            }
                            match self.section {
                                Section::General => general(ui, m, &mut search),
                                Section::Network => {
                                    let proxy = &mut m.prefs.settings.proxy;
                                    self.network
                                        .get_or_insert_with(|| network::Form::new(proxy))
                                        .show(ui, proxy, &mut search);
                                }
                                Section::Updates => {
                                    let local = if m.prefs.host.is_empty() {
                                        Some(&*m)
                                    } else {
                                        peers.get("")
                                    };
                                    let version = local.and_then(|m| m.client.server_version());
                                    self.updates.show(
                                        ui,
                                        version.as_deref(),
                                        &m.prefs.settings.proxy,
                                        &mut search,
                                    );
                                }
                                Section::Appearance => {
                                    appearance(ui, m, &mut self.fonts, &mut search)
                                }
                                Section::Keys => self.shortcuts(ui, m, &mut search),
                                Section::Alerts => alerts(ui, m, notifications, &mut search),
                                Section::Machines => nav.machines.manage(ui, m, peers, &mut search),
                                Section::Agents => {
                                    let entering = self.agent_host.as_ref() != Some(&m.prefs.host);
                                    if entering {
                                        self.agent_host = Some(m.prefs.host.clone());
                                    }
                                    agents::show(ui, m, entering, &mut search);
                                }
                                Section::Bots => bots(ui, m, &mut search),
                            }
                        });
                });
            });
        });
    }
}

fn bots(ui: &mut Ui, m: &mut Model, search: &mut Search) {
    search.detail_row(
        ui,
        tr!("enable-host-bots"),
        tr!("disable-bots-hint"),
        |ui| {
            let mut enabled = m.bots_enabled;
            if m.online && !m.saving_bot {
                switch(ui, &mut enabled, tr!("enable-bots"));
                if enabled != m.bots_enabled {
                    m.bot_error.clear();
                    m.saving_bot = m.submit(helmr_protocol::Command::BotEnable { enabled });
                }
            } else {
                ui.text(if m.online {
                    tr!("bot-saving")
                } else {
                    tr!("disconnected")
                })
                .muted();
            }
        },
    );
    if !m.bot_error.is_empty() {
        hint(ui, &m.bot_error);
    }
    if m.bots_enabled {
        search.row(ui, tr!("show-bots-hint"), |ui| {
            switch(ui, &mut m.prefs.settings.show_bots, tr!("show-bots"));
        });
    }
}

pub(crate) fn language_picker(ui: &mut Ui, language: &mut crate::i18n::Language) {
    use crate::i18n::Language;
    ui.select(
        language,
        &[
            (Language::System, tr!("system-default")),
            (Language::Chinese, "简体中文"),
            (Language::English, "English"),
        ],
    )
    .w(170)
    .aria_label(tr!("language"));
}

pub(crate) fn segmented_theme(mut t: Theme) -> Theme {
    if t.is_dark() {
        t.muted = t.background;
        t.surface = t.border_strong;
    } else {
        t.muted = t.border;
    }
    t
}

fn general(ui: &mut Ui, m: &mut Model, search: &mut Search) {
    block(ui, |ui| {
        search.row(ui, tr!("language"), |ui| {
            language_picker(ui, &mut m.prefs.settings.language);
        });
    });
    search.heading(ui, tr!("chat"));
    block(ui, |ui| {
        ui.with_theme(segmented_theme(ui.theme()), |ui| {
            let detail = if m.prefs.settings.steer_followups {
                tr!("steer-description")
            } else {
                tr!("queue-description")
            };
            search.detail_row(ui, tr!("follow-up-behavior"), detail, |ui| {
                ui.segmented(&mut m.prefs.settings.steer_followups)
                    .small()
                    .children(|g| {
                        g.item(false, tr!("queue"));
                        g.item(true, tr!("steer"));
                    });
            });
        });
    });
    search.heading(ui, tr!("chat-folder"));
    block(ui, |ui| {
        let before = m.prefs.chat_root.clone();
        let remote = !m.prefs.host.is_empty();
        if !remote && let Some([path]) = ui.file_dialog_result("chat-root") {
            m.prefs.chat_root = path.to_string_lossy().into_owned();
        }
        ui.column()
            .w_fill()
            .py(space::SM)
            .gap(space::SM)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if remote {
                            ui.text_input(&mut m.prefs.chat_root)
                                .aria_label(tr!("chat-folder"))
                                .placeholder(tr!("chat-folder-remote"))
                                .w_fill();
                        } else {
                            let path = if m.prefs.chat_root.is_empty() {
                                helmr_protocol::default_chat_root()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            } else {
                                m.prefs.chat_root.clone()
                            };
                            let label = ui
                                .text(&path)
                                .type_style(d::CONTROL)
                                .w_fill()
                                .truncate()
                                .response();
                            ui.tooltip(&label, &path);
                            if ui.button(tr!("browse")).outline().clicked() {
                                ui.show_file_dialog(
                                    "chat-root",
                                    cpui::FileDialog::open_folder()
                                        .title(tr!("chat-folder"))
                                        .directory(path),
                                );
                            }
                        }
                        if ui
                            .button(tr!("chat-folder-default"))
                            .ghost()
                            .disabled(m.prefs.chat_root.is_empty())
                            .clicked()
                        {
                            m.prefs.chat_root.clear();
                        }
                    });
                ui.text(tr!("chat-folder-hint"))
                    .w_fill()
                    .type_style(d::LABEL)
                    .muted();
            });
        if before != m.prefs.chat_root {
            m.prefs.save();
        }
    });
    search.heading(ui, tr!("external-editor"));
    let editor = &mut m.prefs.settings.editor;
    use crate::editor::Kind;
    block(ui, |ui| {
        search.detail_row(ui, tr!("open-with"), tr!("editor-hint"), |ui| {
            ui.select(&mut editor.kind, &Kind::ALL.map(|kind| (kind, kind.name())))
                .w(170)
                .aria_label(tr!("external-editor"));
        });
    });
}

fn accent_pair(t: Theme) -> (Color, Color) {
    let (_, light, dark) = crate::accents()
        .iter()
        .copied()
        .find(|&(_, l, d)| Color::hex(if t.is_dark() { d } else { l }) == t.accent)
        .unwrap_or(crate::accents()[0]);
    (Color::hex(light), Color::hex(dark))
}

// A standard button has a fixed height. Size the focus and hit area to the preview instead.
fn preview_button(ui: &mut Ui, label: &str, description: &str, radius: i32) -> cpui::Response {
    use cpui::{Key, Sizing};
    let hit = ui
        .canvas(Sizing::FILL, Sizing::FILL)
        .rounded(radius)
        .keys(&[Key::Enter, Key::Space])
        .aria_role(cpui::accesskit::Role::Button)
        .aria_label(label)
        .aria_description(description)
        .paint(|_| {});
    if hit.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    hit
}

fn preview_clicked(ui: &Ui, hit: &cpui::Response) -> bool {
    hit.clicked()
        || ui.key_pressed_on(hit, cpui::Key::Enter)
        || ui.key_pressed_on(hit, cpui::Key::Space)
}

fn theme_preview(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    night: Option<bool>,
    height: i32,
    search: &mut Search,
) -> bool {
    let t = ui.theme();
    let dark = night.unwrap_or_else(|| t.is_dark());
    let base = Color::hex(if dark { 0x1c1d21 } else { 0xffffff });
    let pane = Color::hex(if dark { 0x303137 } else { 0xeceef2 });
    let ink = Color::hex(if dark { 0xf2f3f5 } else { 0x34363b });
    let (light, dark_accent) = accent_pair(t);
    let accent = if dark { dark_accent } else { light };
    ui.stack().w_fill().children(|ui| {
        let description = if selected {
            tr!("sidebar-selected")
        } else {
            ""
        };
        let hit = preview_button(ui, label, description, radius::ROW);
        ui.column()
            .w_fill()
            .gap(space::XS)
            .items_center()
            .children(|ui| {
                let focus = crate::motion::state(ui, "selected", selected);
                let hover = crate::motion::state(ui, "hover", hit.hovered());
                ui.column()
                    .w_fill()
                    .h(height)
                    .p(space::XS)
                    .rounded(radius::ROW)
                    .bg(t.accent.alpha(0.08 * focus))
                    .border(
                        1. + focus,
                        t.border_strong
                            .alpha(0.65)
                            .mix(t.accent, focus.max(0.45 * hover)),
                    )
                    .children(|ui| {
                        ui.row()
                            .fill()
                            .rounded(radius::SMALL)
                            .overflow_hidden()
                            .bg(base)
                            .gap(0)
                            .children(|ui| {
                                ui.column()
                                    .w(height / 3)
                                    .h_fill()
                                    .p(space::XS)
                                    .bg(pane)
                                    .gap(space::XS)
                                    .children(|ui| {
                                        ui.row()
                                            .h(space::SM)
                                            .items_center()
                                            .gap(space::XXS)
                                            .children(|ui| {
                                                for _ in 0..3 {
                                                    ui.column()
                                                        .size(space::XS, space::XS)
                                                        .rounded_full()
                                                        .bg(ink.alpha(0.28))
                                                        .children(|_| {});
                                                }
                                            });
                                        for i in 0..6 {
                                            ui.column()
                                                .h(if i == 0 { space::SM } else { space::XS })
                                                .w_fill()
                                                .rounded(2)
                                                .bg(if i == 0 {
                                                    accent.alpha(0.45)
                                                } else {
                                                    ink.alpha(0.13)
                                                })
                                                .children(|_| {});
                                        }
                                    });
                                ui.column()
                                    .fill()
                                    .p(space::SM)
                                    .gap(space::XS)
                                    .children(|ui| {
                                        ui.row().w_fill().justify_end().children(|ui| {
                                            ui.column()
                                                .w(d::SIDEBAR_HEADER)
                                                .h(space::MD)
                                                .rounded(radius::SMALL)
                                                .bg(ink.alpha(0.12))
                                                .children(|_| {});
                                        });
                                        ui.column()
                                            .mt(space::XS)
                                            .w(d::ROW)
                                            .h(space::XS)
                                            .rounded(space::XXS)
                                            .bg(ink.alpha(0.32))
                                            .children(|_| {});
                                        for _ in 0..2 {
                                            ui.column()
                                                .w_fill()
                                                .h(space::XS)
                                                .rounded(2)
                                                .bg(ink.alpha(0.17))
                                                .children(|_| {});
                                        }
                                        ui.spacer();
                                        ui.row()
                                            .h(space::LG)
                                            .w_fill()
                                            .px(space::XXS)
                                            .justify_end()
                                            .items_center()
                                            .rounded(radius::SMALL)
                                            .border(1, ink.alpha(0.18))
                                            .children(|ui| {
                                                ui.column()
                                                    .size(space::XS, space::XS)
                                                    .rounded_full()
                                                    .bg(accent)
                                                    .children(|_| {});
                                            });
                                    });
                            });
                    });
                ui.row()
                    .w_fill()
                    .h(d::SMALL_CONTROL)
                    .justify_center()
                    .items_center()
                    .gap(space::XS)
                    .children(|ui| {
                        if selected {
                            ui.icon(I::Check).size(d::STATUS_ICON).text_color(t.accent);
                        }
                        ui.text(label).type_style(d::LABEL).text_color(if selected {
                            t.accent
                        } else {
                            t.muted_foreground
                        });
                    });
            });
        search.mark(ui, &[label]);
        preview_clicked(ui, &hit)
    })
}

fn appearance(ui: &mut Ui, m: &mut Model, fonts: &mut fonts::Picker, search: &mut Search) {
    let width = (ui.available_width() - (2 * space::MD) as f32) / 3.;
    let height =
        ((width * 10. / 16.).round() as i32).clamp(d::THEME_PREVIEW_MIN, d::THEME_PREVIEW_MAX);
    ui.row()
        .w_fill()
        .mt(space::MD)
        .gap(space::MD)
        .children(|ui| {
            for (mode, label) in [
                (None, tr!("system-default")),
                (Some(false), tr!("light")),
                (Some(true), tr!("dark")),
            ] {
                if theme_preview(ui, label, m.prefs.dark == mode, mode, height, search) {
                    m.prefs.dark = mode;
                    ui.set_appearance(match mode {
                        Some(true) => Appearance::Dark,
                        Some(false) => Appearance::Light,
                        None => Appearance::System,
                    });
                }
            }
            search.mark(ui, &[tr!("theme-and-colors")]);
        });
    let s = &mut m.prefs.settings;
    block(ui, |ui| {
        search.row(ui, tr!("accent-color"), |ui| {
            for (i, &(name, light, dark)) in crate::accents().iter().enumerate() {
                let t = ui.theme();
                let focus = crate::motion::state(ui, ("accent", i), i == s.accent);
                let (_, r) = ui
                    .column()
                    .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .border(1, t.border.mix(t.foreground, focus))
                    .children_with_response(|ui| {
                        ui.column()
                            .size(space::XL, space::XL)
                            .rounded_full()
                            .bg(Color::hex(if t.is_dark() { dark } else { light }))
                            .children(|_| {});
                    });
                ui.tooltip(&r, name);
                if crate::click(ui, &r) {
                    s.accent = i;
                }
            }
        });
        ui.separator();
        search.row(ui, tr!("show-project-colors"), |ui| {
            switch(ui, &mut s.colors, tr!("show-project-colors"));
        });
        ui.separator();
        search.row(ui, tr!("reduce-motion"), |ui| {
            ui.with_theme(segmented_theme(ui.theme()), |ui| {
                ui.segmented(&mut s.reduce_motion)
                    .small()
                    .aria_label(tr!("reduce-motion"))
                    .children(|g| {
                        g.item(None, tr!("system-default"));
                        g.item(Some(true), tr!("on"));
                        g.item(Some(false), tr!("off"));
                    });
            });
        });
    });
    sidebar::options(ui, s, search);
    search.heading(ui, tr!("layout-and-text"));
    block(ui, |ui| {
        search.row(ui, tr!("full-width"), |ui| {
            switch(ui, &mut s.full_width, tr!("full-width"));
        });
        ui.separator();
        fonts.row(
            ui,
            search,
            tr!("interface-font"),
            tr!("reset-interface-font"),
            &mut s.ui_font,
            |choice| d::fonts(choice, &s.chat_font),
        );
        ui.separator();
        fonts.row(
            ui,
            search,
            tr!("chat-font"),
            tr!("reset-chat-font"),
            &mut s.chat_font,
            |choice| d::fonts(&s.ui_font, choice),
        );
        ui.separator();
        search.row(ui, tr!("chat-font-size"), |ui| {
            if icon(ui, I::Minus, tr!("decrease-font-size")) {
                s.body_size = (s.body_size - 1).max(13);
            }
            if ui
                .button(format!("{} px", s.body_size))
                .tooltip(tr!("reset-font-size-size-px", size = d::BODY.size))
                .small()
                .ghost()
                .clicked()
            {
                s.body_size = d::BODY.size;
            }
            if icon(ui, I::Plus, tr!("increase-font-size")) {
                s.body_size = (s.body_size + 1).min(21);
            }
        });
        ui.separator();
        search.row(ui, tr!("interface-zoom"), |ui| {
            let start = s.zoom;
            if icon(ui, I::Minus, tr!("zoom-out")) {
                s.zoom = s.zoom.saturating_sub(5).max(85);
            }
            if ui.button(format!("{}%", s.zoom)).ghost().small().clicked() {
                s.zoom = 100;
            }
            if icon(ui, I::Plus, tr!("zoom-in")) {
                s.zoom = (s.zoom + 5).min(125);
            }
            if start != s.zoom {
                ui.set_zoom(s.zoom as f32 / 100.);
            }
        });
    });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.column().w_fill().py(space::MD).children(|ui| {
        ui.text(text).w_fill().type_style(d::LABEL).muted();
    });
}

impl Panel {
    fn shortcuts(&mut self, ui: &mut Ui, m: &mut Model, search: &mut Search) {
        use crate::actions::{BINDINGS, COMPOSER_KEYS, key, key_label};
        let s = &mut m.prefs.settings;
        if let Some(index) = self.recording
            && ui.input().preedit.is_empty()
        {
            for sc in ui.input().shortcuts.clone() {
                let value = if COMPOSER_KEYS.contains(&index) {
                    if sc.key == Key::Enter.into() {
                        ui.take_key(Key::Enter);
                    }
                    if sc.key != Key::Enter.into()
                        || sc == Shortcut::new(Key::Enter)
                        || (cfg!(target_os = "macos") && sc.mods.ctrl)
                    {
                        let keys = if cfg!(target_os = "macos") {
                            "⌘ / ⌥ / Shift"
                        } else {
                            "Ctrl / Alt / Shift"
                        };
                        self.conflict = tr!("composer-shortcut-hint", keys = keys);
                        continue;
                    }
                    sc.to_text().unwrap()
                } else {
                    let KeyCode::Char(letter) = sc.key else {
                        continue;
                    };
                    if !letter.is_ascii_alphanumeric() {
                        continue;
                    }
                    let shortcut = Shortcut::command(letter);
                    let name = letter.to_ascii_uppercase();
                    if sc == shortcut.shift() && !"VXZWQ".contains(name) {
                        format!("⇧{name}")
                    } else if sc == shortcut && "NFBK".contains(name) {
                        name.to_string()
                    } else {
                        let keys = if cfg!(target_os = "macos") {
                            "⌘⇧"
                        } else {
                            "Ctrl + Shift"
                        };
                        self.conflict = tr!("shortcut-hint", keys = keys);
                        continue;
                    }
                };
                if let Some(other) = (0..BINDINGS.len()).find(|&i| i != index && key(s, i) == value)
                {
                    self.conflict = tr!(
                        "shortcut-conflict",
                        value = key_label(s, other),
                        action = crate::actions::binding_label(s, other)
                    );
                } else {
                    self.recording = None;
                    self.conflict.clear();
                    if value == BINDINGS[index].1 {
                        s.keys.remove(&index);
                    } else {
                        s.keys.insert(index, value);
                    }
                }
                break;
            }
        }
        for (title, indices) in [
            (tr!("input-and-sending"), &COMPOSER_KEYS[..]),
            (tr!("navigation-and-windows"), &[1usize, 2, 3][..]),
            (tr!("chats-and-bots"), &[0, 8][..]),
            (tr!("project"), &[4, 5, 6, 7][..]),
        ] {
            let composer = indices == COMPOSER_KEYS;
            let width = match (composer, cfg!(target_os = "macos")) {
                (true, true) => 120,
                (true, false) => 148,
                (false, true) => 86,
                (false, false) => 108,
            };
            if composer {
                ui.text(title).font_semibold().type_style(d::CONTROL);
            } else {
                search.heading(ui, title);
            }
            block(ui, |ui| {
                if composer {
                    search.row(ui, tr!("enter-key"), |ui| {
                        ui.with_theme(segmented_theme(ui.theme()), |ui| {
                            ui.segmented(&mut s.command_enter)
                                .small()
                                .aria_label(tr!("enter-key"))
                                .children(|g| {
                                    g.item(false, tr!("send-or-queue"));
                                    g.item(true, tr!("new-line"));
                                });
                        });
                    });
                    ui.separator();
                }
                for (position, &i) in indices.iter().enumerate() {
                    if position != 0 {
                        ui.separator();
                    }
                    let keys: &[usize] = if i == 1 {
                        &[1, 9]
                    } else {
                        std::slice::from_ref(&i)
                    };
                    search.row(ui, &crate::actions::binding_label(s, i), |ui| {
                        for &i in keys {
                            if self.recording == Some(i) {
                                if ui
                                    .button(tr!("press-new-keys"))
                                    .small()
                                    .primary()
                                    .when(composer, |b| b.w(width))
                                    .clicked()
                                {
                                    self.recording = None;
                                }
                            } else {
                                if s.keys.contains_key(&i)
                                    && icon(ui, I::Refresh, tr!("reset-this-shortcut"))
                                {
                                    if (0..BINDINGS.len())
                                        .any(|j| j != i && key(s, j) == BINDINGS[i].1)
                                    {
                                        ui.toast(tr!("shortcut-in-use"));
                                    } else {
                                        s.keys.remove(&i);
                                    }
                                }
                                if ui
                                    .button(key_label(s, i))
                                    .outline()
                                    .small()
                                    .w(width)
                                    .clicked()
                                {
                                    self.recording = Some(i);
                                    self.conflict.clear();
                                }
                            }
                        }
                    });
                    if self.recording.is_some_and(|i| keys.contains(&i))
                        && !self.conflict.is_empty()
                    {
                        let warning = ui.theme().danger;
                        ui.text(&self.conflict)
                            .w_fill()
                            .type_style(d::CAPTION)
                            .text_color(warning);
                    }
                }
            });
        }
        ui.row().w_fill().mt(space::LG).children(|ui| {
            search.mark(ui, &[tr!("restore-defaults")]);
            if ui
                .button(tr!("restore-defaults"))
                .small()
                .outline()
                .disabled(s.keys.is_empty() && !s.command_enter && self.recording.is_none())
                .clicked()
            {
                s.keys.clear();
                s.command_enter = false;
                self.recording = None;
                self.conflict.clear();
            }
        });
    }
}

fn alerts(
    ui: &mut Ui,
    m: &mut Model,
    notifications: &mut crate::notifications::Center,
    search: &mut Search,
) {
    use crate::notifications::Preview;

    let s = &mut m.prefs.settings;
    let attention = if cfg!(target_os = "macos") {
        tr!("dock-attention")
    } else if cfg!(windows) {
        tr!("taskbar-attention")
    } else {
        tr!("request-attention")
    };
    block(ui, |ui| {
        for (title, value) in [
            (tr!("approval-or-answer-needed"), &mut s.notify_blocked),
            (tr!("task-completed"), &mut s.notify_done),
            (tr!("bot-task-failed"), &mut s.notify_failed),
            (attention, &mut s.attention),
        ] {
            search.row(ui, title, |ui| {
                switch(ui, value, title);
            });
        }
    });
    let mut status = notifications.feedback(ui);
    ui.row()
        .w_fill()
        .mt(space::LG)
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            search.mark(ui, &[tr!("preview-notification")]);
            if ui
                .button(tr!("preview-notification"))
                .small()
                .outline()
                .icon(I::Bell)
                .disabled(matches!(status.preview, Preview::Sending))
                .clicked()
            {
                notifications.preview(ui);
                status = notifications.feedback(ui);
            }
            let message = match status.preview {
                Preview::Idle => status.background_error,
                Preview::Sending => {
                    d::spinner(ui, d::ICON, tr!("sending-notification"));
                    Some(tr!("sending-notification"))
                }
                Preview::Finished(Ok(()), _) if cfg!(target_os = "macos") => {
                    Some(tr!("notification-submitted-macos"))
                }
                Preview::Finished(Ok(()), _) => Some(tr!("notification-submitted")),
                Preview::Finished(Err(error), _) => Some(error),
            };
            if let Some(message) = message {
                ui.text(message).type_style(d::LABEL).muted().w_fill();
            }
        });
    if !matches!(status.preview, Preview::Idle) {
        block(ui, |ui| {
            search.detail_row(
                ui,
                tr!("notification-preview"),
                tr!("notification-example"),
                |_| {},
            );
        });
    }
}
