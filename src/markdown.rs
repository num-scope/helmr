pub(crate) mod prototype;
use crate::design::{self as d, Typography, radius, space};
use crate::media::Media;
use cpui::{Align, Color, IconName as Icon, Ui};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::sync::OnceLock;
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};

#[derive(Default, Clone)]
struct Span {
    text: String,
    code: bool,
    bold: bool,
    italic: bool,
    strike: bool,
    link: Option<String>,
    color: Option<Color>,
    marker: bool,
    image: bool,
}
enum Block {
    Para {
        runs: Vec<Span>,
        heading: u8,
        quote: bool,
        list_depth: usize,
    },
    Code {
        lang: String,
        source: String,
        runs: Vec<Span>,
    },
    Table(Vec<Vec<Vec<Span>>>, Vec<Alignment>),
    Attachment {
        src: String,
        alt: String,
        image: bool,
    },
    Formula(String),
    Rule,
}
pub struct Document(Vec<Block>);

fn syntax(lang: &str, source: &str, dark: bool) -> Vec<Span> {
    if matches!(lang, "diff" | "patch") {
        return source
            .split_inclusive('\n')
            .map(|line| {
                let color = match line.as_bytes().first() {
                    Some(b'+') => Some(if dark { 0x85d9a4 } else { 0x11793b }),
                    Some(b'-') => Some(if dark { 0xff9c9c } else { 0xb42632 }),
                    Some(b'@') => Some(if dark { 0x96bdff } else { 0x145caf }),
                    _ => None,
                };
                Span {
                    text: line.into(),
                    color: color.map(Color::hex),
                    ..Default::default()
                }
            })
            .collect();
    }
    if lang.is_empty() || source.len() > 32000 {
        return vec![];
    }
    static THEMES: OnceLock<ThemeSet> = OnceLock::new();
    static SYNTAX: OnceLock<SyntaxSet> = OnceLock::new();
    let syntax = SYNTAX.get_or_init(SyntaxSet::load_defaults_newlines);
    let Some(kind) = syntax.find_syntax_by_token(lang) else {
        return vec![];
    };
    let set = THEMES.get_or_init(ThemeSet::load_defaults);
    let theme = &set.themes[if dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    }];
    let mut hl = HighlightLines::new(kind, theme);
    let mut runs = vec![];
    for line in source.split_inclusive('\n') {
        let Ok(pieces) = hl.highlight_line(line, syntax) else {
            return vec![];
        };
        for (style, text) in pieces {
            let c = style.foreground;
            runs.push(Span {
                text: text.into(),
                color: Some(Color::hex(u32::from_be_bytes([0, c.r, c.g, c.b]))),
                ..Default::default()
            });
        }
    }
    runs
}

impl Document {
    pub fn parse(text: &str, dark: bool, highlight: bool) -> Self {
        let prefix = text
            .trim_start()
            .get(..15)
            .unwrap_or(text.trim_start())
            .to_ascii_lowercase();
        if prefix.starts_with("<!doctype html")
            || prefix.starts_with("<html>")
            || prefix.starts_with("<html ")
        {
            return Self(vec![Block::Code {
                lang: "html".into(),
                source: text.to_owned(),
                runs: if highlight {
                    syntax("html", text.trim_end_matches('\n'), dark)
                } else {
                    vec![]
                },
            }]);
        }
        let mut blocks = vec![];
        let mut runs = Vec::new();
        let mut style = Span::default();
        let mut stack = Vec::new();
        let mut alignments = Vec::new();
        let mut image = None::<(String, String)>;
        let mut heading = 0;
        let mut quote = 0usize;
        let mut lists: Vec<Option<u64>> = vec![];
        let mut table: Vec<Vec<Vec<Span>>> = vec![];
        let mut language = None;
        let mut source = String::new();
        let events = Parser::new_ext(
            text,
            Options::ENABLE_TABLES
                | Options::ENABLE_STRIKETHROUGH
                | Options::ENABLE_TASKLISTS
                | Options::ENABLE_FOOTNOTES
                | Options::ENABLE_MATH,
        );
        for event in events {
            macro_rules! flush {
                () => {
                    if runs.len() == 1
                        && is_file_link(&runs[0])
                        && heading == 0
                        && quote == 0
                        && lists.is_empty()
                    {
                        let span: Span = runs.pop().unwrap();
                        blocks.push(Block::Attachment {
                            src: span.link.unwrap(),
                            alt: span.text,
                            image: false,
                        });
                    } else if !runs.is_empty() {
                        blocks.push(Block::Para {
                            runs: std::mem::take(&mut runs),
                            heading,
                            quote: quote > 0,
                            list_depth: lists.len(),
                        });
                    }
                };
            }
            if let Some((src, alt)) = image.as_mut() {
                match event {
                    Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                    Event::End(TagEnd::Image) => {
                        if !table.is_empty() {
                            runs.push(Span {
                                text: if alt.is_empty() {
                                    "图片".into()
                                } else {
                                    alt.clone()
                                },
                                link: Some(src.clone()),
                                image: true,
                                ..Default::default()
                            });
                        } else {
                            flush!();
                            blocks.push(Block::Attachment {
                                src: std::mem::take(src),
                                alt: std::mem::take(alt),
                                image: true,
                            });
                        }
                        image = None;
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(tag) => match tag {
                    Tag::Heading { level, .. } => {
                        flush!();
                        heading = level as u8;
                    }
                    Tag::BlockQuote(_) => {
                        flush!();
                        quote += 1;
                    }
                    Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } => {
                        stack.push(style.clone());
                        match tag {
                            Tag::Strong => style.bold = true,
                            Tag::Emphasis => style.italic = true,
                            Tag::Strikethrough => style.strike = true,
                            Tag::Link { dest_url, .. } => style.link = Some(dest_url.into_string()),
                            _ => unreachable!(),
                        }
                    }
                    Tag::Image { dest_url, .. } => {
                        image = Some((dest_url.into_string(), String::new()))
                    }
                    Tag::Table(align) => {
                        flush!();
                        alignments = align;
                    }
                    Tag::HtmlBlock => {
                        flush!();
                        language = Some("html".into());
                    }
                    Tag::FootnoteDefinition(label) => {
                        flush!();
                        runs.push(Span {
                            text: format!("[{label}] "),
                            bold: true,
                            ..Default::default()
                        });
                    }
                    Tag::List(n) => {
                        flush!();
                        lists.push(n);
                    }
                    Tag::Item => {
                        let prefix = if let Some(Some(n)) = lists.last_mut() {
                            let label = format!("{n}.  ");
                            *n += 1;
                            label
                        } else {
                            "•  ".into()
                        };
                        runs.push(Span {
                            text: prefix.trim_end().into(),
                            marker: true,
                            ..Default::default()
                        });
                    }
                    Tag::CodeBlock(kind) => {
                        flush!();
                        language = Some(match kind {
                            CodeBlockKind::Indented => String::new(),
                            CodeBlockKind::Fenced(s) => {
                                s.split_whitespace().next().unwrap_or("").to_owned()
                            }
                        });
                    }
                    Tag::TableHead | Tag::TableRow => table.push(vec![]),
                    _ => {}
                },
                Event::End(tag) => match tag {
                    TagEnd::Paragraph | TagEnd::Item => {
                        flush!();
                    }
                    TagEnd::Heading(_) => {
                        flush!();
                        heading = 0;
                    }
                    TagEnd::BlockQuote(_) => {
                        flush!();
                        quote = quote.saturating_sub(1);
                    }
                    TagEnd::List(_) => {
                        flush!();
                        lists.pop();
                    }
                    TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link => {
                        style = stack.pop().unwrap_or_default()
                    }
                    TagEnd::CodeBlock | TagEnd::HtmlBlock => {
                        let lang = language.take().unwrap_or_default();
                        let highlighted = if highlight {
                            syntax(&lang, source.trim_end_matches('\n'), dark)
                        } else {
                            vec![]
                        };
                        blocks.push(Block::Code {
                            lang,
                            source: std::mem::take(&mut source),
                            runs: highlighted,
                        });
                    }
                    TagEnd::TableCell => {
                        if let Some(row) = table.last_mut() {
                            row.push(std::mem::take(&mut runs));
                        }
                    }
                    TagEnd::Table => blocks.push(Block::Table(
                        std::mem::take(&mut table),
                        std::mem::take(&mut alignments),
                    )),
                    _ => {}
                },
                Event::Text(s) | Event::Html(s) if language.is_some() => source.push_str(&s),
                Event::Text(s) => push_text(&mut runs, &s, &style),
                Event::InlineHtml(s) if matches!(s.as_ref(), "<br>" | "<br/>" | "<br />") => runs
                    .push(Span {
                        text: "\n".into(),
                        ..style.clone()
                    }),
                Event::Html(s) | Event::InlineHtml(s) => runs.push(Span {
                    text: s.into_string(),
                    ..style.clone()
                }),
                Event::FootnoteReference(label) => runs.push(Span {
                    text: format!("[{label}]"),
                    bold: true,
                    ..style.clone()
                }),
                Event::InlineMath(s) => runs.push(Span {
                    text: math(&s),
                    italic: true,
                    ..style.clone()
                }),
                Event::DisplayMath(s) => {
                    flush!();
                    blocks.push(Block::Formula(math(&s)));
                }
                Event::Code(s) => runs.push(Span {
                    text: s.into_string(),
                    code: true,
                    ..style.clone()
                }),
                Event::SoftBreak | Event::HardBreak => runs.push(Span {
                    text: "\n".into(),
                    ..style.clone()
                }),
                Event::TaskListMarker(b) => {
                    if runs.last().is_some_and(|s| s.marker && s.text == "•") {
                        runs.pop();
                    }
                    runs.push(Span {
                        text: if b { "☑" } else { "☐" }.into(),
                        marker: true,
                        ..Default::default()
                    });
                }
                Event::Rule => {
                    flush!();
                    blocks.push(Block::Rule);
                }
            }
        }
        if !runs.is_empty() {
            blocks.push(Block::Para {
                runs,
                heading,
                quote: false,
                list_depth: 0,
            });
        }
        Self(blocks)
    }

    pub fn render(&self, ui: &mut Ui, body_size: i32, media: &mut Media) {
        let t = ui.theme();
        let scale = |style: d::TypeStyle| d::TypeStyle {
            size: style.size + body_size - d::BODY.size,
            line: style.line + (body_size - d::BODY.size) * 2,
        };
        ui.column().w_fill().children(|ui| {
            for (i, block) in self.0.iter().enumerate() {
                if i > 0 {
                    let gap = match (&self.0[i - 1], block) {
                        (_, Block::Para { heading: 1.., .. }) => space::XL,
                        (Block::Para { heading: 1.., .. }, _) => space::SM,
                        (
                            Block::Para {
                                list_depth: 1.., ..
                            },
                            Block::Para {
                                list_depth: 1.., ..
                            },
                        ) => space::XS,
                        _ => space::MD,
                    };
                    ui.row().h(gap).children(|_| {});
                }
                match block {
                    Block::Rule => {
                        ui.separator();
                    }
                    Block::Para {
                        runs,
                        heading,
                        quote,
                        list_depth,
                    } => {
                        let style = match heading {
                            1 => d::DISPLAY,
                            2 => d::TITLE,
                            3 => d::SECTION,
                            _ => d::BODY,
                        };
                        ui.row()
                            .w_fill()
                            .gap(space::SM)
                            .pl(list_depth.saturating_sub(1).min(8) as i32 * space::LG)
                            .children(|ui| {
                                if *quote {
                                    ui.column()
                                        .w(3)
                                        .h_fill()
                                        .bg(t.border_strong)
                                        .rounded(space::XXS)
                                        .children(|_| {});
                                }
                                let mut content = runs.as_slice();
                                if *list_depth > 0 {
                                    let mut width = space::LG;
                                    if let Some(first) = runs.first().filter(|r| r.marker) {
                                        width = width
                                            .max(first.text.chars().count() as i32 * body_size / 2);
                                        if matches!(first.text.as_str(), "☑" | "☐") {
                                            ui.row()
                                                .w(width)
                                                .h(scale(d::BODY).line)
                                                .items_center()
                                                .justify_end()
                                                .children(|ui| {
                                                    ui.row()
                                                        .w(body_size)
                                                        .h(body_size)
                                                        .border(1, t.muted_foreground)
                                                        .rounded(radius::SMALL)
                                                        .items_center()
                                                        .justify_center()
                                                        .children(|ui| {
                                                            if first.text == "☑" {
                                                                ui.icon(Icon::Check)
                                                                    .size(body_size - 2);
                                                            }
                                                        });
                                                });
                                        } else {
                                            ui.text(&first.text)
                                                .type_style(scale(d::BODY))
                                                .w(width)
                                                .text_align(Align::End);
                                        }
                                        content = &content[1..];
                                    } else {
                                        ui.row().w(width).children(|_| {});
                                    }
                                }
                                if !content.is_empty() {
                                    rich(
                                        ui,
                                        content,
                                        scale(style),
                                        *heading > 0,
                                        false,
                                        Align::Start,
                                        media,
                                    );
                                }
                            });
                    }
                    Block::Code { source, lang, runs } => {
                        code(ui, lang, source, runs, scale(d::CODE), media)
                    }
                    Block::Table(rows, alignments) => {
                        table(ui, rows, alignments, scale(d::CONTROL), media)
                    }
                    Block::Attachment { src, alt, image } => {
                        media.card(ui, src, alt, *image, false)
                    }
                    Block::Formula(formula) => {
                        ui.text(formula)
                            .w_fill()
                            .text_align(Align::Center)
                            .type_style(scale(d::SECTION))
                            .selectable();
                    }
                }
            }
        });
    }
}

fn rich(
    ui: &mut Ui,
    runs: &[Span],
    style: d::TypeStyle,
    strong: bool,
    mono: bool,
    align: Align,
    media: &Media,
) {
    let clicked = ui
        .rich_text(|t| {
            for run in runs {
                let display = if run.image {
                    format!("▧ {}", run.text)
                } else {
                    String::new()
                };
                let mut r = if let Some(link) = &run.link {
                    t.link(if run.image { &display } else { &run.text }, link.clone())
                } else if run.code {
                    t.code(&run.text)
                } else {
                    t.text(&run.text)
                };
                if mono || (run.code && run.link.is_some()) {
                    r = r.mono();
                }
                if strong || run.bold {
                    r = r.font_bold();
                }
                if run.italic {
                    r = r.italic();
                }
                if run.strike {
                    r = r.line_through();
                }
                if let Some(color) = run.color {
                    r.text_color(color);
                }
            }
        })
        .w_fill()
        .text_size(style.size)
        .text_align(align)
        .line_height(style.line)
        .selectable()
        .clicked_key();
    if let Some(target) = clicked {
        media.follow(ui, &target);
    }
}

pub fn literal(ui: &mut Ui, label: &str, text: &str) {
    let runs = if label == "diff" {
        syntax(label, text.trim_end_matches('\n'), ui.theme().is_dark())
    } else {
        Vec::new()
    };
    code(ui, label, text, &runs, d::CODE, &Media::default());
}

fn is_file_link(s: &Span) -> bool {
    s.link.as_ref().is_some_and(|v| {
        let file = v.split('#').next().unwrap_or("");
        !crate::media::http(file)
            && !file.contains("://")
            && !file.starts_with('#')
            && (file.starts_with('/')
                || file.starts_with("./")
                || file.starts_with("../")
                || std::path::Path::new(file).extension().is_some())
    })
}

fn push_text(runs: &mut Vec<Span>, mut text: &str, style: &Span) {
    if style.link.is_none() {
        while let Some(idx) = text.find("http") {
            let rest = &text[idx..];
            if idx > 0 {
                runs.push(Span {
                    text: text[..idx].into(),
                    ..style.clone()
                });
            }
            if !crate::media::http(rest) {
                runs.push(Span {
                    text: "http".into(),
                    ..style.clone()
                });
                text = &rest[4..];
                continue;
            }
            let target = rest
                .split(|c: char| c.is_whitespace() || "<>，。；、！？（）【】".contains(c))
                .next()
                .unwrap_or(rest)
                .trim_end_matches(['.', ',', ';', ':', '!', ')', ']', '?']);
            runs.push(Span {
                text: target.into(),
                link: Some(target.into()),
                ..style.clone()
            });
            text = &rest[target.len()..];
        }
    }
    if !text.is_empty() {
        runs.push(Span {
            text: text.into(),
            ..style.clone()
        });
    }
}

fn math(src: &str) -> String {
    let symbols = [
        (r"\alpha", "α"),
        (r"\beta", "β"),
        (r"\gamma", "γ"),
        (r"\theta", "θ"),
        (r"\pi", "π"),
        (r"\Delta", "Δ"),
        (r"\sum", "∑"),
        (r"\infty", "∞"),
        (r"\times", "×"),
        (r"\cdot", "⋅"),
        (r"\leq", "≤"),
        (r"\geq", "≥"),
        (r"\neq", "≠"),
        (r"\pm", "±"),
        (r"\to", "→"),
        (r"\sqrt", "√"),
    ];
    let mut out = String::new();
    let mut remaining = src;
    while let Some(ch) = remaining.chars().next() {
        remaining = &remaining[ch.len_utf8()..];
        if ch == '\\' {
            let name = remaining
                .split(|c: char| !c.is_ascii_alphabetic())
                .next()
                .unwrap_or("");
            if let Some((_, symbol)) = symbols.iter().find(|(key, _)| key[1..] == *name) {
                out.push_str(symbol);
            } else {
                out.push(ch);
                out.push_str(name);
            }
            remaining = &remaining[name.len()..];
        } else if matches!(ch, '^' | '_')
            && let Some(digit) = remaining.chars().next().and_then(|c| c.to_digit(10))
        {
            let glyphs = if ch == '^' {
                "⁰¹²³⁴⁵⁶⁷⁸⁹"
            } else {
                "₀₁₂₃₄₅₆₇₈₉"
            };
            out.push(glyphs.chars().nth(digit as usize).unwrap());
            remaining = &remaining[1..];
        } else {
            out.push(ch);
        }
    }
    out
}

fn table(
    ui: &mut Ui,
    rows: &[Vec<Vec<Span>>],
    alignments: &[Alignment],
    style: d::TypeStyle,
    media: &Media,
) {
    let cols = alignments.len();
    if cols == 0 {
        return;
    }
    let t = ui.theme();
    let available = ui.available_width().max(1.) as i32;
    let mut widths = vec![72; cols];
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            let units = cell
                .iter()
                .flat_map(|s| s.text.chars())
                .take(80)
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<i32>();
            *w = (*w).max((units * style.size / 2 + space::XXL).min(260));
        }
    }
    let natural = widths.iter().sum::<i32>();
    let total = available.max((cols as i32 * 96).min(natural));
    let mut room = total;
    let mut weight = natural;
    for w in &mut widths {
        let width = ((room as i64 * *w as i64) / weight as i64) as i32;
        room -= width;
        weight -= *w;
        *w = width;
    }
    ui.scroll().flex_row().w_fill().children(|ui| {
        ui.column().w(total).children(|ui| {
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.row().w_fill().py(space::SM).children(|ui| {
                    for (index, cell) in row.iter().take(cols).enumerate() {
                        let align = match alignments[index] {
                            Alignment::Center => Align::Center,
                            Alignment::Right => Align::End,
                            _ => Align::Start,
                        };
                        ui.column().w(widths[index]).px(space::SM).children(|ui| {
                            if cell.is_empty() {
                                ui.text(" ").type_style(style);
                            } else {
                                rich(ui, cell, style, i == 0, false, align, media);
                            }
                        });
                    }
                });
            }
            ui.row().w_fill().h(1).bg(t.border).children(|_| {});
        });
    });
    ui.row().w_fill().justify_end().children(|ui| {
        if crate::icon(ui, Icon::Copy, "复制表格") {
            let tsv = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| cell.iter().map(|s| s.text.as_str()).collect::<String>())
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n");
            ui.copy_text(tsv);
            ui.toast("已复制表格");
        }
    });
}
fn code(ui: &mut Ui, label: &str, text: &str, runs: &[Span], style: d::TypeStyle, media: &Media) {
    let t = ui.theme();
    let html = label.eq_ignore_ascii_case("html") || label.eq_ignore_ascii_case("htm");
    ui.column()
        .w_fill()
        .bg(t.muted)
        .rounded(radius::PANEL)
        .px(space::LG)
        .py(space::MD)
        .gap(space::SM)
        .children(|ui| {
            let mut preview = html && ui.local("prototype", || false);
            ui.row()
                .w_fill()
                .items_center()
                .justify_between()
                .children(|ui| {
                    ui.text(if label.is_empty() { "text" } else { label })
                        .w_fill()
                        .truncate()
                        .mono()
                        .muted()
                        .type_style(d::CAPTION);
                    if html
                        && ui
                            .button(if preview { "源码" } else { "静态预览" })
                            .icon(if preview { Icon::Code } else { Icon::Eye })
                            .small()
                            .ghost()
                            .clicked()
                    {
                        preview = !preview;
                    }
                    if ui
                        .button("复制代码")
                        .small()
                        .ghost()
                        .icon(Icon::Copy)
                        .clicked()
                    {
                        ui.copy_text(text);
                        ui.toast("已复制代码");
                    }
                });
            if html {
                ui.local_mut("prototype", || false, |open| *open = preview);
            }
            if preview {
                let sketch = ui.local(("sketch", text), || {
                    std::rc::Rc::new(prototype::Prototype::parse(text))
                });
                sketch.show(ui);
                return;
            }
            let body = text.trim_end_matches('\n');
            let width = body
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
            let width = (width as f32 * style.size as f32 * 0.63 + space::SM as f32)
                .max(ui.available_width());
            ui.scroll().flex_row().w_fill().children(|ui| {
                ui.column().w(width).children(|ui| {
                    if runs.is_empty() {
                        ui.text(body).w_fill().mono().type_style(style).selectable();
                    } else {
                        rich(ui, runs, style, false, true, Align::Start, media);
                    }
                });
            });
        });
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_text_is_literal_and_unclosed_fences_stay_local() {
        let doc = Document::parse("## 说明\n\n```rust\n// **literal**\n", false, false);
        assert!(matches!(doc.0[0], Block::Para { heading: 2, .. }));
        assert!(
            matches!(&doc.0[1],Block::Code{lang,source,..} if lang=="rust" && source=="// **literal**\n")
        );
        let next = Document::parse("| 项目 | 状态 |\n|---|---|\n| A | **OK** |", true, true);
        assert!(matches!(&next.0[0],Block::Table(rows,_) if rows.len()==2 && rows[1][1][0].bold));
    }
    #[test]
    fn markdown_keeps_images_and_task_markers_separate_from_text() {
        let doc = Document::parse(
            "- [x] 测试\n\n![截图](./demo.png)\n\n[文件](./a.md)\n\n`![a](fake.jpg)`",
            true,
            false,
        );
        assert!(
            matches!(&doc.0[0],Block::Para{runs,..} if runs[0].text=="☑"&&runs[1].text=="测试")
        );
        assert!(
            matches!(&doc.0[1],Block::Attachment{src,alt,image:true} if src=="./demo.png"&&alt=="截图")
        );
        assert!(matches!(&doc.0[2],Block::Attachment{src,image:false,..} if src=="./a.md"));
        assert!(matches!(&doc.0[3],Block::Para{runs,..} if runs[0].code));
    }
}
