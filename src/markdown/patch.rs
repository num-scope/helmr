//! Unified diff with separate source locations and intraline highlights.
use super::{Align, Color, Highlight, Icon, Media, Span, Typography, Ui, d, space};
use std::{ops::Range, rc::Rc};

#[derive(Default)]
struct Line {
    old: Option<usize>,
    new: Option<usize>,
    sign: char,
    text: String,
    mark: Range<usize>,
}

struct Patch {
    lines: Vec<Line>,
    width: usize,
    source: String,
    highlight: Highlight<Vec<Vec<Span>>>,
}

fn hunk(line: &str) -> Option<(usize, usize)> {
    let mut fields = line.strip_prefix("@@ -")?.split_whitespace();
    let old = fields.next()?.split(',').next()?.parse().ok()?;
    let new = fields
        .next()?
        .strip_prefix('+')?
        .split(',')
        .next()?
        .parse()
        .ok()?;
    Some((old, new))
}

fn changed(a: &str, b: &str) -> (Range<usize>, Range<usize>) {
    let prefix = a
        .chars()
        .zip(b.chars())
        .take_while(|(c, d)| c == d)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let suffix = a[prefix..]
        .chars()
        .rev()
        .zip(b[prefix..].chars().rev())
        .take_while(|(c, d)| c == d)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    (prefix..a.len() - suffix, prefix..b.len() - suffix)
}

fn parse(kind: &str, text: &str, dark: bool) -> Patch {
    let mut lines = vec![];
    let mut old = (kind == "delete").then_some(1);
    let mut new = (kind == "add").then_some(1);
    let mut width = 0;
    let mut source = String::new();
    let mut deletes = std::collections::VecDeque::<usize>::new();
    let mut last_sign = ' ';
    for raw in text.lines() {
        let mut row = Line::default();
        let mut body = raw;
        if let Some((a, b)) = hunk(raw) {
            if kind == "fragment" {
                body = tr!("partial-changes");
            } else {
                old = Some(a);
                new = Some(b);
            }
            row.sign = '@';
        } else if raw.starts_with(['+', '-', ' ']) {
            row.sign = raw.as_bytes()[0] as char;
            body = &raw[1..];
            if kind == "numbered"
                && old.is_none()
                && new.is_none()
                && let Some((number, rest)) = body.trim_start().split_once(' ')
                && let Ok(n) = number.parse::<usize>()
            {
                // Pi can include a line number in each diff row without a hunk header.
                if row.sign != '+' {
                    row.old = Some(n);
                }
                if row.sign != '-' {
                    row.new = Some(n);
                }
                body = rest;
            } else {
                if row.sign != '+' {
                    row.old = old;
                    old = old.map(|n| n.saturating_add(1));
                }
                if row.sign != '-' {
                    row.new = new;
                    new = new.map(|n| n.saturating_add(1));
                }
            }
        }
        row.text = body.replace('\t', "    ");
        match row.sign {
            '-' => {
                if last_sign != '-' {
                    deletes.clear();
                }
                deletes.push_back(lines.len());
            }
            '+' => {
                if let Some(n) = deletes.pop_front() {
                    let prev: &mut Line = &mut lines[n];
                    (prev.mark, row.mark) = changed(&prev.text, &row.text);
                }
            }
            _ => deletes.clear(),
        }
        last_sign = row.sign;
        width = width.max(
            row.text
                .chars()
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<usize>(),
        );
        if source.len() <= super::MAX_SYNTAX_BYTES {
            if row.sign != '@' {
                source.push_str(&row.text);
            }
            source.push('\n');
        }
        lines.push(row);
    }
    if source.len() > super::MAX_SYNTAX_BYTES {
        source = String::new();
    }
    Patch {
        lines,
        width,
        source,
        highlight: Highlight::new(dark),
    }
}

pub(crate) fn show(ui: &mut Ui, path: &str, kind: &str, text: &str, media: &mut Media) {
    let theme = ui.theme();
    let dark = theme.is_dark();
    let patch = ui.local(("patch", path, kind, text, dark), || {
        Rc::new(parse(kind, text, dark))
    });
    let lang = path.rsplit_once('.').map_or("", |(_, lang)| lang);
    let colors = patch.highlight.get(ui, lang, &patch.source, |runs| {
        super::code::split_lines(&runs)
    });
    let target = patch
        .lines
        .iter()
        .find(|l| l.sign == '+')
        .and_then(|l| l.new);
    ui.row()
        .w_fill()
        .gap(space::XS)
        .items_center()
        .children(|ui| {
            ui.text(path)
                .mono()
                .type_style(d::CAPTION)
                .muted()
                .w_fill()
                .truncate()
                .tooltip(path);
            if kind != "delete" {
                media.file_button(
                    ui,
                    std::path::Path::new(path),
                    target.map(|line| crate::editor::Position { line, column: None }),
                );
            }
            if crate::icon(ui, Icon::Copy, tr!("copy-patch")) {
                ui.copy_text(text);
                ui.toast(tr!("patch-copied"));
            }
        });
    let line_height = d::CODE.line + 2;
    let height = (patch.lines.len().clamp(1, 15) as i32) * line_height;
    let width = ui
        .available_width()
        .max((patch.width.min(1800) as f32 * d::CODE.size as f32 * 0.65) + 128.);
    ui.column().w_fill().pb(space::SM).children(|ui| {
        ui.scroll().flex_row().w_fill().children(|ui| {
            ui.list(patch.lines.len())
                .w(width)
                .h(height)
                .estimated_row_height(line_height)
                .show(|ui, index| {
                    let row = &patch.lines[index];
                    let ink = match row.sign {
                        '+' => Color::hex(if dark { 0x79d69a } else { 0x14723d }),
                        '-' => Color::hex(if dark { 0xff9292 } else { 0xb72632 }),
                        '@' => theme.accent,
                        _ => theme.muted_foreground,
                    };
                    let tinted = matches!(row.sign, '+' | '-' | '@');
                    ui.row()
                        .w_fill()
                        .h(line_height)
                        .items_center()
                        .gap(space::XS)
                        .bg(if tinted {
                            ink.alpha(if dark { 0.11 } else { 0.08 })
                        } else {
                            theme.muted.alpha(0.36)
                        })
                        .children(|ui| {
                            for n in [row.old, row.new] {
                                ui.text(n.map(|n| n.to_string()).unwrap_or_default())
                                    .mono()
                                    .w(41)
                                    .text_align(Align::End)
                                    .type_style(d::CAPTION)
                                    .text_color(theme.muted_foreground);
                            }
                            ui.text(if matches!(row.sign, '+' | '-') {
                                row.sign
                            } else {
                                ' '
                            })
                            .w(16)
                            .mono()
                            .type_style(d::CODE)
                            .text_color(ink)
                            .text_align(Align::Center);
                            if row.sign == '@' {
                                ui.text(&row.text)
                                    .w_fill()
                                    .mono()
                                    .type_style(d::CODE)
                                    .text_color(ink)
                                    .selectable();
                                return;
                            }
                            ui.rich_text::<()>(|t| {
                                let mut offset = 0;
                                let mut piece = |text: &str, color: Option<Color>| {
                                    let end = offset + text.len();
                                    let lo = row.mark.start.clamp(offset, end) - offset;
                                    let hi = row.mark.end.clamp(offset, end) - offset;
                                    for (value, mark) in [
                                        (&text[..lo], false),
                                        (&text[lo..hi], true),
                                        (&text[hi..], false),
                                    ] {
                                        if value.is_empty() {
                                            continue;
                                        }
                                        let run = t
                                            .text(value)
                                            .mono()
                                            .text_color(color.unwrap_or(theme.foreground));
                                        if mark {
                                            run.bg(ink.alpha(0.22));
                                        }
                                    }
                                    offset = end;
                                };
                                if let Some(colors) = colors.and_then(|lines| lines.get(index))
                                    && !colors.is_empty()
                                {
                                    for span in colors {
                                        piece(&span.text, span.color);
                                    }
                                } else {
                                    piece(&row.text, None);
                                }
                            })
                            .w_fill()
                            .line_height(d::CODE.line)
                            .text_size(d::CODE.size)
                            .selectable();
                        });
                });
        });
    });
}
