use super::{Color, I, Search, Typography, Ui, d, radius, space};
use crate::workspace::Settings;
use cpui::{Rect, Sizing};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Preview {
    Classic,
    Activity,
    Flat,
    Grouped,
}

impl Preview {
    fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Classic => (tr!("sidebar-classic"), tr!("sidebar-classic-hint")),
            Self::Activity => (tr!("sidebar-activity"), tr!("sidebar-activity-hint")),
            Self::Flat => (tr!("sidebar-flat"), tr!("sidebar-flat-hint")),
            Self::Grouped => (tr!("sidebar-grouped"), tr!("sidebar-grouped-hint")),
        }
    }
}

pub(super) fn options(ui: &mut Ui, settings: &mut Settings, search: &mut Search) {
    search.heading(ui, tr!("sidebar-title"));
    pair(
        ui,
        search,
        [Preview::Classic, Preview::Activity],
        &mut settings.activity_bar,
        true,
    );
    let multiple = !settings.hosts.is_empty();
    ui.column()
        .w_fill()
        .mt(space::MD)
        .px(space::XXS)
        .gap(space::XXS)
        .children(|ui| {
            search.mark(ui, &[tr!("sidebar-hosts")]);
            ui.text(tr!("sidebar-hosts"))
                .type_style(d::CONTROL)
                .font_medium();
            if !multiple {
                ui.text(tr!("sidebar-hosts-hint"))
                    .type_style(d::LABEL)
                    .w_fill()
                    .muted();
            }
        });
    pair(
        ui,
        search,
        [Preview::Flat, Preview::Grouped],
        &mut settings.group_by_host,
        multiple,
    );
}

fn pair(ui: &mut Ui, search: &mut Search, choices: [Preview; 2], value: &mut bool, enabled: bool) {
    let width = (ui.available_width() - space::SM as f32) / 2.;
    let height = ((width - 20.) * 112. / 263.).round().clamp(62., 128.);
    ui.row()
        .w_fill()
        .pt(space::SM)
        .gap(space::SM)
        .items_stretch()
        .disabled(!enabled)
        .children(|ui| {
            for (index, choice) in choices.into_iter().enumerate() {
                let selected = *value == (index == 1);
                if ui.key(choice, |ui| card(ui, choice, height, selected, search)) && enabled {
                    *value = index == 1;
                }
            }
            if !enabled {
                let dim = ui.theme().background.alpha(0.25);
                ui.column().absolute().inset(0).bg(dim).children(|_| {});
            }
        });
}

fn card(ui: &mut Ui, choice: Preview, height: f32, selected: bool, search: &mut Search) -> bool {
    let (label, hint) = choice.text();
    let t = ui.theme();
    let accent = t.accent;
    let focus = crate::motion::state(ui, "selected", selected);
    let border = t.border.mix(accent, focus);
    ui.stack()
        .w_fill()
        .rounded(radius::PANEL)
        .bg(t.surface.mix(t.background, 0.30))
        .border(1. + focus, border)
        .hover(|s| s.border(1. + focus, border.mix(accent, 0.5)))
        .children(|ui| {
            ui.column()
                .w_fill()
                .p(d::SETTINGS_INSET)
                .gap(space::XXS)
                .children(|ui| {
                    miniature(ui, choice, height);
                    ui.row()
                        .w_fill()
                        .pt(space::SM)
                        .items_center()
                        .gap(space::XS)
                        .children(|ui| {
                            if selected {
                                ui.icon(I::Check).size(d::CAPTION.size).text_color(accent);
                            }
                            ui.text(label).type_style(d::CONTROL).font_medium();
                            if choice == Preview::Grouped {
                                ui.row()
                                    .px(space::XS)
                                    .rounded(radius::SMALL)
                                    .bg(t.muted)
                                    .children(|ui| {
                                        ui.text(tr!("selection-default"))
                                            .type_style(d::CAPTION)
                                            .muted();
                                    });
                            }
                        });
                    ui.text(hint).w_fill().type_style(d::LABEL).muted();
                });
            let description = if selected {
                format!("{} · {hint}", tr!("sidebar-selected"))
            } else {
                hint.to_owned()
            };
            let button = super::preview_button(ui, label, &description, radius::PANEL);
            search.mark(ui, &[label]);
            super::preview_clicked(ui, &button)
        })
}

// Draw at the same proportions as a 263 × 112 pt preview, including at fractional zoom.
fn miniature(ui: &mut Ui, choice: Preview, height: f32) {
    ui.canvas(Sizing::FILL, height)
        .pointer_events_none()
        .paint(|p| {
            let (w, h) = p.size();
            let (sx, sy) = (w / 263., h / 112.);
            let t = *p.theme();
            let base = if t.is_dark() {
                t.background.mix(Color::hex(0), 0.42)
            } else {
                t.muted
            };
            let ink = t.foreground;
            let text = ink.alpha(0.42);
            let line = ink.alpha(0.20);
            let edge = ink.alpha(0.09);
            let mut rect = |x: f32, y: f32, width: f32, height: f32, radius: f32, color| {
                p.rounded(
                    Rect::new(x * sx, y * sy, width * sx, height * sy),
                    radius * sy,
                    color,
                );
            };
            rect(0., 0., 263., 112., 8., base);
            let pane = if choice == Preview::Activity {
                96.
            } else {
                86.
            };
            let width = 257. - pane;
            rect(pane, 5.5, width, 101., 5.5, edge);
            rect(pane + 0.5, 6., width - 1., 100., 5., t.background);
            for (i, length) in [0.50, 0.73, 0.58].into_iter().enumerate() {
                rect(
                    pane + 7.5,
                    13. + 7. * i as f32,
                    width * length,
                    3.,
                    1.5,
                    if i == 0 { text } else { ink.alpha(0.12) },
                );
            }
            rect(pane + 7., 89.5, width - 14., 10., 4.5, edge);
            rect(pane + 7.5, 90., width - 15., 9., 4., t.background);

            match choice {
                Preview::Classic | Preview::Activity => {
                    let rail = choice == Preview::Activity;
                    let (x, y) = if rail {
                        rect(19., 5.5, 1., 101., 0., line);
                        for y in [9., 20.5, 32., 43.5, 76., 87.5, 99.] {
                            rect(7., y, 7., 7., 2., line);
                        }
                        rect(12.5, 74.5, 3., 3., 1.5, Color::hex(0xff9238));
                        (24., 9.)
                    } else {
                        rect(6., 7., 36., 11., 2.5, edge);
                        rect(9., 10., 5., 5., 1.5, text);
                        rect(17., 11., 14., 3., 1.5, text);
                        for (x, y) in [(34., 11.), (35.5, 12.), (37., 11.)] {
                            rect(x, y, 1.6, 1.6, 0.8, text);
                        }
                        rect(54., 10., 5., 5., 1.5, line);
                        (6., 25.)
                    };
                    for x in [pane - 23., pane - 13.] {
                        rect(x, 10., 5., 5., 1.5, text);
                    }
                    rect(x, y, 5., 5., 1.5, text);
                    rect(x + 8., y + 1., 21., 3., 1.5, text);
                    for (i, width) in [37., 32., 27., 29., 37., 30., 34., 27.]
                        .into_iter()
                        .enumerate()
                    {
                        let top = y + 11. + 9. * i as f32;
                        if top > 100. {
                            break;
                        }
                        let folder = matches!(i, 0 | 3 | 5 | 7);
                        let left = x + if folder { 6. } else { 15. };
                        if i == 1 {
                            rect(x, top - 1.5, pane - x - 5., 8., 2., edge);
                        }
                        rect(
                            left,
                            top,
                            5.,
                            5.,
                            1.3,
                            if folder { t.accent.alpha(0.55) } else { text },
                        );
                        rect(left + 8., top + 1., width, 3., 1.5, line);
                    }
                }
                Preview::Flat | Preview::Grouped => {
                    let grouped = choice == Preview::Grouped;
                    let colors = [0xed8f9b, 0x96b87b, 0xd2aa70, 0x64b6ec, 0xc5a0f1];
                    if grouped {
                        for (y, w) in [(8., 19.), (54., 26.)] {
                            rect(6., y, 4., 4., 2., t.success);
                            rect(14., y + 0.5, w, 3., 1.5, text);
                        }
                    }
                    for (i, color) in colors.into_iter().enumerate() {
                        let y = if grouped {
                            [19., 29., 39., 65., 75.][i]
                        } else {
                            9. + i as f32 * 12.
                        };
                        rect(9., y, 6., 5., 1., Color::hex(color));
                        rect(18., y + 1., [25., 34., 26., 30., 33.][i], 3., 1.5, line);
                        if !grouped {
                            rect(60., y + 1., if i > 2 { 19. } else { 13. }, 3., 1.5, line);
                        }
                    }
                }
            }
        });
}
