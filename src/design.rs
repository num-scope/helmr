//! Shared logical pixels at 100% zoom. CPUI scales the whole window.
use cpui::{Bitmap, Color, Element, IconName, Text, Theme, Ui};
use std::sync::LazyLock;

pub mod space {
    pub const XXS: i32 = 2;
    pub const XS: i32 = 4;
    pub const SM: i32 = 8;
    pub const MD: i32 = 12;
    pub const LG: i32 = 16;
    pub const XL: i32 = 20;
    pub const XXL: i32 = 24;
}

pub mod radius {
    pub const SMALL: i32 = 4;
    pub const ROW: i32 = 8;
    pub const PANEL: i32 = 12;
    pub const BUBBLE: i32 = 16;
}

#[derive(Clone, Copy)]
pub struct TypeStyle {
    pub size: i32,
    pub line: i32,
}

pub const CAPTION: TypeStyle = TypeStyle { size: 12, line: 16 };
pub const LABEL: TypeStyle = TypeStyle { size: 13, line: 18 };
pub const CONTROL: TypeStyle = TypeStyle { size: 14, line: 20 };
pub const BODY: TypeStyle = TypeStyle { size: 14, line: 22 };
pub const CODE: TypeStyle = TypeStyle { size: 13, line: 20 };
pub const SECTION: TypeStyle = TypeStyle { size: 16, line: 24 };
pub const TITLE: TypeStyle = TypeStyle { size: 20, line: 28 };
pub const DISPLAY: TypeStyle = TypeStyle { size: 24, line: 32 };

pub trait Typography {
    fn type_style(self, style: TypeStyle) -> Self;
}

impl Typography for Element<'_, '_, Text> {
    fn type_style(self, style: TypeStyle) -> Self {
        self.text_size(style.size).line_height(style.line)
    }
}

pub const ICON: i32 = 16;
pub const STATUS_ICON: i32 = 14;
pub const SEND_ICON: i32 = 18;
pub const WELCOME_MARK: i32 = 40;
pub const SMALL_CONTROL: i32 = 28;
pub const COMPOSER_INSET: i32 = (SMALL_CONTROL - STATUS_ICON) / 2;
pub const ROW: i32 = 32;
pub const NAV_ROW: i32 = 36;
pub const TITLE_BAR: i32 = NAV_ROW + space::MD;
pub const SIDEBAR_HEADER: i32 = 40;
// Align text to the edge of the button glyph. Each tree level starts at its parent's label.
pub const SIDEBAR_ICON_INSET: i32 = (SMALL_CONTROL - ICON) / 2;
pub const PROJECT_INDENT: i32 = ICON + space::SM;
pub const SIDEBAR_LABEL_INSET: i32 = SIDEBAR_ICON_INSET + PROJECT_INDENT;
pub const SIDEBAR_COLLAPSED: i32 = 78;
pub const SIDEBAR_MIN: i32 = 190;
pub const SIDEBAR_WIDTH: i32 = 302;
// CPUI reserves the expanded scrollbar and an inset on each side.
pub const SCROLLBAR_GUTTER: i32 = 14;
pub const SIDEBAR_LIST_INSET: i32 = SCROLLBAR_GUTTER;
pub const CHAT_MIN: i32 = 462;
pub const HOST_BRANCH_MIN: i32 = 264;
pub const VIEW_MENU_WIDTH: i32 = 184;
pub const GROUP_MENU_WIDTH: i32 = 264;
pub const BOT_LABEL_WIDTH: i32 = 80;
pub const BRANCH_PICKER_WIDTH: i32 = 376;
pub const MODEL_PICKER_WIDTH: i32 = 448;
pub const DETAIL_ROW: i32 = LABEL.line + space::XS + CAPTION.line + 2 * space::SM;
pub const SETTINGS_SIDEBAR: i32 = 200;
pub const SETTINGS_INSET: i32 = space::SM + space::XXS;
pub const SETTINGS_HEADER: i32 = TITLE_BAR - space::XXS;
pub const SETTINGS_ROW: i32 = ROW + 2 * space::SM;
pub const THEME_PREVIEW_MIN: i32 = 96;
pub const THEME_PREVIEW_MAX: i32 = 136;
pub const CONTENT_WIDTH: i32 = 720;
pub const TURN_SPACING: i32 = 16;
pub const TURN_WIDTH: i32 = 38;
pub const TURN_PREVIEW_WIDTH: i32 = 336;

// Reserve the first custom stack for conversation text.
pub const CHAT_FONT: cpui::FontKind = cpui::FontKind::Custom(0);

pub fn fonts(ui_font: &str, chat_font: &str) -> cpui::FontSet {
    let mut fonts = cpui::FontSet::default();
    let mut chat = Vec::new();
    if !chat_font.is_empty() {
        chat.push(cpui::FontSpec::Name(chat_font.into()));
    }
    chat.push(cpui::FontSpec::Generic(cpui::GenericFamily::SystemUi));
    if !ui_font.is_empty() {
        fonts.ui.push(cpui::FontSpec::Name(ui_font.into()));
        // SystemUi resolves to one face, so supply the platform's Chinese face
        // before CPUI falls through to the selected interface font.
        #[cfg(target_os = "macos")]
        chat.push(cpui::FontSpec::Name("PingFang SC".into()));
        #[cfg(target_os = "windows")]
        chat.push(cpui::FontSpec::Name("Microsoft YaHei".into()));
        #[cfg(target_os = "linux")]
        chat.push(cpui::FontSpec::Name("Noto Sans CJK SC".into()));
    }
    chat.push(cpui::FontSpec::Bytes(include_bytes!("../assets/links.ttf")));
    fonts.add(cpui::FontStack::proportional(chat));
    fonts
}

pub fn narrow_sidebar(ui: &Ui) -> bool {
    ui.window_size().0 < (HOST_BRANCH_MIN + CHAT_MIN) as f32
}

// Keep the scrollbar in the panel padding so rows line up with the other controls.
pub fn panel_scroll<'u, 'a>(ui: &'u mut Ui<'a>) -> cpui::Container<'u, 'a> {
    ui.scroll()
        .w_fill()
        .mr(-SCROLLBAR_GUTTER)
        .scrollbar_gutter()
}

pub fn spinner(ui: &mut Ui, size: i32, label: &str) {
    let t = ui.theme();
    // CPUI's spinner requests frames independently of the theme's transitions.
    if t.motion > 0. {
        ui.spinner().size(size).aria_label(label);
    } else {
        ui.icon(IconName::Hourglass)
            .size(size)
            .text_color(t.muted_foreground)
            .aria_role(cpui::accesskit::Role::ProgressIndicator)
            .aria_label(label);
    }
}

pub fn apply(theme: &mut Theme) {
    theme.font_size = LABEL.size as f32;
    theme.font_size_sm = CAPTION.size as f32;
    theme.font_size_heading = SECTION.size as f32;
    theme.font_size_title = TITLE.size as f32;
    theme.control_height_sm = SMALL_CONTROL as f32;
    theme.control_height = ROW as f32;
    theme.row_height = ROW as f32;
    theme.spacing = space::SM as f32;
    theme.radius_sm = radius::SMALL as f32;
    theme.radius = radius::ROW as f32;
    theme.radius_lg = radius::PANEL as f32;
}

// CPUI accepts custom icons as bitmaps and leaves their colors unchanged.
#[derive(Clone, Copy, Hash)]
pub enum Glyph {
    Bot,
    Compose,
    More,
}

impl Glyph {
    pub fn tinted(self, ui: &mut Ui, color: Color) -> Bitmap {
        static BOT: LazyLock<Bitmap> = LazyLock::new(|| {
            crate::markdown::visual::svg_file(include_bytes!("../assets/bot.svg"))
                .expect("invalid bundled bot icon")
        });
        static COMPOSE: LazyLock<Bitmap> = LazyLock::new(|| {
            crate::markdown::visual::svg_file(include_bytes!("../assets/compose.svg"))
                .expect("invalid bundled compose icon")
        });
        static MORE: LazyLock<Bitmap> = LazyLock::new(|| {
            crate::markdown::visual::svg_file(include_bytes!("../assets/more.svg"))
                .expect("invalid bundled more icon")
        });
        let rgb = [color.r, color.g, color.b].map(|c| (c * 255.).round() as u8);
        ui.local(("glyph", self, rgb), || {
            let mask = match self {
                Self::Bot => &BOT,
                Self::Compose => &COMPOSE,
                Self::More => &MORE,
            };
            let (w, h) = mask.size();
            let mut pixels = mask.rgba().to_vec();
            for pixel in pixels.chunks_exact_mut(4) {
                pixel[..3].copy_from_slice(&rgb);
            }
            Bitmap::from_rgba(w, h, pixels).unwrap()
        })
    }

    pub fn button_response(self, ui: &mut Ui, label: &str) -> cpui::Response {
        let mark = self.tinted(ui, ui.theme().foreground);
        crate::sized_icon_button(ui, &mark, label, ICON, None)
    }

    pub fn button(self, ui: &mut Ui, label: &str) -> bool {
        self.button_response(ui, label).clicked()
    }
}

// CPUI draws regular button icons 2 px larger than the control font.
// Its small font also sizes tooltips, so leave that and the user's text scale alone.
pub fn icon_button_theme(mut theme: Theme, glyph_size: i32) -> Theme {
    theme.font_size = (glyph_size - 2) as f32;
    theme
}

pub fn composer_button(
    ui: &mut Ui,
    label: impl std::fmt::Display,
    icon: impl Into<cpui::IconSource>,
    draw: impl FnOnce(Element<'_, '_, cpui::Button>) -> cpui::Response,
) -> cpui::Response {
    let mut theme = ui.theme();
    theme.muted = theme.border_strong;
    theme.foreground = theme.foreground.mix(theme.muted_foreground, 0.6);
    // CPUI pads small buttons by 1.25 × spacing. Match the inset of an icon-only button.
    theme.spacing = COMPOSER_INSET as f32 / 1.25;
    ui.with_theme(theme, |ui| {
        draw(ui.button(label).small().ghost().icon(icon))
    })
}

// An icon layered above a sibling button would otherwise intercept its clicks.
pub fn overlay_icon(ui: &mut Ui, icon: IconName, size: i32, color: Color) {
    ui.canvas(size, size).pointer_events_none().paint(move |p| {
        p.icon(
            icon,
            cpui::Rect::new(0., 0., size as f32, size as f32),
            color,
        );
    });
}

// Keep destructive ink local to the control. Errors and status indicators use the app theme.
pub fn removal(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> bool) -> bool {
    let mut t = ui.theme();
    let dark = t.is_dark();
    let ink = Color::hex(if dark { 0xff8e89 } else { 0xb5272d });
    t.foreground = ink;
    t.danger = ink;
    t.surface = ink.alpha(0.);
    t.border_strong = ink.alpha(if dark { 0.48 } else { 0.42 });
    t.muted = ink.alpha(if dark { 0.14 } else { 0.08 });
    t.ring = ink.alpha(0.32);
    ui.with_theme(t, draw)
}

pub fn remove_icon(ui: &mut Ui, icon: IconName, label: &str) -> bool {
    removal(ui, |ui| crate::icon(ui, icon, label))
}

pub fn delete_menu_item(ui: &mut Ui, label: &str, disabled: bool) -> bool {
    removal(ui, |ui| {
        ui.menu_item(label)
            .icon(IconName::Trash)
            .danger()
            .disabled(disabled)
            .clicked()
    })
}

// Use a deeper red behind white labels, including in dark mode.
pub fn confirmation(mut t: Theme) -> Theme {
    t.danger = Color::hex(if t.is_dark() { 0xc23a40 } else { 0xb92730 });
    t.danger_hover = Color::hex(if t.is_dark() { 0xd13e44 } else { 0xa41e27 });
    t.danger_active = Color::hex(0x911e26);
    t.danger_foreground = Color::hex(0xffffff);
    t
}

pub fn confirm_removal(ui: &mut Ui, label: &str, disabled: bool) -> bool {
    ui.with_theme(confirmation(ui.theme()), |ui| {
        ui.button(label).danger().disabled(disabled).clicked()
    })
}

#[test]
fn icon_buttons_keep_the_standard_tooltip_size() {
    const SIZES: [i32; 3] = [ICON, SEND_ICON, space::XL];
    struct Toolbar;
    impl cpui::App for Toolbar {
        fn ui(&mut self, ui: &mut Ui) {
            ui.row().children(|ui| {
                ui.button("Reference").tooltip("New bot");
                for size in SIZES {
                    crate::sized_icon_button(ui, IconName::Plus, "New bot", size, None);
                }
            });
        }
    }

    let mut theme = Theme::light();
    apply(&mut theme);
    theme.motion = 0.;
    let mut ctx = cpui::Context::new(theme);
    let mut screen = cpui::Offscreen::new(360., 120., 1.).unwrap();
    ctx.frame(&mut screen, &mut Toolbar);
    // Keyboard focus shows the same tooltip without waiting for the hover delay.
    let mut next_tooltip = || {
        ctx.input.push_key(cpui::Key::Tab);
        ctx.frame(&mut screen, &mut Toolbar);
        let tree = ctx.accessibility();
        let (_, tip) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == cpui::accesskit::Role::Tooltip)
            .expect("focused button tooltip");
        tip.bounds().unwrap().size()
    };
    let reference = next_tooltip();
    for size in SIZES {
        assert_eq!(next_tooltip(), reference, "{size}px icon");
    }
}
