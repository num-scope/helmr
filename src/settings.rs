use crate::design::{self as d, Typography, radius, space};
use crate::{I, Model, icon, sidebar::Navigation};
use cpui::{Appearance, Color, Key, KeyCode, Options, Place, Shortcut, Theme, Ui, Window};

#[derive(Default, PartialEq, Eq, Hash, Clone, Copy)]
enum Section {
    #[default]
    General,
    Appearance,
    Keys,
    Alerts,
    Updates,
    Machines,
    Bots,
}

impl Section {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Appearance,
        Self::Keys,
        Self::Alerts,
        Self::Updates,
        Self::Bots,
        Self::Machines,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::General => "通用",
            Self::Appearance => "外观",
            Self::Keys => "快捷键",
            Self::Alerts => "通知",
            Self::Updates => "更新",
            Self::Machines => "主机",
            Self::Bots => crate::workspace::View::Bots.name(),
        }
    }

    fn matches(self, query: &str) -> bool {
        if query.is_empty() || self.name().to_lowercase().contains(query) {
            return true;
        }
        let terms = match self {
            Self::General => {
                "对话 发送消息 换行 enter 外部编辑器 工具 打开文件 行号 定位 自定义 winc vs code vscode cursor markdown 右键"
            }
            Self::Updates => {
                "版本 桌面端 后台 helmr core 更新方式 自动更新 仅通知 检查更新 立即检查 升级 更新日志"
            }
            Self::Appearance => {
                "主题 配色 强调色 文字字号 跟随系统 浅色 深色 界面缩放 放大 缩小 显示项目颜色"
            }
            Self::Keys => {
                "快捷键 恢复默认 搜索 新建对话 收起或展开侧栏 切换侧栏视图 复制绝对路径 工作树 管理机器人 winc finder 文件夹"
            }
            Self::Alerts => {
                "系统通知 预览通知 需要审批或回答 任务完成 运行异常 等待处理 后台提醒 dock 任务栏"
            }
            Self::Machines => "远程连接 ssh 主机 服务器 连接 此电脑 添加主机 管理主机",
            Self::Bots => "机器人 bots 预设 记忆 定时",
        };
        terms.contains(query)
    }
}

pub fn window() -> Window {
    Window::named("settings")
}

#[derive(Default)]
pub struct Panel {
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

fn row(ui: &mut Ui, title: &str, control: impl FnOnce(&mut Ui)) {
    ui.row()
        .w_fill()
        .h(d::SETTINGS_ROW)
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            ui.text(title).w_fill().type_style(d::CONTROL);
            control(ui);
        });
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

pub(crate) fn heading(ui: &mut Ui, title: &str) {
    ui.row().w_fill().pt(space::XL).children(|ui| {
        ui.text(title).font_semibold().type_style(d::CONTROL);
    });
}

impl Panel {
    pub fn sidebar_button(&mut self, ui: &mut Ui) {
        if !icon(ui, I::Gear, "设置") {
            return;
        }
        self.recording = None;
        self.conflict.clear();
        self.query.clear();
        self.dismiss = false;
        let options = Options::new("设置")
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
        if !editing && ui.input().preedit.is_empty() {
            if ui.shortcut_pressed(Shortcut::command('w')) {
                self.dismiss = true;
            } else if ui.take_key(Key::Escape) {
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
            ui.close_window();
            return;
        }

        let before = m.prefs.settings.clone();
        let previous_dark = m.prefs.dark;
        let t = settings_theme(ui.theme());
        let focus_search =
            !editing && self.recording.is_none() && ui.shortcut_pressed(Shortcut::command('f'));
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
        });
        if before != m.prefs.settings || previous_dark != m.prefs.dark {
            m.prefs.save();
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
                ui.row()
                    .w_fill()
                    .h(d::SETTINGS_HEADER)
                    .drag_window()
                    .children(|_| {});
                let mut field = t;
                field.spacing = (space::XS + space::XXS) as f32;
                field.control_height = d::SMALL_CONTROL as f32;
                if dark {
                    field.surface = pane.mix(t.foreground, 0.08);
                }
                let search = ui.with_theme(field, |ui| {
                    ui.text_input(&mut self.query)
                        .icon(I::Search)
                        .placeholder("搜索设置")
                        .aria_label("搜索设置")
                        .clearable()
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
                                    if query.is_empty() && section == Section::Bots {
                                        ui.row()
                                            .py(space::SM)
                                            .w_fill()
                                            .children(|ui| ui.separator());
                                    }
                                    let icon = match section {
                                        Section::General => I::Settings,
                                        Section::Appearance => I::Sun,
                                        Section::Keys => I::Keyboard,
                                        Section::Alerts => I::Bell,
                                        Section::Updates => I::Refresh,
                                        Section::Bots => I::MessageSquare,
                                        Section::Machines => I::Server,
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
                    ui.text("设置").type_style(d::CONTROL).muted();
                    ui.icon(I::ChevronRight)
                        .size(d::STATUS_ICON)
                        .text_color(t.muted_foreground);
                    ui.text(if found {
                        self.section.name()
                    } else {
                        "搜索结果"
                    })
                    .type_style(d::CONTROL);
                });
            if !found {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        ui.text("没有匹配的设置").type_style(d::CONTROL).muted();
                    });
                return;
            }
            if self.section != Section::Keys {
                self.recording = None;
                self.conflict.clear();
            }
            ui.key(self.section, |ui| {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .px(space::XL)
                        .pt(space::MD)
                        .pb(space::XL)
                        .gap(0)
                        .children(|ui| {
                            let title = match self.section {
                                Section::General => Some("对话"),
                                Section::Keys | Section::Machines => None,
                                Section::Appearance => Some("主题与配色"),
                                Section::Alerts => Some("系统通知"),
                                Section::Updates => Some("更新方式"),
                                Section::Bots => Some(if m.prefs.host.is_empty() {
                                    "此电脑"
                                } else {
                                    &m.prefs.host
                                }),
                            };
                            if let Some(title) = title {
                                ui.text(title).font_semibold().type_style(d::CONTROL);
                            }
                            match self.section {
                                Section::General => general(ui, m),
                                Section::Updates => {
                                    let local = if m.prefs.host.is_empty() {
                                        Some(&*m)
                                    } else {
                                        peers.get("")
                                    };
                                    let version = local.and_then(|m| m.client.server_version());
                                    self.updates.show(ui, version.as_deref());
                                }
                                Section::Appearance => appearance(ui, m),
                                Section::Keys => self.shortcuts(ui, m),
                                Section::Alerts => alerts(ui, m, notifications),
                                Section::Machines => nav.machines.manage(ui, m, peers),
                                Section::Bots => self.bots(ui, m, nav),
                            }
                        });
                });
            });
        });
    }

    fn bots(&mut self, ui: &mut Ui, m: &mut Model, nav: &mut Navigation) {
        row(ui, "在此主机启用机器人", |ui| {
            let mut enabled = m.bots_enabled;
            if m.online && !m.saving_bot {
                switch(ui, &mut enabled, "启用机器人");
                if enabled != m.bots_enabled {
                    m.bot_error.clear();
                    m.saving_bot = m.submit(helmr_protocol::Command::BotEnable { enabled });
                }
            } else {
                ui.text(if m.online {
                    "保存中…"
                } else {
                    "未连接"
                })
                .muted();
            }
        });
        hint(
            ui,
            "停用后，运行中的任务会继续。重新启用时，定时任务从当前时间开始计时。",
        );
        if !m.bot_error.is_empty() {
            hint(ui, &m.bot_error);
        }
        if m.bots_enabled {
            row(ui, "在侧栏和输入框显示机器人", |ui| {
                switch(ui, &mut m.prefs.settings.show_bots, "显示机器人");
            });
            if ui.button("管理机器人").outline().small().clicked() {
                nav.open_bots = true;
                self.dismiss = true;
                ui.waker().wake();
            }
        }
    }
}

fn general(ui: &mut Ui, m: &mut Model) {
    block(ui, |ui| {
        row(ui, "发送消息", |ui| {
            let mut t = ui.theme();
            if t.is_dark() {
                t.muted = t.background;
                t.surface = t.border_strong;
            } else {
                t.muted = t.border;
            }
            ui.with_theme(t, |ui| {
                ui.segmented(&mut m.prefs.settings.command_enter)
                    .small()
                    .children(|g| {
                        g.item(false, "Enter");
                        g.item(
                            true,
                            if cfg!(target_os = "macos") {
                                "⌘ Enter"
                            } else {
                                "Ctrl Enter"
                            },
                        );
                    });
            });
        });
    });
    heading(ui, "外部编辑器");
    let editor = &mut m.prefs.settings.editor;
    use crate::editor::{Format, Kind};
    if let Some([path]) = ui.file_dialog_result("editor-path") {
        editor.program = path.to_string_lossy().into_owned();
    }
    block(ui, |ui| {
        row(ui, "打开方式", |ui| {
            ui.select(
                &mut editor.kind,
                &[
                    (Kind::Winc, "WinC"),
                    (Kind::Code, "VS Code"),
                    (Kind::Cursor, "Cursor"),
                    (Kind::Custom, "自定义"),
                ],
            )
            .w(170)
            .aria_label("外部编辑器");
        });
        if editor.kind == Kind::Custom {
            ui.separator();
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .py(space::SM)
                .children(|ui| {
                    ui.text_input(&mut editor.program)
                        .w_fill()
                        .aria_label("编辑器路径")
                        .placeholder(if cfg!(target_os = "macos") {
                            "应用或可执行文件的绝对路径"
                        } else {
                            "可执行文件的绝对路径"
                        });
                    if ui.button("选择…").outline().clicked() {
                        ui.show_file_dialog("editor-path", cpui::FileDialog::open_file());
                    }
                });
            if !editor.app_bundle() {
                ui.separator();
                row(ui, "行号参数", |ui| {
                    ui.select(
                        &mut editor.format,
                        &[
                            (Format::File, "仅打开文件"),
                            (Format::Position, "文件:行:列"),
                            (Format::Goto, "--goto 文件:行:列"),
                            (Format::PlusLine, "+行 文件"),
                        ],
                    )
                    .w(170)
                    .aria_label("行号参数");
                });
            }
        }
    });
    hint(
        ui,
        if editor.supports_position() {
            "用于项目右键菜单和对话中的文件链接。无法定位时直接打开文件"
        } else if editor.app_bundle() {
            "应用直接打开项目和文件。如需定位到行，请选择编辑器的命令行程序"
        } else {
            "用于项目右键菜单和对话中的文件链接。支持行号的编辑器可选择对应的参数格式"
        },
    );
}

fn accent_pair(t: Theme) -> (Color, Color) {
    let (_, light, dark) = crate::ACCENTS
        .iter()
        .copied()
        .find(|&(_, l, d)| Color::hex(if t.is_dark() { d } else { l }) == t.accent)
        .unwrap_or(crate::ACCENTS[0]);
    (Color::hex(light), Color::hex(dark))
}

fn theme_preview(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    night: Option<bool>,
    height: i32,
) -> bool {
    let t = ui.theme();
    let dark = night.unwrap_or_else(|| t.is_dark());
    let base = Color::hex(if dark { 0x1c1d21 } else { 0xffffff });
    let pane = Color::hex(if dark { 0x303137 } else { 0xeceef2 });
    let ink = Color::hex(if dark { 0xf2f3f5 } else { 0x34363b });
    let (light, dark_accent) = accent_pair(t);
    let accent = if dark { dark_accent } else { light };
    ui.column()
        .w_fill()
        .gap(space::XS)
        .items_center()
        .children(|ui| {
            let (hit, frame) = ui.stack().w_fill().h(height).children_with_response(|ui| {
                let hit = ui.button("").aria_label(label).w_fill().ghost().response();
                ui.column()
                    .fill()
                    .p(space::XS)
                    .rounded(radius::ROW)
                    .bg(t.accent.alpha(if selected { 0.08 } else { 0. }))
                    .border(
                        if selected { 2. } else { 1. },
                        if selected {
                            t.accent
                        } else {
                            t.border_strong.alpha(0.65)
                        },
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
                hit.clicked()
            });
            let (_, r) = ui
                .row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .justify_center()
                .items_center()
                .gap(space::XS)
                .children_with_response(|ui| {
                    if selected {
                        ui.icon(I::Check).size(d::STATUS_ICON).text_color(t.accent);
                    }
                    ui.text(label).type_style(d::LABEL).text_color(if selected {
                        t.accent
                    } else {
                        t.muted_foreground
                    });
                });
            hit || crate::click(ui, &frame) || crate::click(ui, &r)
        })
}

fn appearance(ui: &mut Ui, m: &mut Model) {
    let width = (ui.available_width() - (2 * space::MD) as f32) / 3.;
    let height =
        ((width * 10. / 16.).round() as i32).clamp(d::THEME_PREVIEW_MIN, d::THEME_PREVIEW_MAX);
    ui.row()
        .w_fill()
        .pt(space::MD)
        .gap(space::MD)
        .children(|ui| {
            for (mode, label) in [
                (None, "跟随系统"),
                (Some(false), "浅色"),
                (Some(true), "深色"),
            ] {
                if theme_preview(ui, label, m.prefs.dark == mode, mode, height) {
                    m.prefs.dark = mode;
                    ui.set_appearance(match mode {
                        Some(true) => Appearance::Dark,
                        Some(false) => Appearance::Light,
                        None => Appearance::System,
                    });
                }
            }
        });
    let s = &mut m.prefs.settings;
    block(ui, |ui| {
        row(ui, "强调色", |ui| {
            for (i, &(name, light, dark)) in crate::ACCENTS.iter().enumerate() {
                let t = ui.theme();
                let (_, r) = ui
                    .column()
                    .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .border(
                        1,
                        if i == s.accent {
                            t.foreground
                        } else {
                            t.border
                        },
                    )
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
                    ui.set_themes(crate::theme(false, i), crate::theme(true, i));
                }
            }
        });
        ui.separator();
        row(ui, "显示项目颜色", |ui| {
            switch(ui, &mut s.colors, "显示项目颜色");
        });
    });
    heading(ui, "文字与缩放");
    block(ui, |ui| {
        row(ui, "对话字号", |ui| {
            if icon(ui, I::Minus, "减小字号") {
                s.body_size = (s.body_size - 1).max(13);
            }
            if ui
                .button(format!("{} px", s.body_size))
                .tooltip(format!("恢复默认字号（{} px）", d::BODY.size))
                .small()
                .ghost()
                .clicked()
            {
                s.body_size = d::BODY.size;
            }
            if icon(ui, I::Plus, "增大字号") {
                s.body_size = (s.body_size + 1).min(21);
            }
        });
        ui.separator();
        row(ui, "界面缩放", |ui| {
            let start = s.zoom;
            if icon(ui, I::Minus, "缩小") {
                s.zoom = s.zoom.saturating_sub(5).max(85);
            }
            if ui.button(format!("{}%", s.zoom)).ghost().small().clicked() {
                s.zoom = 100;
            }
            if icon(ui, I::Plus, "放大") {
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
    fn shortcuts(&mut self, ui: &mut Ui, m: &mut Model) {
        use crate::actions::{BINDINGS, key};
        let s = &mut m.prefs.settings;
        if let Some(index) = self.recording
            && ui.input().preedit.is_empty()
        {
            for sc in ui.input().shortcuts.clone() {
                let KeyCode::Char(letter) = sc.key else {
                    continue;
                };
                if !letter.is_ascii_alphanumeric() {
                    continue;
                }
                let shortcut = Shortcut::command(letter);
                let name = letter.to_ascii_uppercase();
                let value = if sc == shortcut.shift() && !"VXZWQ".contains(name) {
                    format!("⇧{name}")
                } else if sc == shortcut && "NFBK".contains(name) {
                    name.to_string()
                } else {
                    self.conflict = "请使用 ⌘⇧ 加字母或数字，避开系统和编辑快捷键".into();
                    continue;
                };
                if let Some(other) = (0..BINDINGS.len()).find(|&i| i != index && key(s, i) == value)
                {
                    self.conflict = format!(
                        "⌘{value} 已用于「{}」",
                        crate::actions::binding_label(s, other)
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
        for (group_index, (title, indices)) in [
            ("导航与窗口", &[1usize, 2, 3][..]),
            ("对话与机器人", &[0, 8][..]),
            ("项目", &[4, 5, 6, 7][..]),
        ]
        .into_iter()
        .enumerate()
        {
            if group_index == 0 {
                ui.text(title).font_semibold().type_style(d::CONTROL);
            } else {
                heading(ui, title);
            }
            block(ui, |ui| {
                for (position, &i) in indices.iter().enumerate() {
                    if position != 0 {
                        ui.separator();
                    }
                    let keys: &[usize] = if i == 1 {
                        &[1, 9]
                    } else {
                        std::slice::from_ref(&i)
                    };
                    row(ui, &crate::actions::binding_label(s, i), |ui| {
                        for &i in keys {
                            if self.recording == Some(i) {
                                if ui.button("按下新组合…").small().primary().clicked() {
                                    self.recording = None;
                                }
                            } else {
                                if s.keys.contains_key(&i) && icon(ui, I::Refresh, "恢复此项默认值")
                                {
                                    if (0..BINDINGS.len())
                                        .any(|j| j != i && key(s, j) == BINDINGS[i].1)
                                    {
                                        ui.toast("此组合已被其他操作使用");
                                    } else {
                                        s.keys.remove(&i);
                                    }
                                }
                                if ui
                                    .button(format!("⌘ {}", key(s, i)))
                                    .outline()
                                    .small()
                                    .w(86)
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
        ui.row().w_fill().pt(space::LG).children(|ui| {
            if ui
                .button("恢复默认")
                .small()
                .outline()
                .disabled(s.keys.is_empty() && self.recording.is_none())
                .clicked()
            {
                s.keys.clear();
                self.recording = None;
                self.conflict.clear();
            }
        });
    }
}

fn alerts(ui: &mut Ui, m: &mut Model, notifications: &mut crate::notifications::Center) {
    let s = &mut m.prefs.settings;
    let attention = if cfg!(target_os = "macos") {
        "窗口在后台时提醒 Dock"
    } else if cfg!(windows) {
        "窗口在后台时闪烁任务栏"
    } else {
        "窗口在后台时请求关注"
    };
    block(ui, |ui| {
        for (title, value) in [
            ("需要审批或回答", &mut s.notify_blocked),
            ("任务完成", &mut s.notify_done),
            ("运行异常", &mut s.notify_failed),
            (attention, &mut s.attention),
        ] {
            row(ui, title, |ui| {
                switch(ui, value, title);
            });
        }
    });
    let status = notifications.feedback();
    ui.row()
        .w_fill()
        .pt(space::LG)
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            if ui
                .button("预览通知")
                .small()
                .outline()
                .icon(I::Bell)
                .disabled(status.pending)
                .clicked()
            {
                notifications.preview(ui);
            }
            if status.pending {
                ui.spinner().aria_label("正在发送系统通知");
            } else if let Some(error) = status.error {
                ui.text(error).type_style(d::CAPTION).muted().w_fill();
            }
        });
}
