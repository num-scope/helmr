//! Navigate the same keyed rows as the message list, including after a history prepend.
use super::{Item, Kind, Response, State, Ui, d, radius, space, steps::Row};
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
        let item = match entry {
            Row::Message { item, .. } => item,
            Row::Stopped(item) => {
                if let Some(turn) = result.last_mut()
                    && turn.question.turn_id == item.turn_id
                {
                    turn.fallback = tr!("stopped");
                }
                continue;
            }
            _ => continue,
        };
        if item.kind == Kind::User {
            let running = active.is_some() && active == item.turn_id.as_deref();
            result.push(Turn {
                row,
                question: item,
                answer: None,
                fallback: if running {
                    tr!("replying")
                } else {
                    tr!("no-reply-yet")
                },
            });
        } else if let Some(turn) = result.last_mut()
            && turn.question.turn_id == item.turn_id
        {
            match item.kind {
                Kind::Assistant if !item.text.is_empty() && turn.answer.is_none() => {
                    turn.answer = Some(item)
                }
                Kind::Error => turn.fallback = tr!("reply-failed"),
                _ if item.state == State::Cancelled => turn.fallback = tr!("stopped"),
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
                plain.push_str(&tr!("attachment-count", count = item.blocks.len()));
            }
        } else if !item.blocks.is_empty() {
            plain.push_str(tr!("attachment"));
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
    let shown = crate::motion::enter(ui, "turn-preview");
    ui.overlay_for(anchor, place)
        .opacity(0.4 + 0.6 * shown)
        .w(d::TURN_PREVIEW_WIDTH)
        .p(space::LG)
        .gap(6)
        .rounded(radius::PANEL)
        .bg(if t.is_dark() { t.muted } else { t.surface })
        .border(1, t.border_strong)
        .shadow_md()
        .children(|ui| {
            ui.text(excerpt(turn.question))
                .w_fill()
                .text_size(15)
                .line_height(20)
                .font_semibold()
                .line_clamp(2);
            ui.text(reply)
                .w_fill()
                .text_size(13)
                .line_height(20)
                .muted()
                .line_clamp(3);
        });
}

fn tick(ui: &mut Ui, index: usize, selected: bool, edge: usize) -> Response {
    let (w, h) = (d::TURN_WIDTH, d::TURN_SPACING);
    ui.stack().size(w, h).children(|ui| {
        let mut theme = ui.theme();
        theme.muted = theme.muted.alpha(0.);
        theme.control_height_sm = h as f32;
        let hit = ui.with_theme(theme, |ui| {
            ui.button("")
                .ghost()
                .small()
                .w_fill()
                .aria_label(tr!("jump-to-question-number", number = index + 1))
                .aria_description(if selected {
                    tr!("current-reading-position")
                } else {
                    tr!("view-question-and-reply")
                })
                .response()
        });
        let hot = hit.hovered() || hit.focus_ring() > 0.;
        let emphasis = crate::motion::state(ui, "highlight", hot);
        let focus = crate::motion::state(ui, "current", selected);
        ui.canvas(w, h).pointer_events_none().paint(|p| {
            let t = p.theme();
            let fade = [0.25, 0.52, 0.78].get(edge).copied().unwrap_or(1.);
            let ink = t.muted_foreground.alpha(0.68 * fade);
            let color = ink.mix(t.foreground, emphasis).mix(t.accent, focus);
            let width = 9. + 7. * emphasis;
            let width = width + (19. - width) * focus;
            let height = 2. + focus;
            let rect = Rect::new(14., (h as f32 - height) / 2., width, height);
            p.rounded(rect, height / 2., color);
        });
        hit
    })
}

#[derive(Default)]
struct Position {
    count: usize,
    first: usize,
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
    let (current, first) = ui.local_mut("turn-position", Position::default, |state| {
        if !end || state.count != turns.len() {
            state.pinned = None;
        }
        state.count = turns.len();
        (
            state.pinned.unwrap_or(reading),
            state.first.min(turns.len() - visible),
        )
    });

    let mut jump = None;
    let mut hovered = None;
    let rail = ui.column().h_fill().justify_center().children(|ui| {
        ui.list(turns.len())
            .row_height(d::TURN_SPACING)
            .w(d::TURN_WIDTH)
            .h(visible as i32 * d::TURN_SPACING)
            .scrollbar(cpui::Scrollbar::Never)
            .snap_start()
            .row_key(|i| &turns[i].question.id)
            .show(|ui, i| {
                // Only fade an edge when more questions lie beyond it.
                let mut edge = usize::MAX;
                if first > 0 {
                    edge = i.saturating_sub(first);
                }
                if first + visible < turns.len() {
                    edge = edge.min((first + visible - 1).saturating_sub(i));
                }
                let hit = tick(ui, i, current == i, edge);
                if !modal && hit.clicked() {
                    jump = Some(i);
                }
                if !modal && (hit.hovered() || hit.focus_ring() > 0. && hovered.is_none()) {
                    hovered = Some((i, hit));
                }
            })
    });
    // A scroll can replace every visible row and temporarily clear the row hover.
    let rect = rail.rect();
    let browsing = !modal
        && ui.pointer().is_some_and(|(x, y)| {
            (rect.x..rect.x + rect.w).contains(&x) && (rect.y..rect.y + rect.h).contains(&y)
        });
    let (mut start, offset) = ui.top_row(&rail);
    if !browsing && hovered.is_none() && turns.len() > visible {
        let target = current
            .saturating_sub(visible / 2)
            .min(turns.len() - visible);
        if start != target || offset != 0. {
            ui.set_top_row(&rail, target, 0.);
            start = target;
        }
    }
    if first != start {
        ui.request_repaint();
    }
    let dismissed = ui.local_mut("turn-position", Position::default, |state| {
        state.first = start;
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
