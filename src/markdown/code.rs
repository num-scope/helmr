use super::{
    Span,
    selection::{Label, Selection},
    visual,
};
use crate::{
    design::{self as d, Typography, radius, space},
    icon,
    media::Media,
};
use cpui::{Align, IconName as Icon, Ui};
use visual::Preview;

#[derive(Default, Clone, Copy)]
struct View {
    collapsed: bool,
    wrap: bool,
    numbers: bool,
    preview: bool,
}

use super::Code;

pub(super) fn code(
    ui: &mut Ui,
    kind: Code<'_>,
    text: &str,
    highlight: Option<&super::Highlight>,
    style: d::TypeStyle,
    media: &mut Media,
) {
    let t = ui.theme();
    let (label, complete) = match kind {
        Code::Fence(label, complete) => (label, complete),
        Code::Arguments => (tr!("arguments"), false),
        Code::Command => (tr!("command"), false),
        Code::Output => (tr!("output"), false),
        Code::Error => (tr!("error-output"), false),
    };
    let lang = label.to_ascii_lowercase();
    let html = matches!(lang.as_str(), "html" | "htm");
    let diagram = match lang.as_str() {
        "mermaid" | "mmd" => Some(visual::Kind::Mermaid),
        "svg" => Some(visual::Kind::Svg),
        "math" | "latex" | "tex" => Some(visual::Kind::Math { display: true }),
        _ => None,
    };
    let body = text.trim_end_matches('\n');
    ui.column()
        .w_fill()
        .bg(t.muted)
        .rounded(radius::PANEL)
        .px(space::MD)
        .py(space::SM)
        .gap(space::SM)
        .children(|ui| {
            let mut view = ui.local(("code", complete), || View {
                preview: complete && diagram.is_some(),
                ..View::default()
            });
            let graphic = if view.preview
                && !view.collapsed
                && let Some(kind) = diagram
            {
                visual::request(ui, kind, text, style.size)
            } else {
                Preview::Pending
            };
            let failed = matches!(graphic, Preview::Unavailable);
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::XS)
                .children(|ui| {
                    if icon(
                        ui,
                        if view.collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        if view.collapsed {
                            tr!("expand-code-block")
                        } else {
                            tr!("collapse-code-block")
                        },
                    ) {
                        view.collapsed = !view.collapsed;
                    }
                    let name = if label.is_empty() { "text" } else { label };
                    ui.text(if view.collapsed {
                        tr!("code-lines", name = name, count = body.lines().count())
                    } else {
                        name.into()
                    })
                    .w_fill()
                    .truncate()
                    .mono()
                    .muted()
                    .type_style(d::CAPTION);
                    if !view.collapsed {
                        if !view.preview || failed {
                            ui.toggle(&mut view.numbers, tr!("line-numbers"))
                                .small()
                                .icon(Icon::ListOrdered)
                                .icon_only()
                                .tooltip(tr!("show-line-numbers"));
                            ui.toggle(&mut view.wrap, tr!("wrap-lines"))
                                .small()
                                .icon(Icon::ReturnKey)
                                .icon_only()
                                .tooltip(tr!("wrap-lines"));
                        }
                        if html
                            && complete
                            && ui
                                .button(tr!("browser-preview"))
                                .icon(Icon::Globe)
                                .small()
                                .ghost()
                                .tooltip(tr!("open-in-default-browser"))
                                .clicked()
                        {
                            media.preview_html(ui, text);
                        }
                        if diagram.is_some()
                            && !failed
                            && complete
                            && ui
                                .button(if view.preview {
                                    tr!("source")
                                } else {
                                    tr!("preview")
                                })
                                .icon(if view.preview { Icon::Code } else { Icon::Eye })
                                .small()
                                .ghost()
                                .clicked()
                        {
                            view.preview = !view.preview;
                        }
                    }
                    if complete
                        && media.can_delegate
                        && d::Glyph::Bot.button(ui, tr!("delegate-code"))
                    {
                        media.task_quote = Some(text.to_owned());
                    }
                    if icon(ui, Icon::Copy, tr!("copy-code")) {
                        ui.copy_text(text);
                        ui.toast(tr!("code-copied"));
                    }
                });
            ui.local_mut(("code", complete), View::default, |v| *v = view);
            if view.collapsed {
                return;
            }
            if view.preview {
                match graphic {
                    Preview::Ready(graphic) => {
                        let scale = (ui.available_width().max(1.) / graphic.width)
                            .min(520. / graphic.height)
                            .min(1.);
                        ui.row()
                            .w_fill()
                            .justify_center()
                            .py(space::SM)
                            .children(|ui| {
                                media.graphic(
                                    ui,
                                    label,
                                    &graphic.bitmap,
                                    graphic.width * scale,
                                    graphic.height * scale,
                                );
                            });
                        return;
                    }
                    Preview::Pending => {
                        ui.row()
                            .w_fill()
                            .h(64)
                            .justify_center()
                            .items_center()
                            .children(|ui| {
                                d::spinner(ui, d::ICON, tr!("rendering-diagram"));
                            });
                        return;
                    }
                    Preview::Unavailable => {
                        ui.text(tr!("preview-unavailable"))
                            .type_style(d::CAPTION)
                            .muted();
                    }
                }
            }
            ui.column()
                .w_fill()
                .px(space::XS)
                .pb(space::XS)
                .children(|ui| {
                    let runs = highlight.map_or(&[][..], |h| {
                        let language = match kind {
                            Code::Command => "sh",
                            Code::Arguments => "json",
                            _ => &lang,
                        };
                        h.get(ui, language, body, std::convert::identity)
                            .map_or(&[], Vec::as_slice)
                    });
                    let mut draw = |ui: &mut Ui| {
                        if view.wrap {
                            source(ui, body, runs, style, view.numbers, &mut media.selection);
                        } else {
                            let cols = ui.local(("columns", body), || {
                                body.lines()
                                    .map(|line| {
                                        line.chars()
                                            .map(|c| {
                                                if c == '\t' {
                                                    4
                                                } else if c.is_ascii() {
                                                    1
                                                } else {
                                                    2
                                                }
                                            })
                                            .sum::<usize>()
                                    })
                                    .max()
                                    .unwrap_or_default()
                                    .min(1400)
                            });
                            let gutter = if view.numbers { 64. } else { 0. };
                            let width = (cols as f32 * style.size as f32 * 0.63 + 8. + gutter)
                                .max(ui.available_width());
                            ui.scroll().flex_row().w_fill().children(|ui| {
                                ui.column().w(width).children(|ui| {
                                    source(
                                        ui,
                                        body,
                                        runs,
                                        style,
                                        view.numbers,
                                        &mut media.selection,
                                    )
                                });
                            });
                        }
                    };
                    if !matches!(kind, Code::Fence(..)) {
                        let scroll = ui.scroll().w_fill().max_h(272);
                        if matches!(kind, Code::Output | Code::Error) {
                            scroll.stick_to_end().children(draw);
                        } else {
                            scroll.children(draw);
                        }
                    } else {
                        draw(ui);
                    }
                });
        });
}

fn draw(ui: &mut Ui, text: &str, spans: &[Span], style: d::TypeStyle, selection: &mut Selection) {
    let label = Label {
        style,
        strong: false,
        mono: true,
        align: Align::Start,
        fill: true,
    };
    label.show(ui, spans, text, selection);
}

pub(super) fn split_lines(runs: &[Span]) -> Vec<Vec<Span>> {
    let mut lines = vec![Vec::new()];
    for span in runs {
        for part in span.text.split_inclusive('\n') {
            let s = part.trim_end_matches(['\r', '\n']);
            if !s.is_empty() {
                lines.last_mut().unwrap().push(Span {
                    text: s.to_owned(),
                    color: span.color,
                    ..Default::default()
                });
            }
            if part.ends_with('\n') {
                lines.push(Vec::new());
            }
        }
    }
    lines
}

fn source(
    ui: &mut Ui,
    body: &str,
    runs: &[Span],
    style: d::TypeStyle,
    numbers: bool,
    selection: &mut Selection,
) {
    if !numbers {
        draw(ui, body, runs, style, selection);
        return;
    }
    let lines = ui.local(
        ("lines", body, ui.theme().is_dark(), runs.is_empty()),
        || std::rc::Rc::new(split_lines(runs)),
    );
    let digits = body.lines().count().to_string().len().max(2);
    let gutter = (digits as i32 * style.size * 2 / 3) + space::XS;
    for (i, line) in body.lines().enumerate() {
        ui.row()
            .w_fill()
            .items_start()
            .gap(space::MD)
            .children(|ui| {
                ui.text(i + 1)
                    .w(gutter)
                    .mono()
                    .type_style(style)
                    .text_align(Align::End)
                    .muted();
                draw(
                    ui,
                    line,
                    lines.get(i).map_or(&[], Vec::as_slice),
                    style,
                    selection,
                );
            });
    }
}
