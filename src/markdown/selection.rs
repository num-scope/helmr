use super::{Span, styled};
use crate::design::{self as d, Typography, radius};
use cpui::{Align, IconName, Id, Key, Place, Rect, Side, Ui};

#[derive(Default)]
pub(crate) struct Selection {
    ui_font: String,
    chat_font: String,
    pub(crate) enabled: bool,
    pub(crate) picked: Option<String>,
    session: String,
    drag: Option<(Id, (f32, f32))>,
    popup: Option<Popup>,
}

struct Popup {
    id: Id,
    text: String,
    anchor: Rect,
    panel: Rect,
}

impl Selection {
    pub(crate) fn begin(
        &mut self,
        ui: &Ui,
        key: &str,
        settings: &crate::workspace::Settings,
        can_quote: bool,
    ) {
        let input = ui.input();
        if !can_quote
            || self.session != key
            || self.ui_font != settings.ui_font
            || self.chat_font != settings.chat_font
            || input.secondary
            || input.scroll != 0.
            || input.scroll_x != 0.
            || !input.keys.is_empty()
            || !input.text.is_empty()
            || (input.pressed
                && !self
                    .popup
                    .as_ref()
                    .is_some_and(|p| input.pointer.is_some_and(|(x, y)| p.panel.contains(x, y))))
        {
            self.drag = None;
            self.popup = None;
            key.clone_into(&mut self.session);
            self.ui_font.clone_from(&settings.ui_font);
            self.chat_font.clone_from(&settings.chat_font);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Label {
    pub style: d::TypeStyle,
    pub strong: bool,
    pub mono: bool,
    pub align: Align,
    pub fill: bool,
}

impl Label {
    fn draw<'a>(
        self,
        ui: &mut Ui,
        runs: &'a [Span],
        plain: &str,
    ) -> (Option<&'a Span>, cpui::Response) {
        if self.mono && runs.is_empty() {
            let text = if plain.is_empty() { " " } else { plain };
            return (
                None,
                ui.text(text)
                    .w_fill()
                    .mono()
                    .type_style(self.style)
                    .selectable()
                    .response(),
            );
        }
        styled(
            ui,
            runs,
            self.style,
            self.strong,
            self.mono,
            self.align,
            self.fill,
        )
    }

    pub(super) fn show<'a>(
        self,
        ui: &mut Ui,
        runs: &'a [Span],
        plain: &str,
        selection: &mut Selection,
    ) -> Option<&'a Span> {
        let (link, response) = self.draw(ui, runs, plain);
        if !selection.enabled {
            return link;
        }
        let id = response.id();
        let rect = response.rect();
        let input = ui.input();
        if response.pressed()
            && input.pressed
            && let Some((x, y)) = input.pointer
        {
            selection.drag = Some((id, (x - rect.x, y - rect.y)));
        }
        if response.released()
            && input.released
            && let Some((_, start)) = selection.drag.take_if(|(owner, _)| *owner == id)
            && let Some((x, y)) = input.pointer
        {
            let end = (x - rect.x, y - rect.y);
            let line = self.style.line as f32;
            if (end.0 - start.0).hypot(end.1 - start.1) >= 3.
                && let Some(text) = self.selected(ui, selection, rect, (runs, plain), start, end)
                && !text.trim().is_empty()
            {
                let x = ((start.0 + end.0) / 2.).clamp(0., rect.w);
                let y = (start.1.min(end.1).max(0.) / line).floor() * line;
                selection.popup = Some(Popup {
                    id,
                    text,
                    anchor: Rect::new(x, y, 0., line),
                    panel: Rect::default(),
                });
            }
        }
        if let Some(popup) = selection.popup.as_mut().filter(|p| p.id == id) {
            let mut anchor = popup.anchor;
            anchor.x += rect.x;
            anchor.y += rect.y;
            let t = ui.theme();
            let (clicked, panel) = ui
                .overlay_for(
                    &response,
                    Place::Anchored {
                        anchor,
                        side: Side::Top,
                        align: Align::Center,
                    },
                )
                .bg(t.surface)
                .border(1, t.border)
                .rounded(radius::ROW)
                .shadow_md()
                .p(2)
                .children_with_response(|ui| {
                    ui.button(tr!("quote-selection"))
                        .icon(IconName::Quote)
                        .small()
                        .ghost()
                        .clicked()
                });
            popup.panel = panel.rect();
            if clicked {
                selection.picked = selection.popup.take().map(|p| p.text);
            }
        }
        link
    }

    // CPUI only exposes selection ranges for inputs. Replay the drag on this
    // label in a tiny offscreen frame, using its real fonts, runs and wrap width.
    // FrameOutput stays in memory and never touches the system clipboard.
    fn selected(
        self,
        ui: &Ui,
        selection: &Selection,
        rect: Rect,
        (runs, plain): (&[Span], &str),
        start: (f32, f32),
        end: (f32, f32),
    ) -> Option<String> {
        struct Paragraph(Label, Vec<Span>, String, Rect, (f32, f32));
        impl cpui::App for Paragraph {
            fn ui(&mut self, ui: &mut Ui) {
                let Self(label, runs, plain, rect, start) = self;
                ui.column()
                    .absolute()
                    .left(2. - start.0)
                    .top(2. - start.1)
                    .w(rect.w)
                    .h(rect.h)
                    .font(d::CHAT_FONT)
                    .children(|ui| {
                        label.draw(ui, runs, plain);
                    });
            }
        }
        let fonts = d::fonts(&selection.ui_font, &selection.chat_font);
        let mut surface = cpui::Offscreen::with_fonts(6., 6., ui.scale_factor(), &fonts)
            .ok()?
            .with_threads(1);
        let fallback = if runs.is_empty() {
            plain.to_owned()
        } else {
            String::new()
        };
        let mut app = Paragraph(self, runs.to_vec(), fallback, rect, start);
        let mut ctx = cpui::Context::new(ui.theme());
        ctx.input.pointer = Some((2., 2.));
        ctx.frame(&mut surface, &mut app);
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut surface, &mut app);
        ctx.input.pointer = Some((2. + end.0 - start.0, 2. + end.1 - start.1));
        ctx.input.keys.push(Key::Copy);
        ctx.frame(&mut surface, &mut app).clipboard
    }
}
