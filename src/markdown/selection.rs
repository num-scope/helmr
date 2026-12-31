use super::{Span, styled};
use crate::design::{self as d, Typography, radius};
use crate::state::QuoteSource;
use cpui::{Align, IconName, Id, Key, Place, Rect, Side, Ui};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Selection {
    ui_font: String,
    chat_font: String,
    pub(crate) enabled: bool,
    pub(crate) picked: Option<(String, (usize, usize))>,
    paragraph: usize,
    matching: bool,
    flash: Option<Flash>,
    pub(crate) reveal_y: Option<f32>,
    session: String,
    drag: Option<(Id, (f32, f32))>,
    popup: Option<Popup>,
}

struct Popup {
    id: Id,
    text: String,
    position: (usize, usize),
    anchor: Rect,
    panel: Rect,
}

struct Flash {
    source: QuoteSource,
    text: String,
    until: Duration,
    reveal: Reveal,
}

enum Reveal {
    Row,
    Paragraph,
    Done,
}

impl Selection {
    pub(crate) fn reveal(&mut self, ui: &mut Ui, source: QuoteSource, text: String) {
        let duration = Duration::from_secs(2);
        self.flash = Some(Flash {
            source,
            text,
            until: ui.elapsed() + duration,
            reveal: Reveal::Row,
        });
        self.popup = None;
        ui.request_repaint_after(duration);
    }

    pub(crate) fn message(&mut self, id: &str) {
        self.paragraph = 0;
        self.matching = self.flash.as_ref().is_some_and(|f| f.source.item == id);
    }

    pub(crate) fn prompt(&self) -> Option<&str> {
        let flash = self.flash.as_ref()?;
        (self.matching && flash.source.position.is_none()).then_some(flash.text.as_str())
    }

    fn highlight(&mut self, runs: &[Span], plain: &str) -> Option<Range<usize>> {
        let index = self.paragraph;
        self.paragraph += 1;
        if !self.matching {
            return None;
        }
        let flash = self.flash.as_mut()?;
        if flash.source.position.is_some_and(|(p, _)| p != index) {
            return None;
        }
        let rendered;
        let text = if runs.is_empty() {
            plain
        } else {
            rendered = runs.iter().map(Span::display).collect::<String>();
            &rendered
        };
        let start = flash
            .source
            .position
            .map(|(_, offset)| offset)
            .filter(|&offset| {
                text.get(offset..)
                    .is_some_and(|s| s.starts_with(&flash.text))
            })
            .or_else(|| text.find(&flash.text))?;
        flash.source.position = Some((index, start));
        Some(start..start + flash.text.len())
    }

    pub(crate) fn begin(
        &mut self,
        ui: &Ui,
        key: &str,
        settings: &crate::workspace::Settings,
        can_quote: bool,
    ) {
        let input = ui.input();
        if self.session != key || self.flash.as_ref().is_some_and(|f| ui.elapsed() >= f.until) {
            self.flash = None;
        }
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

#[derive(Clone)]
enum Hit {
    Link(String),
    Quote(String, usize),
    Line(f32),
}

enum Probe {
    Link((f32, f32)),
    Drag((f32, f32), (f32, f32)),
    Line(usize),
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
        styled(ui, runs, self, None)
    }

    pub(super) fn show<'a>(
        self,
        ui: &mut Ui,
        runs: &'a [Span],
        plain: &str,
        selection: &mut Selection,
    ) -> Option<&'a Span> {
        let paragraph = selection.paragraph;
        let mark = selection.highlight(runs, plain);
        let (link, response) = if let Some(range) = &mark {
            if runs.is_empty() {
                let span = Span {
                    text: plain.into(),
                    ..Default::default()
                };
                (None, styled(ui, &[span], self, Some(range)).1)
            } else {
                styled(ui, runs, self, Some(range))
            }
        } else {
            self.draw(ui, runs, plain)
        };
        let id = response.id();
        let rect = response.rect();
        if let Some(range) = mark
            && let Some(flash) = &mut selection.flash
            && !matches!(flash.reveal, Reveal::Done)
        {
            // The first response can still refer to the layout before set_top_row.
            if matches!(flash.reveal, Reveal::Row) {
                flash.reveal = Reveal::Paragraph;
            } else if rect.h > 0. {
                flash.reveal = Reveal::Done;
                let mut y = rect.y;
                let first = range.start + flash.text.chars().next().map_or(0, char::len_utf8);
                if range.start > 0
                    && rect.h > 4. * self.style.line as f32
                    && let Some(Hit::Line(offset)) = self.replay(
                        (ui.theme(), ui.scale_factor()),
                        selection,
                        rect,
                        (runs, plain),
                        Probe::Line(first),
                    )
                {
                    y += offset;
                }
                selection.reveal_y = Some(y);
            }
            ui.request_repaint();
        }
        if response.hovered() && !ui.input().down && !self.mono {
            self.link_tooltip(ui, selection, &response, runs);
        }
        if !selection.enabled {
            return link;
        }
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
                && let Some(Hit::Quote(text, offset)) = self.replay(
                    (ui.theme(), ui.scale_factor()),
                    selection,
                    rect,
                    (runs, plain),
                    Probe::Drag(start, end),
                )
                && !text.trim().is_empty()
            {
                let x = ((start.0 + end.0) / 2.).clamp(0., rect.w);
                let y = (start.1.min(end.1).max(0.) / line).floor() * line;
                selection.popup = Some(Popup {
                    id,
                    text,
                    position: (paragraph, offset),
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
                selection.picked = selection.popup.take().map(|p| (p.text, p.position));
            }
        }
        link
    }

    fn link_tooltip(
        self,
        ui: &mut Ui,
        selection: &Selection,
        response: &cpui::Response,
        runs: &[Span],
    ) {
        let Some((x, y)) = ui.pointer() else { return };
        if !runs
            .iter()
            .any(|run| run.link.as_deref().is_some_and(crate::media::http))
        {
            return;
        }
        // Only probe a stationary pointer. Streaming can replace the text at the same position.
        let rect = response.rect();
        let point = (x - rect.x, y - rect.y);
        let key = (
            response.id(),
            point.0.to_bits(),
            point.1.to_bits(),
            rect.w.to_bits(),
        );
        let now = ui.elapsed();
        let due = ui.local(("link-delay", key), || now + Duration::from_millis(200));
        if now < due {
            ui.request_repaint_after(due - now);
            return;
        }
        let mut content = DefaultHasher::new();
        for run in runs {
            (&run.text, &run.link, run.bold, run.italic, run.code).hash(&mut content);
        }
        let frame = (ui.theme(), ui.scale_factor());
        let hit = ui.local(("link-url", key, self.style.size, content.finish()), || {
            self.replay(frame, selection, rect, (runs, ""), Probe::Link(point))
        });
        if let Some(Hit::Link(target)) = hit
            && crate::media::http(&target)
        {
            ui.tooltip(response, target);
        }
    }

    // CPUI exposes clicked links but not hovered runs or selected label ranges.
    // Replay a click or drag with the same fonts and wrap width. This only draws
    // the label, so it neither follows links nor touches the system clipboard.
    fn replay(
        self,
        (theme, scale): (cpui::Theme, f32),
        selection: &Selection,
        rect: Rect,
        (runs, plain): (&[Span], &str),
        probe: Probe,
    ) -> Option<Hit> {
        struct Paragraph {
            label: Label,
            runs: Vec<Span>,
            plain: String,
            rect: Rect,
            start: (f32, f32),
            target: Option<String>,
            height: f32,
        }
        impl cpui::App for Paragraph {
            fn ui(&mut self, ui: &mut Ui) {
                ui.column()
                    .absolute()
                    .left(2. - self.start.0)
                    .top(2. - self.start.1)
                    .w(self.rect.w)
                    .h(self.rect.h)
                    .font(d::CHAT_FONT)
                    .children(|ui| {
                        let (link, response) = self.label.draw(ui, &self.runs, &self.plain);
                        self.height = response.rect().h;
                        if let Some(span) = link {
                            self.target = span.link.clone();
                        }
                    });
            }
        }
        let fonts = d::fonts(&selection.ui_font, &selection.chat_font);
        let mut surface = cpui::Offscreen::with_fonts(6., 6., scale, &fonts)
            .ok()?
            .with_threads(1);
        let fallback = if runs.is_empty() {
            plain.to_owned()
        } else {
            String::new()
        };
        let mut app = Paragraph {
            label: self,
            runs: runs.to_vec(),
            plain: fallback,
            rect,
            start: match probe {
                Probe::Link(point) | Probe::Drag(point, _) => point,
                Probe::Line(_) => (0., 0.),
            },
            target: None,
            height: 0.,
        };
        let mut ctx = cpui::Context::new(theme);
        if let Probe::Line(mut offset) = probe {
            // Measure through the first quoted character at the current wrap width.
            if runs.is_empty() {
                app.plain.truncate(offset);
            } else {
                for (i, run) in runs.iter().enumerate() {
                    let len = run.display().len();
                    if offset <= len {
                        app.runs.truncate(i + 1);
                        if !run.image {
                            app.runs[i].text.truncate(offset);
                        }
                        break;
                    }
                    offset -= len;
                }
            }
            ctx.frame(&mut surface, &mut app);
            ctx.frame(&mut surface, &mut app);
            return Some(Hit::Line((app.height - self.style.line as f32).max(0.)));
        }
        ctx.input.pointer = Some((2., 2.));
        ctx.frame(&mut surface, &mut app);
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut surface, &mut app);
        let Probe::Drag(start, end) = probe else {
            ctx.input.down = false;
            ctx.input.released = true;
            ctx.frame(&mut surface, &mut app);
            return app.target.map(Hit::Link);
        };
        ctx.input.pointer = Some((2. + end.0 - start.0, 2. + end.1 - start.1));
        ctx.input.keys.push(Key::Copy);
        let mut text = ctx.frame(&mut surface, &mut app).clipboard?;
        // Extend the same drag to the beginning to disambiguate repeated text.
        ctx.input.pointer = Some((-rect.w, -rect.h));
        ctx.input.keys.push(Key::Copy);
        let mut prefix = ctx
            .frame(&mut surface, &mut app)
            .clipboard
            .unwrap_or_default();
        // Keep the display font's private glyphs out of quoted messages.
        for icon in runs.iter().filter_map(|s| s.icon) {
            for s in [&mut text, &mut prefix] {
                if s.contains(icon) {
                    *s = s.replace(&format!("{icon}\u{a0}"), "").replace(icon, "");
                }
            }
        }
        let line = self.style.line as f32;
        let backwards = ((end.1 / line).floor(), end.0) < ((start.1 / line).floor(), start.0);
        let offset = if backwards {
            prefix.len().saturating_sub(text.len())
        } else {
            prefix.len()
        };
        Some(Hit::Quote(text, offset))
    }
}
