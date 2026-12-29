use super::{I, Preset, Typography, Ui, d, space};
use cpui::{Bitmap, Response};
use std::sync::LazyLock;

pub(super) struct Portrait {
    id: &'static str,
    name: fn() -> &'static str,
    pub(super) image: LazyLock<Bitmap>,
}

// Keep saved IDs independent of display order and language.
macro_rules! portrait {
    ($id:literal, $name:literal) => {
        Portrait {
            id: concat!("helmr:", $id),
            name: || tr!($name),
            image: LazyLock::new(|| {
                Bitmap::from_png(include_bytes!(concat!("../../assets/bots/", $id, ".png")))
                    .expect(concat!("invalid bot avatar: ", $id))
            }),
        }
    };
}

static CREW: [Portrait; 12] = [
    portrait!("pilot", "avatar-pilot"),
    portrait!("fox", "avatar-fox"),
    portrait!("frog", "avatar-frog"),
    portrait!("bunny", "avatar-bunny"),
    portrait!("bee", "avatar-bee"),
    portrait!("cat", "avatar-cat"),
    portrait!("diver", "avatar-diver"),
    portrait!("racer", "avatar-racer"),
    portrait!("sprout", "avatar-sprout"),
    portrait!("bear", "avatar-bear"),
    portrait!("owl", "avatar-owl"),
    portrait!("nova", "avatar-nova"),
];

pub(super) fn find(value: &str) -> Option<&'static Portrait> {
    CREW.iter().find(|p| p.id == value)
}

pub(super) fn suggest(bots: &[Preset]) -> &'static str {
    CREW.iter()
        .find(|p| !bots.iter().any(|bot| bot.avatar == p.id))
        .unwrap_or(&CREW[bots.len() % CREW.len()])
        .id
}

impl Portrait {
    pub(super) fn draw(&self, ui: &mut Ui, size: i32) {
        ui.image(&self.image).size(size, size).alt((self.name)());
    }

    fn button(&self, ui: &mut Ui, size: i32, label: &str, selected: bool) -> Response {
        let mut theme = d::icon_button_theme(ui.theme(), size - space::SM);
        theme.control_height = size as f32;
        if selected {
            theme.border = theme.accent;
            theme.surface = theme.accent.alpha(0.10);
        }
        ui.with_theme(theme, |ui| {
            let button = ui
                .button(label)
                .icon(&*self.image)
                .icon_only()
                .tooltip(label);
            if selected {
                button.outline()
            } else {
                button.ghost()
            }
            .response()
        })
    }
}

pub(super) fn picker(ui: &mut Ui, bot: &mut Preset) {
    let current = find(&bot.avatar);
    let dark = ui.theme().is_dark();
    let trigger = if let Some(portrait) = current {
        portrait.button(ui, d::ROW, tr!("choose-avatar"), false)
    } else if bot.avatar.is_empty() {
        ui.button(tr!("choose-avatar"))
            .aria_label(tr!("choose-avatar"))
            .icon(if bot.provider.is_empty() {
                I::Smile.into()
            } else {
                crate::agent::icon(&bot.provider, dark)
            })
            .icon_only()
            .tooltip(tr!("choose-avatar"))
            .outline()
            .response()
    } else {
        ui.button(format!("{:.2}", bot.avatar))
            .aria_label(tr!("choose-avatar"))
            .outline()
            .response()
    };
    ui.popover(&trigger)
        .w(d::GROUP_MENU_WIDTH)
        .align(cpui::Align::Start)
        .children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(tr!("helmr-crew"))
                    .type_style(d::LABEL)
                    .font_medium();
                if let Some(portrait) = current {
                    ui.spacer();
                    ui.text((portrait.name)()).type_style(d::CAPTION).muted();
                }
            });
            for row in CREW.chunks(4) {
                ui.row().w_fill().justify_between().children(|ui| {
                    for portrait in row {
                        let active = portrait.id == bot.avatar;
                        if portrait
                            .button(ui, d::WELCOME_MARK, (portrait.name)(), active)
                            .clicked()
                        {
                            bot.avatar = portrait.id.into();
                            ui.close_popover();
                        }
                    }
                });
            }
            ui.separator();
            let mut custom = if current.is_some() {
                String::new()
            } else {
                bot.avatar.clone()
            };
            if ui
                .text_input(&mut custom)
                .placeholder(tr!("enter-up-to-two-characters"))
                .aria_label(tr!("custom-avatar"))
                .clearable()
                .w_fill()
                .changed()
            {
                bot.avatar = custom;
            }
            ui.row().w_fill().gap(space::XS).children(|ui| {
                for a in ["🔍", "🧭", "🛠", "📝", "💡", "🚀"] {
                    if ui.button(a).small().ghost().w_fill().clicked() {
                        bot.avatar = a.into();
                        ui.close_popover();
                    }
                }
            });
            if ui
                .menu_item(tr!("use-agent-icon"))
                .icon(crate::agent::icon(&bot.provider, dark))
                .checked(bot.avatar.is_empty())
                .clicked()
            {
                bot.avatar.clear();
                ui.close_popover();
            }
        });
}
