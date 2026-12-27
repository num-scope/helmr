//! Navigate the same keyed rows as the message list, including after a history prepend.
use super::{Item, Kind, Response, State, Typography, Ui, d, radius, space, steps::Row};
use cpui::{Align, Place, Rect, Side};
use pulldown_cmark::{Event, Parser};

struct Turn<'a> {
    row: usize,
    question: &'a Item,
    answer: Option<&'a Item>,
    fallback: &'static str,
}

fn turns<'a>(rows: &[Row<'a>], active: Option<&str>) -> Vec<Turn<'a>> {
    let mut result = Vec::<Turn>::new();
    for (row, entry) in rows.iter().enumerate() {
        let Row::Message(item) = entry else { continue };
        if item.kind == Kind::User {
            let running = active.is_some() && active == item.turn_id.as_deref();
            result.push(Turn {
                row,
                question: item,
                answer: None,
                fallback: if running {
                    "正在回复…"
                } else {
                    "暂无回复"
                },
            });
        } else if let Some(turn) = result.last_mut()
            && turn.question.turn_id == item.turn_id
        {
            match item.kind {
                Kind::Assistant if !item.text.is_empty() && turn.answer.is_none() => {
                    turn.answer = Some(item)
                }
                Kind::Error => turn.fallback = "回复失败",
                _ if item.state == State::Cancelled => turn.fallback = "已停止",
                _ => {}
            }
        }
    }
    result
}

fn excerpt(item: &Item) -> String {
    // Parse only a bounded prefix of the hovered message, without loading images or links.
    let data = item
        .text
        .char_indices()
        .nth(512)
        .map_or(item.text.as_str(), |(i, _)| &item.text[..i]);
    let mut out = String::new();
    for event in Parser::new(data) {
        match event {
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(
                pulldown_cmark::TagEnd::Paragraph
                | pulldown_cmark::TagEnd::Heading(_)
                | pulldown_cmark::TagEnd::CodeBlock
                | pulldown_cmark::TagEnd::Item,
            ) => out.push(' '),
            _ => {}
        }
    }
    let mut plain = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.is_empty() {
        if let Some(name) = item.blocks.iter().find_map(|b| {
            std::path::Path::new(b["path"].as_str()?)
                .file_name()?
                .to_str()
        }) {
            plain.push_str(name);
            if item.blocks.len() > 1 {
                plain.push_str(&format!(" 等 {} 个附件", item.blocks.len()));
            }
        } else if !item.blocks.is_empty() {
            plain.push_str("附件");
        } else {
            plain = data.trim().to_owned();
        }
    }
    if data.len() < item.text.len() {
        plain.push('…');
    }
    plain
}

fn preview(ui: &mut Ui, anchor: &Response, turn: &Turn) {
    let t = ui.theme();
    let place = Place::Anchored {
        anchor: anchor.rect(),
        side: Side::Right,
        align: Align::Center,
    };
    let answer = turn.answer.map(excerpt);
    let reply = answer
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(turn.fallback);
    ui.overlay_for(anchor, place)
        .w(d::TURN_PREVIEW_WIDTH)
        .p(space::MD)
        .gap(space::SM)
        .rounded(radius::PANEL)
        .bg(t.surface)
        .border(1, t.border)
        .shadow_md()
        .children(|ui| {
            ui.text(excerpt(turn.question))
                .w_fill()
                .type_style(d::CONTROL)
                .font_semibold()
                .line_clamp(2);
            ui.text(reply)
                .w_fill()
                .type_style(d::LABEL)
                .muted()
                .line_clamp(3);
        });
}

fn dot(ui: &mut Ui, index: usize, count: usize, selected: bool) -> Response {
    let size = d::TURN_SPACING;
    ui.stack().size(size, size).children(|ui| {
        let mut theme = ui.theme();
        theme.muted = theme.muted.alpha(0.);
        let hit = ui.with_theme(theme, |ui| {
            ui.button("")
                .ghost()
                .small()
                .w_fill()
                .aria_label(format!("跳转到第 {} 轮提问", index + 1))
                .aria_description(if selected {
                    "当前阅读位置"
                } else {
                    "查看提问和回复"
                })
                .response()
        });
        let hot = hit.hovered() || hit.focus_ring() > 0.;
        let emphasis = ui.animate("highlight", if hot { 1. } else { 0. });
        ui.canvas(size, size).pointer_events_none().paint(|p| {
            let t = *p.theme();
            let c = size as f32 / 2.;
            let line = t.muted_foreground.alpha(0.22);
            if index > 0 {
                p.line((c, 0.), (c, c - 6.), 1., line);
            }
            if index + 1 < count {
                p.line((c, c + 6.), (c, c * 2.), 1., line);
            }
            let draw = |r: f32| Rect::new(c - r, c - r, r * 2., r * 2.);
            let base = if selected { 4. } else { 3. };
            let r = base + emphasis;
            if selected || emphasis > 0. {
                let halo = if selected { 0.14 } else { 0. };
                p.rounded(draw(r + 3.), r + 3., t.accent.alpha(halo + 0.14 * emphasis));
            }
            let color = if selected {
                t.accent
            } else {
                t.muted_foreground.alpha(0.56).mix(t.accent, emphasis)
            };
            p.rounded(draw(r), r, color);
            if !selected && emphasis > 0. {
                let inner = 2. * emphasis;
                p.rounded(draw(inner), inner, t.background);
            }
        });
        hit
    })
}

#[derive(Default)]
struct Position {
    last: Option<(usize, usize, usize)>,
    pinned: Option<usize>,
    dismissed: Option<usize>,
}

pub(super) fn show(
    ui: &mut Ui,
    rows: &[Row<'_>],
    messages: &Response,
    height: f32,
    active: Option<&str>,
    modal: bool,
) {
    let turns = turns(rows, active);
    if turns.is_empty() {
        return;
    }
    let capacity = (((height - 2. * space::SM as f32) / d::TURN_SPACING as f32) as usize).max(1);
    let visible = capacity.min(turns.len());
    let (top, _) = ui.top_row(messages);
    let end = ui.is_scrolled_to_end(messages);
    let reading = if end {
        turns.len() - 1
    } else {
        turns
            .partition_point(|turn| turn.row <= top)
            .saturating_sub(1)
    };
    let (current, follow) = ui.local_mut("turn-position", Position::default, |state| {
        if !end || state.last.is_some_and(|(_, n, _)| n != turns.len()) {
            state.pinned = None;
        }
        let current = state.pinned.unwrap_or(reading);
        let key = (current, turns.len(), visible);
        (current, state.last.replace(key) != Some(key))
    });

    let mut jump = None;
    let mut hovered = None;
    let rail = ui
        .column()
        .h_fill()
        .pl(space::XXS)
        .justify_center()
        .children(|ui| {
            ui.list(turns.len())
                .row_height(d::TURN_SPACING)
                .w(d::TURN_SPACING)
                .h(visible as i32 * d::TURN_SPACING)
                .scrollbar(cpui::Scrollbar::Never)
                .snap_start()
                .row_key(|i| &turns[i].question.id)
                .show(|ui, i| {
                    let hit = dot(ui, i, turns.len(), current == i);
                    if !modal && hit.clicked() {
                        jump = Some(i);
                    }
                    if !modal && (hit.hovered() || hit.focus_ring() > 0. && hovered.is_none()) {
                        hovered = Some((i, hit));
                    }
                })
        });
    if follow && turns.len() > visible {
        ui.scroll_to_row(&rail, current);
    }
    let dismissed = ui.local_mut("turn-position", Position::default, |state| {
        if let Some(i) = jump {
            state.pinned = Some(i);
            state.dismissed = Some(i);
        }
        if state.dismissed != hovered.as_ref().map(|(i, _)| *i) {
            state.dismissed = None;
        }
        state.dismissed.is_some()
    });
    if let Some(i) = jump {
        ui.set_top_row(messages, turns[i].row, 0.);
        ui.request_repaint();
    } else if !dismissed && let Some((i, anchor)) = hovered {
        preview(ui, &anchor, &turns[i]);
    }
}
