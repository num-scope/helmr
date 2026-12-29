use super::{Span, prototype, styled, visual};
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

pub(super) fn code(
    ui: &mut Ui,
    label: &str,
    text: &str,
    runs: &[Span],
    style: d::TypeStyle,
    complete: bool,
    media: &mut Media,
) {
    let t = ui.theme();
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
                            "展开代码块"
                        } else {
                            "折叠代码块"
                        },
                    ) {
                        view.collapsed = !view.collapsed;
                    }
                    let name = if label.is_empty() { "text" } else { label };
                    ui.text(if view.collapsed {
                        format!("{name} · {} 行", body.lines().count())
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
                            ui.toggle(&mut view.numbers, "行号")
                                .small()
                                .icon(Icon::ListOrdered)
                                .icon_only()
                                .tooltip("显示行号");
                            ui.toggle(&mut view.wrap, "自动换行")
                                .small()
                                .icon(Icon::ReturnKey)
                                .icon_only()
                                .tooltip("自动换行");
                        }
                        if let Preview::Ready(graphic) = &graphic
                            && icon(ui, Icon::Expand, "放大预览")
                        {
                            media.enlarge(ui, name, &graphic.bitmap);
                        }
                        if (html || diagram.is_some())
                            && !failed
                            && complete
                            && ui
                                .button(if view.preview {
                                    "源码"
                                } else if html {
                                    "静态预览"
                                } else {
                                    "预览"
                                })
                                .icon(if view.preview { Icon::Code } else { Icon::Eye })
                                .small()
                                .ghost()
                                .clicked()
                        {
                            view.preview = !view.preview;
                        }
                    }
                    if icon(ui, Icon::Copy, "复制代码") {
                        ui.copy_text(text);
                        ui.toast("已复制代码");
                    }
                });
            ui.local_mut(("code", complete), View::default, |v| *v = view);
            if view.collapsed {
                return;
            }
            if view.preview && html {
                let sketch = ui.local(("sketch", text), || {
                    std::rc::Rc::new(prototype::Prototype::parse(text))
                });
                sketch.show(ui);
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
                                ui.image(&graphic.bitmap)
                                    .size(graphic.width * scale, graphic.height * scale)
                                    .alt(label);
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
                                ui.spinner().size(d::ICON).aria_label("正在绘制图表");
                            });
                        return;
                    }
                    Preview::Unavailable => {
                        ui.text("无法预览，已显示源码")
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
                    let draw = |ui: &mut Ui| {
                        if view.wrap {
                            source(ui, body, runs, style, view.numbers);
                        } else {
                            let cols = body
                                .lines()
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
                                .min(1400);
                            let gutter = if view.numbers { 64. } else { 0. };
                            let width = (cols as f32 * style.size as f32 * 0.63 + 8. + gutter)
                                .max(ui.available_width());
                            ui.scroll().flex_row().w_fill().children(|ui| {
                                ui.column()
                                    .w(width)
                                    .children(|ui| source(ui, body, runs, style, view.numbers));
                            });
                        }
                    };
                    if matches!(label, "输出" | "错误输出" | "参数" | "命令") {
                        let scroll = ui.scroll().w_fill().max_h(272);
                        if matches!(label, "输出" | "错误输出") {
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

fn draw(ui: &mut Ui, text: &str, spans: &[Span], style: d::TypeStyle) {
    if spans.is_empty() {
        ui.text(if text.is_empty() { " " } else { text })
            .w_fill()
            .mono()
            .type_style(style)
            .selectable();
    } else {
        styled(ui, spans, style, false, true, Align::Start, true);
    }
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

fn source(ui: &mut Ui, body: &str, runs: &[Span], style: d::TypeStyle, numbers: bool) {
    if !numbers {
        draw(ui, body, runs, style);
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
                draw(ui, line, lines.get(i).map_or(&[], Vec::as_slice), style);
            });
    }
}
