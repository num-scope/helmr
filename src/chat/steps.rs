use super::{Chat, HashMap, HashSet, I, Item, Kind, State, Typography, Ui, d, literal, space};
use crate::markdown::Code;
use crate::markdown::Document;

const STEP_INDENT: i32 = d::ICON + space::SM;

// Fade the native label toward the chat background except under the moving highlight.
// This keeps shaping, antialiasing and hit testing intact even within a single glyph.
fn shimmer(ui: &mut Ui, label: &str, left: f32, icon: f32) {
    use cpui::{ColorStop, GradientShape, Rect};
    let theme = ui.theme();
    if theme.motion == 0. || !ui.window_focused() || label.is_empty() {
        return;
    }
    let font = cpui::Font::ui(d::BODY.size as f32);
    let width = ui.font_system().measure(font, label).ceil();
    // A short sweep, then a quiet interval. Don't redraw the whole chat at rest.
    let phase = (ui.elapsed().as_secs_f64() % 3.) as f32;
    let radius = 0.22;
    let sweep = 0.86;
    let center = (phase / sweep).min(1.) * (1. + 2. * radius) - radius;
    let stops: [ColorStop; 17] = std::array::from_fn(|i| {
        let x = i as f32 / 16.;
        let distance = ((x - center).abs() / radius).min(1.);
        let shade = 0.08 + 0.21 * (1. - (distance * std::f32::consts::PI).cos());
        ColorStop::new(theme.background.alpha(shade), x)
    });
    let layer = ui.row().absolute().left(left).top(0).children(|ui| {
        ui.canvas(icon + width, d::SMALL_CONTROL)
            .pointer_events_none()
            .paint(|p| {
                let height = d::SMALL_CONTROL as f32;
                if icon > 0. {
                    p.rect(Rect::new(0., 0., icon, height), theme.background.alpha(0.5));
                }
                let rect = Rect::new(icon, 0., width, height);
                p.fill_gradient(rect, 0., GradientShape::Linear(100.), &stops);
            })
    });
    let rect = layer.rect();
    if rect.bottom() >= 0. && rect.y < ui.window_size().1 {
        if phase < sweep {
            ui.request_repaint();
        } else {
            ui.request_repaint_after(std::time::Duration::from_secs_f32(3. - phase));
        }
    }
}

pub(super) fn waiting(ui: &mut Ui) {
    let t = ui.theme();
    ui.row().h(d::SMALL_CONTROL).items_center().children(|ui| {
        let idle = t.motion == 0. || !ui.window_focused();
        ui.text(tr!("thinking"))
            .type_style(d::BODY)
            .text_color(if idle {
                t.muted_foreground
            } else {
                t.foreground
            });
        shimmer(ui, tr!("thinking"), 0., 0.);
    });
}

pub(super) enum Row<'a> {
    Task(&'a helmr_protocol::Summary),
    PendingChange(&'a crate::models::SelectionChange),
    Message { item: &'a Item, stopped: bool },
    Steps(Vec<Step<'a>>),
    Stopped(&'a Item),
    Review(Vec<&'a Item>),
}

pub(super) struct Step<'a> {
    pub(super) item: &'a Item,
    result: Option<&'a Item>,
    change: Option<&'a Item>,
}

impl Step<'_> {
    pub(super) fn glyph(&self) -> I {
        let i = self.item;
        let activity = i.meta["activity"].as_str().unwrap_or_default();
        let ty = i.meta["type"].as_str().unwrap_or_default();
        match i.kind {
            Kind::Plan => I::Checklist,
            Kind::Diff => I::FileDiff,
            Kind::Attachment => I::Image,
            Kind::Progress => I::Sparkle,
            Kind::Question | Kind::Approval => I::Shield,
            _ => match activity {
                "read" => I::FileText,
                "search" | "grep" | "find" => I::Search,
                "listFiles" | "ls" => I::Folder,
                "edit" | "write" | "delete" | "move" => I::FileDiff,
                "execute" | "bash" => I::Terminal,
                _ => match ty {
                    "commandExecution" => I::Terminal,
                    "" if i.kind == Kind::ToolCall && activity.is_empty() => I::Terminal,
                    "webSearch" => I::Globe,
                    "mcpToolCall" | "dynamicToolCall" => I::Wrench,
                    "imageView" | "imageGeneration" => I::Image,
                    _ => I::Layers,
                },
            },
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.item.state == State::Failed || self.result.is_some_and(|r| r.state == State::Failed)
    }

    // Keep commands, paths and tool arguments in the expandable history.
    fn activity(&self) -> &'static str {
        match self.glyph() {
            I::Sparkle => tr!("thinking"),
            I::Checklist => tr!("activity-planning"),
            I::FileText => tr!("activity-reading"),
            I::Search => tr!("activity-searching"),
            I::Folder => tr!("activity-listing"),
            I::FileDiff => tr!("activity-editing"),
            I::Terminal => tr!("activity-running"),
            I::Globe => tr!("activity-browsing"),
            I::Image if self.item.meta["type"] == "imageGeneration" => tr!("activity-generating"),
            I::Image => tr!("activity-viewing"),
            _ => tr!("activity-tool"),
        }
    }

    fn fold_key(&self, kind: &str) -> String {
        format!("{kind}/{}/{}", self.item.session, self.item.id)
    }

    // Commentary and non-tool events always start a new part of the history.
    fn same_batch(&self, next: &Self) -> bool {
        self.item.kind == Kind::ToolCall
            && next.item.kind == Kind::ToolCall
            && !self.failed()
            && !next.failed()
            && self.item.state != State::Cancelled
            && next.item.state != State::Cancelled
            && (self.glyph() == next.glyph() || (exploration(self.item) && exploration(next.item)))
    }

    fn batch_key(&self) -> String {
        self.fold_key(if exploration(self.item) {
            "explore"
        } else {
            "batch"
        })
    }
}

// Count paired calls once. Plans, commentary and output are part of the history,
// but don't represent additional operations.
fn completed_title(group: &[Step<'_>]) -> String {
    let mut files = HashSet::new();
    let mut missing_path = false;
    let (mut reads, mut searches, mut listings) = (0, 0, 0);
    let (mut edits, mut commands, mut images, mut tools) = (0, 0, 0, 0);
    for step in group {
        let item = step.item;
        if !matches!(item.kind, Kind::ToolCall | Kind::Diff) {
            continue;
        }
        match step.glyph() {
            I::FileText => {
                reads += 1;
                if let Some(path) = item.meta["path"].as_str().filter(|p| !p.is_empty()) {
                    files.insert((item.meta["cwd"].as_str(), path));
                } else {
                    missing_path = true;
                }
            }
            I::Search | I::Globe => searches += 1,
            I::Folder => listings += 1,
            I::FileDiff => edits += 1,
            I::Terminal => commands += 1,
            I::Image if item.meta["type"] == "imageView" => images += 1,
            _ => tools += 1,
        }
    }
    let mut parts = Vec::new();
    if reads > 0 {
        parts.push(if missing_path {
            tr!("summary-reads", count = reads)
        } else {
            tr!("summary-files", count = files.len())
        });
    }
    if commands > 0 {
        parts.push(tr!("summary-commands", count = commands));
    }
    if images > 0 {
        parts.push(tr!("summary-images", count = images));
    }
    if edits > 0 {
        parts.push(tr!("summary-edits", count = edits));
    }
    if searches > 0 {
        parts.push(tr!("summary-searches", count = searches));
    }
    if listings > 0 {
        parts.push(tr!("summary-listings", count = listings));
    }
    if tools > 0 {
        parts.push(tr!("summary-tools", count = tools));
    }
    if parts.is_empty() {
        tr!("completed-steps", count = group.len())
    } else {
        parts.join(" · ")
    }
}

impl Row<'_> {
    pub(super) fn reveal(&self, step: &Step<'_>, expanded: &mut HashSet<String>) {
        let Self::Steps(group) = self else { return };
        let mut open = |key: String| {
            expanded.remove(&format!("-{key}"));
            expanded.insert(key);
        };
        open(group[0].fold_key("steps"));
        if step.item.kind == Kind::ToolCall
            && let Some(chunk) = group
                .chunk_by(Step::same_batch)
                .find(|chunk| chunk.iter().any(|s| s.item.id == step.item.id))
        {
            open(chunk[0].batch_key());
        }
        open(step.fold_key("item"));
    }

    pub fn key(&self) -> (u8, &str) {
        match self {
            Self::Message { item, .. } => (0, &item.id),
            Self::Steps(s) => (1, &s[0].item.id),
            Self::Review(items) => (2, &items[0].id),
            Self::Stopped(i) => (3, &i.id),
            Self::Task(s) => (4, &s.id),
            Self::PendingChange(_) => (5, ""),
        }
    }
}

fn call_id(item: &Item) -> Option<&str> {
    match item.kind {
        Kind::ToolResult => item.meta["call_id"]
            .as_str()
            .or_else(|| item.id.strip_suffix("/result")),
        Kind::Diff => item.id.strip_suffix("/changes"),
        _ => None,
    }
}

fn is_commentary(item: &Item) -> bool {
    item.meta["phase"] == "commentary"
        && item.meta["delivery"] != "async"
        && !item.meta["questions"].is_array()
}

pub(super) fn is_reply(item: &Item) -> bool {
    item.kind == Kind::Assistant
        && !is_commentary(item)
        && (!item.text.trim().is_empty()
            || !item.blocks.is_empty()
            || item.meta["questions"].is_array())
}

pub(crate) fn first_reply_seq(view: &crate::state::Timeline) -> Option<u64> {
    view.items
        .iter()
        .find(|item| is_reply(item))
        .map(|item| item.created_seq)
}

pub(super) fn rows<'a>(items: &'a [Item], active: Option<&str>, interrupted: bool) -> Vec<Row<'a>> {
    let mut pair = HashMap::new();
    for item in items {
        if item.kind == Kind::ToolCall {
            pair.insert((&item.turn_id, item.id.as_str()), (None, None));
        }
    }
    for item in items {
        if let Some(id) = call_id(item)
            && let Some((result, change)) = pair.get_mut(&(&item.turn_id, id))
        {
            if item.kind == Kind::Diff {
                *change = Some(item);
            } else {
                *result = Some(item);
            }
        }
    }
    let mut rows = Vec::new();
    for turn in items.chunk_by(|a, b| a.turn_id == b.turn_id) {
        // Image generation ends as a standalone attachment. Only a completed
        // turn's trailing images can be the reply themselves.
        let live = active.is_some() && turn[0].turn_id.as_deref() == active;
        let last_content = turn.iter().rposition(|i| match i.kind {
            Kind::Attachment | Kind::Notice => false,
            Kind::Diff => i.meta["aggregate"] != true,
            Kind::Progress | Kind::Assistant => {
                !i.text.trim().is_empty() || !i.blocks.is_empty() || i.meta["questions"].is_array()
            }
            _ => true,
        });
        let mut review = vec![];
        let mut stopped = interrupted
            && active.is_none()
            && turn.last().map(|i| &i.id) == items.last().map(|i| &i.id);
        for (index, i) in turn.iter().enumerate() {
            stopped |= i.state == State::Cancelled
                && matches!(
                    i.kind,
                    Kind::Assistant
                        | Kind::Progress
                        | Kind::Plan
                        | Kind::ToolCall
                        | Kind::ToolResult
                        | Kind::Diff
                );
            if i.kind == Kind::Notice
                && matches!(i.text.trim(), "已停止" | "已停止生成" | "本次任务已停止")
            {
                stopped = true;
                continue;
            }
            if i.kind == Kind::Diff {
                let aggregate = i.meta["aggregate"] == true;
                if i.state == State::Done && i.turn_id.is_some() && i.turn_id.as_deref() != active {
                    if aggregate {
                        review.clear();
                    }
                    if !i.text.trim().is_empty() {
                        review.push(i);
                    }
                }
                if aggregate {
                    continue;
                }
            }
            if call_id(i).is_some_and(|id| pair.contains_key(&(&i.turn_id, id))) {
                continue;
            }
            let step = match i.kind {
                Kind::Progress
                    if i.text.trim().is_empty()
                        && i.state == State::Done
                        && i.meta["activity"] != "thinking" =>
                {
                    continue;
                }
                Kind::Progress | Kind::ToolCall | Kind::Diff | Kind::Plan => true,
                Kind::Approval | Kind::Question if i.state == State::Pending => continue,
                Kind::Approval => true,
                Kind::ToolResult => true,
                Kind::Attachment => {
                    (live
                        || stopped
                        || i.state != State::Done
                        || last_content.is_some_and(|last| index < last))
                        && i.blocks.iter().any(|block| block["type"] == "image")
                }
                // Some providers send a blank reply before the first chunk arrives.
                Kind::Assistant
                    if i.state == State::Streaming
                        && i.text.is_empty()
                        && i.blocks.is_empty()
                        && !i.meta["questions"].is_array() =>
                {
                    continue;
                }
                Kind::Assistant => is_commentary(i),
                _ => false,
            };
            if !step {
                rows.push(Row::Message {
                    item: i,
                    stopped: false,
                });
                continue;
            }
            let (result, change) = pair
                .get(&(&i.turn_id, i.id.as_str()))
                .copied()
                .unwrap_or_default();
            let entry = Step {
                item: i,
                result,
                change,
            };
            if let Some(Row::Steps(group)) = rows.last_mut()
                && group[0].item.turn_id == i.turn_id
            {
                group.push(entry);
            } else {
                rows.push(Row::Steps(vec![entry]));
            }
        }
        if stopped && !live {
            if let Some(Row::Message { item, stopped }) = rows.last_mut()
                && item.turn_id == turn[0].turn_id
                && item.kind == Kind::Assistant
                && !item.text.is_empty()
            {
                *stopped = true;
            } else {
                rows.push(Row::Stopped(&turn[0]));
            }
        }
        if !review.is_empty() {
            rows.push(Row::Review(review));
        }
    }
    rows
}

fn elapsed_title(ui: &mut Ui, group: &[Step<'_>], writing: bool) -> Option<String> {
    let start = group
        .iter()
        .find_map(|s| s.item.meta["turn_started_at"].as_u64())?;
    // The live timer continues while the answer streams. The saved duration
    // only spans the work leading up to the answer, including paired output.
    let end = if writing {
        ui.request_repaint_after(std::time::Duration::from_secs(1));
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as u64
    } else {
        group
            .iter()
            .flat_map(|s| [Some(s.item), s.result, s.change])
            .flatten()
            .filter_map(|i| i.meta["updated_at"].as_u64())
            .max()?
    };
    let seconds = end.checked_sub(start)? / 1000;
    let elapsed = match seconds {
        0 => tr!("under-1s").into(),
        1..=59 => tr!("elapsed-seconds", seconds = seconds),
        60..3600 => tr!(
            "elapsed-minutes-seconds",
            minutes = seconds / 60,
            seconds = seconds % 60
        ),
        _ => tr!(
            "elapsed-hours-minutes-seconds",
            hours = seconds / 3600,
            minutes = seconds / 60 % 60,
            seconds = seconds % 60
        ),
    };
    Some(if writing {
        tr!("working-elapsed", elapsed = elapsed)
    } else {
        tr!("worked-elapsed", elapsed = elapsed)
    })
}

struct StepLabel<'a> {
    title: &'a str,
    state: State,
    glyph: Option<I>,
}

fn fold(
    ui: &mut Ui,
    user: &mut HashSet<String>,
    key: &str,
    auto: bool,
    label: StepLabel<'_>,
    body: impl FnOnce(&mut Ui, &mut HashSet<String>),
) -> bool {
    let StepLabel {
        title,
        state,
        glyph,
    } = label;
    let busy = state == State::Streaming;
    let failed = state == State::Failed;
    let closed = format!("-{key}");
    let open = user.contains(key) || (auto && !user.contains(&closed));
    let t = ui.theme();
    let glyph = if failed { Some(I::Alert) } else { glyph };
    let inset = t.spacing * 1.25;
    let trigger = ui.row().w_fill().ml(-inset).items_center().children(|ui| {
        let hot = ui.local(("step-hover", key), || false);
        let mut theme = t;
        theme.font_size_sm = d::BODY.size as f32;
        theme.muted = t.background;
        theme.foreground = if failed {
            t.danger
        } else if hot || (busy && t.motion > 0. && ui.window_focused()) {
            t.foreground
        } else if t.is_dark() {
            t.foreground.mix(t.background, 0.55)
        } else {
            t.muted_foreground
        };
        let room = (ui.available_width() - 64.).max(72.);
        let font = cpui::Font::ui(theme.font_size_sm);
        let fonts = ui.font_system();
        let mut label = title;
        let clipped;
        if fonts.measure(font, title) > room {
            let limit = room - fonts.measure(font, "…");
            let end = fonts.index_at(font, title, cpui::TextDirection::of(title), limit);
            let prefix = &title[..end];
            // Keep completed actions whole on narrow chat panels.
            let prefix = if glyph.is_none() {
                prefix.rsplit_once(" · ").map_or(prefix, |(whole, _)| whole)
            } else {
                prefix
            };
            clipped = format!("{}…", prefix.trim_end());
            label = &clipped;
        }
        let response = ui.with_theme(theme, |ui| {
            let mut button = ui.button(label);
            if let Some(icon) = glyph {
                button = button.icon(icon);
            }
            if open || hot || (glyph.is_none() && !busy) {
                button = button.icon_end(if open {
                    I::ChevronDown
                } else {
                    I::ChevronRight
                });
            }
            let button = button.ghost().small().aria_label(format!(
                "{} · {}",
                if open { tr!("collapse") } else { tr!("expand") },
                title
            ));
            if label != title {
                button.tooltip(title).response()
            } else {
                button.response()
            }
        });
        let hovered = response.hovered();
        if hot != hovered {
            ui.local_mut(("step-hover", key), || false, |value| *value = hovered);
            ui.request_repaint();
        }
        if busy && !hot && !response.pressed() {
            let icon = if glyph.is_some() {
                theme.font_size_sm + 2. + theme.spacing * 0.75
            } else {
                0.
            };
            shimmer(ui, label, inset, icon);
        }
        response
    });
    if trigger.clicked() {
        if open {
            user.remove(key);
            user.insert(closed);
        } else {
            user.remove(&closed);
            user.insert(key.into());
        }
        ui.request_repaint();
    }
    let panel = ui
        .reveal(("expanded", key), open != trigger.clicked())
        .restore_focus(&trigger);
    let animating = details(panel, key, |ui| body(ui, user));
    (trigger.clicked() && !open) || (animating && user.contains(key))
}

// Follow the measured height during disclosure so the reply below moves with the
// activity list. At rest the body sizes itself, including any new streamed output.
pub(super) fn details(panel: cpui::Reveal<'_, '_>, key: &str, body: impl FnOnce(&mut Ui)) -> bool {
    panel
        .children(|ui, shown| {
            let id = ("step-height", key);
            let height = ui.local(id, || 0.);
            let mut clip = ui.column().w_fill().opacity(shown);
            if shown < 1. {
                clip = clip.h(height * shown).overflow_hidden();
            }
            let (_, content) =
                clip.children(|ui| ui.column().w_fill().children_with_response(body));
            // Closing panels are inert, so CPUI stops reporting their children's bounds.
            // Keep the last measured height until the animation has finished.
            let measured = content.rect().h;
            if measured > 0. && measured != height {
                ui.local_mut(id, || 0., |h| *h = measured);
            }
            shown < 1.
        })
        .unwrap_or(false)
}

impl Chat {
    pub(super) fn document(&mut self, ui: &mut Ui, item: &Item, size: i32) {
        let dark = ui.theme().is_dark();
        let key = (item.session.clone(), item.id.clone());
        let streaming = item.state == State::Streaming;
        let mut text = item.text.as_str();
        if streaming && item.kind == Kind::Progress && text.len() > 12 * 1024 {
            // Move in chunks so incremental parsing can still reuse completed blocks.
            let mut start = (text.len() / 4096 - 2) * 4096;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            text = &text[start..];
            if let Some(break_at) = text.find("\n\n").filter(|n| *n < 2048) {
                text = &text[break_at + 2..];
            }
            ui.text(tr!("showing-recent-summaries"))
                .muted()
                .type_style(d::CAPTION);
        }
        let take_quote = |doc: &mut Document| match item.kind {
            Kind::User => doc.take_composer_quote(text),
            _ => None,
        };
        let animate = item.kind == Kind::Assistant && ui.theme().motion > 0. && ui.window_focused();
        let cached = self.cache.entry(key).or_insert_with(|| {
            let mut body = Document::default();
            body.update_at(
                text,
                dark,
                !streaming,
                (streaming && animate).then(|| ui.elapsed()),
            );
            super::CachedDocument {
                seq: item.updated_seq,
                dark,
                quote: take_quote(&mut body),
                body,
            }
        });
        if cached.seq != item.updated_seq
            || cached.dark != dark
            || cached.body.streaming() != streaming
        {
            let delay = cached.body.delay();
            if streaming && cached.dark == dark && !delay.is_zero() {
                ui.request_repaint_after(delay);
            } else {
                let fade = animate && cached.body.streaming() && cached.dark == dark;
                cached
                    .body
                    .update_at(text, dark, !streaming, fade.then(|| ui.elapsed()));
                cached.quote = take_quote(&mut cached.body);
                cached.seq = item.updated_seq;
                cached.dark = dark;
            }
        }
        if let Some(quote) = &cached.quote
            && super::sent_quote(ui, quote)
        {
            self.jump = Some(super::quotes::Jump::reply(item, quote));
        }
        cached.body.render(ui, size, &mut self.media);
    }
    pub(super) fn steps(
        &mut self,
        ui: &mut Ui,
        group: &[Step<'_>],
        session: Option<&crate::Summary>,
        following: &[Row<'_>],
        user: &mut HashSet<String>,
        size: i32,
    ) {
        let first = group[0].item;
        let active_turn = session.and_then(|s| s.active_turn_id.as_deref());
        let active = active_turn.is_some()
            && active_turn == first.turn_id.as_deref()
            && following
                .iter()
                .all(|row| matches!(row, Row::Task(_) | Row::PendingChange(_)));
        let key = group[0].fold_key("steps");
        let failures = group.iter().filter(|s| s.failed()).count();
        let interrupted = group.iter().any(|s| s.item.state == State::Cancelled);
        let blocked =
            active && session.is_some_and(|s| s.status == helmr_protocol::Status::Blocked);
        if active && !interrupted {
            self.step_history(ui, group, user, size, !blocked);
            if blocked {
                ui.text(tr!("mods-waiting")).type_style(d::BODY).muted();
            }
            return;
        }
        let writing = active_turn == first.turn_id.as_deref()
            && active_turn.is_some()
            && following
                .iter()
                .find_map(|row| match row {
                    Row::Message { item, .. } => Some(item),
                    _ => None,
                })
                .is_some_and(|i| {
                    i.turn_id == first.turn_id && is_reply(i) && i.state == State::Streaming
                });
        // A steer splits the steps into groups that share the same final reply.
        let unanswered_failure = failures > 0
            && (active_turn.is_none() || active_turn != first.turn_id.as_deref())
            && !following
                .iter()
                .filter_map(|row| match row {
                    Row::Message { item, stopped } => Some((*item, *stopped)),
                    _ => None,
                })
                .take_while(|(item, _)| {
                    item.turn_id == first.turn_id
                        && (item.kind != Kind::User || item.meta["steer"] == true)
                })
                .any(|(item, stopped)| {
                    !stopped
                        && item.kind == Kind::Assistant
                        && item.state == State::Done
                        && item.meta["phase"] != "commentary"
                        && !item.meta["questions"].is_array()
                });
        let count = group.len();
        let title = if unanswered_failure {
            tr!("steps-with-failures", count = count, failures = failures)
        } else if interrupted {
            tr!("steps", count = count)
        } else {
            elapsed_title(ui, group, writing).unwrap_or_else(|| completed_title(group))
        };
        self.opening_step |= fold(
            ui,
            user,
            &key,
            unanswered_failure,
            StepLabel {
                title: &title,
                state: if unanswered_failure {
                    State::Failed
                } else {
                    State::Done
                },
                glyph: None,
            },
            |ui, user| self.step_history(ui, group, user, size, false),
        );
    }

    fn step_history(
        &mut self,
        ui: &mut Ui,
        group: &[Step<'_>],
        user: &mut HashSet<String>,
        size: i32,
        live: bool,
    ) {
        ui.column().w_fill().gap(space::MD).children(|ui| {
            for batch in group.chunk_by(Step::same_batch) {
                let first = &batch[0];
                let tail = live && batch.last().unwrap().item.id == group.last().unwrap().item.id;
                let running = batch.iter().rfind(|s| s.item.state == State::Streaming);
                // While the model digests the last command, replace its status in place.
                // Commit the count to the history when the next stage arrives.
                let thinking = tail
                    && running.is_none()
                    && first.item.kind == Kind::ToolCall
                    && first.item.state == State::Done
                    && !first.failed()
                    && first.glyph() != I::Image;
                if batch.len() == 1 && !thinking {
                    let i = first.item;
                    if i.kind == Kind::Progress && i.text.is_empty() && i.blocks.is_empty() {
                        if tail && !first.failed() {
                            waiting(ui);
                            continue;
                        }
                        if i.state == State::Done
                            && group.len() > 1
                            && (live || i.meta["duration_ms"].is_null())
                        {
                            continue;
                        }
                    }
                    ui.key(&i.id, |ui| self.step(ui, first, user, size, true));
                    if tail && i.state == State::Done && i.kind == Kind::Assistant {
                        waiting(ui);
                    }
                    continue;
                }

                let key = first.batch_key();
                let (title, glyph, state) = if thinking {
                    (tr!("thinking").into(), None, State::Streaming)
                } else if let Some(step) = running {
                    (step.activity().into(), Some(step.glyph()), State::Streaming)
                } else {
                    let icon = if batch.iter().all(|s| s.glyph() == first.glyph()) {
                        first.glyph()
                    } else {
                        I::FileSearch
                    };
                    (completed_title(batch), Some(icon), State::Done)
                };
                let label = StepLabel {
                    title: &title,
                    state,
                    glyph,
                };
                self.opening_step |= fold(ui, user, &key, false, label, |ui, user| {
                    ui.column()
                        .w_fill()
                        .pl(STEP_INDENT)
                        .gap(space::XS)
                        .children(|ui| {
                            let border = ui.theme().border;
                            ui.column()
                                .absolute()
                                .inset_y(space::XS)
                                .left(d::ICON / 2)
                                .w(1)
                                .bg(border)
                                .children(|_| {});
                            for step in batch {
                                ui.key(&step.item.id, |ui| self.step(ui, step, user, size, false));
                            }
                        });
                });
            }
        });
    }

    fn step(
        &mut self,
        ui: &mut Ui,
        step: &Step<'_>,
        user: &mut HashSet<String>,
        size: i32,
        standalone: bool,
    ) {
        let i = step.item;
        let busy = i.state == State::Streaming;
        let failed = step.failed();
        let t = ui.theme();
        if i.kind == Kind::Assistant {
            self.document(ui, i, size);
            return;
        }
        let mut title = if matches!(i.kind, Kind::Approval | Kind::Question) {
            if i.state == State::Done {
                tr!("answered").to_string()
            } else {
                tr!("request-expired").to_string()
            }
        } else if let Some(title) = i.meta["title"].as_str() {
            title.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            match i.kind {
                Kind::Plan => tr!("plan").into(),
                Kind::Diff => tr!("file-changes").into(),
                Kind::Attachment => tr!("generated-image").into(),
                Kind::ToolResult => tr!("output").into(),
                Kind::ToolCall => tr!(
                    "run-command",
                    command = i.text.lines().next().unwrap_or_default()
                ),
                _ => tr!("reasoning-summary").into(),
            }
        };
        let output = step.result.map_or("", |r| r.text.as_str());
        let activity = i.meta["activity"].as_str().unwrap_or_default();
        let ty = i.meta["type"].as_str().unwrap_or_default();
        let glyph = step.glyph();
        if i.kind == Kind::Progress {
            if busy {
                title = tr!("thinking").into();
            } else if activity == "thinking" {
                title = if i.state == State::Done {
                    tr!("thought")
                } else {
                    tr!("reasoning")
                }
                .into();
            }
        }
        if matches!(ty, "pi" | "claude") {
            let path = i.meta["path"].as_str().unwrap_or_default();
            let action = match activity {
                "read" => tr!("read"),
                "edit" => tr!("edit"),
                "write" => tr!("write"),
                "grep" | "find" => tr!("search"),
                "ls" => tr!("list-directory"),
                "bash" => tr!("bot-run-command"),
                _ => "",
            };
            if !action.is_empty() {
                title = format!("{action} {path}").trim_end().into();
            }
        }
        let plan = i.meta["plan"].as_array().filter(|p| !p.is_empty());
        if let Some(steps) = plan {
            let done = steps
                .iter()
                .filter(|entry| entry["status"] == "completed")
                .count();
            title = tr!("plan-progress", done = done, total = steps.len());
        }
        if failed {
            title.insert_str(0, tr!("failed-prefix"));
        }
        if let Some(ms) = i.meta["duration_ms"].as_u64() {
            if ms >= 1000 {
                title.push_str(&tr!(
                    "step-seconds",
                    seconds = format!("{:.1}", ms as f32 / 1000.)
                ));
            } else if activity == "thinking" {
                title.push_str(tr!("step-under-second"));
            }
        }
        if let Some(code) = i.meta["exit_code"].as_i64().filter(|c| *c != 0) {
            title.push_str(&tr!("step-exit-code", code = code));
        }
        // A metadata-only call still needs its original description when opened.
        let description = if standalone && i.kind == Kind::ToolCall && !failed && i.text.is_empty()
        {
            i.meta["title"].as_str().or_else(|| i.meta["path"].as_str())
        } else {
            None
        };
        // Keep arguments and paths out of the live timeline, even for a single call.
        if standalone && i.kind == Kind::ToolCall && !failed {
            if busy {
                title = step.activity().into();
            } else if i.state == State::Done {
                title = completed_title(std::slice::from_ref(step));
            }
        } else if !standalone
            && glyph == I::Terminal
            && (ty == "commandExecution" || ty.is_empty())
            && i.state == State::Done
            && !i.text.trim().is_empty()
        {
            title = tr!(
                "ran-command",
                command = i.text.lines().next().unwrap_or_default()
            );
        }
        let attachments =
            |item: &Item| !item.blocks.is_empty() || item.meta["images_omitted"] == true;
        let detail = description.is_some()
            || !i.text.is_empty()
            || !output.is_empty()
            || step.change.is_some()
            || attachments(i)
            || step.result.is_some_and(attachments)
            || plan.is_some();
        if !detail {
            let color = if failed { t.danger } else { t.muted_foreground };
            ui.row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .items_center()
                .gap(STEP_INDENT - d::STATUS_ICON)
                .children(|ui| {
                    ui.icon(if failed { I::Alert } else { glyph })
                        .size(d::STATUS_ICON)
                        .text_color(color);
                    let animate = busy && !failed && t.motion > 0. && ui.window_focused();
                    ui.text(&title)
                        .type_style(d::BODY)
                        .w_fill()
                        .truncate()
                        .text_color(if animate { t.foreground } else { color });
                    if animate {
                        shimmer(ui, &title, STEP_INDENT as f32, 0.);
                    }
                });
            return;
        }
        let key = step.fold_key("item");
        let image_view =
            ty == "imageView" && (attachments(i) || step.result.is_some_and(attachments));
        let show = (busy && i.kind == Kind::Plan) || image_view;
        let label = StepLabel {
            title: &title,
            state: if failed { State::Failed } else { i.state },
            glyph: Some(glyph),
        };
        self.opening_step |= fold(ui, user, &key, show, label, |ui, user| {
            ui.column()
                .w_fill()
                .pl(STEP_INDENT)
                .gap(space::SM)
                .pb(space::XS)
                .children(|ui| {
                    if image_view {
                        ui.column()
                            .absolute()
                            .inset_y(space::XS)
                            .left(d::ICON / 2)
                            .w(1)
                            .bg(t.border)
                            .children(|_| {});
                    }
                    if let Some(description) = description {
                        ui.text(description)
                            .type_style(d::LABEL)
                            .w_fill()
                            .selectable();
                    }
                    if let Some(entries) = plan {
                        if let Some(note) = i.meta["explanation"].as_str().filter(|s| !s.is_empty())
                        {
                            ui.text(note)
                                .type_style(d::LABEL)
                                .muted()
                                .w_fill()
                                .selectable();
                        }
                        for entry in entries {
                            let Some(text) = entry["step"].as_str() else {
                                continue;
                            };
                            let done = entry["status"] == "completed";
                            let current = entry["status"] == "inProgress" && busy;
                            ui.row()
                                .w_fill()
                                .items_start()
                                .gap(STEP_INDENT - d::STATUS_ICON)
                                .children(|ui| {
                                    if current {
                                        ui.icon(I::ArrowRight)
                                            .size(d::STATUS_ICON)
                                            .text_color(t.accent)
                                            .aria_label(tr!("current-step"));
                                    } else {
                                        ui.icon(if done { I::Check } else { I::Circle })
                                            .size(d::STATUS_ICON)
                                            .text_color(if done {
                                                t.accent
                                            } else {
                                                t.muted_foreground
                                            });
                                    }
                                    ui.text(text)
                                        .type_style(d::LABEL)
                                        .text_color(if current {
                                            t.foreground
                                        } else {
                                            t.muted_foreground
                                        })
                                        .w_fill()
                                        .selectable();
                                });
                        }
                    } else if i.kind == Kind::Progress {
                        let mut muted = t;
                        muted.foreground = t.muted_foreground;
                        ui.with_theme(muted, |ui| {
                            let viewport = ui.scroll().w_fill().max_h(248);
                            let viewport = if busy {
                                viewport.stick_to_end()
                            } else {
                                viewport
                            };
                            viewport.children(|ui| self.document(ui, i, (size - 1).max(12)));
                        });
                    } else if i.kind == Kind::Plan {
                        self.document(ui, i, size);
                    } else if i.kind == Kind::Diff {
                        self.opening_step |=
                            super::review::card(ui, &[i], user, &mut self.media, false);
                    } else if !i.text.is_empty() {
                        let label = if ty == "commandExecution"
                            || (ty.is_empty() && i.kind == Kind::ToolCall)
                        {
                            Code::Command
                        } else if matches!(
                            ty,
                            "pi" | "claude" | "acp" | "mcpToolCall" | "dynamicToolCall"
                        ) && i.meta["call_id"].is_string()
                        {
                            Code::Arguments
                        } else {
                            Code::Output
                        };
                        if let Some(cwd) = i.meta["cwd"].as_str().filter(|s| !s.is_empty()) {
                            ui.text(cwd)
                                .type_style(d::CAPTION)
                                .mono()
                                .muted()
                                .w_fill()
                                .truncate()
                                .tooltip(cwd);
                        }
                        literal(ui, label, &i.text);
                    }
                    if let Some(change) = step.change {
                        self.opening_step |=
                            super::review::card(ui, &[change], user, &mut self.media, false);
                    }
                    if !output.is_empty() {
                        literal(ui, if failed { Code::Error } else { Code::Output }, output);
                    }
                    for item in std::iter::once(i).chain(step.result) {
                        for (index, block) in item.blocks.iter().enumerate() {
                            ui.key((&item.id, index), |ui| {
                                if let Some(path) = block["path"].as_str() {
                                    self.media
                                        .card(ui, path, "", block["type"] == "image", false);
                                } else if let Some(data) = block["data"].as_str() {
                                    self.media.tool_image(ui, data, image_view);
                                }
                            });
                        }
                        if item.meta["images_omitted"] == true {
                            ui.text(tr!("image-limit")).muted().type_style(d::CAPTION);
                        }
                    }
                });
        });
    }
}

fn exploration(item: &Item) -> bool {
    item.kind == Kind::ToolCall
        && item.state == State::Done
        && matches!(
            item.meta["activity"].as_str(),
            Some("read" | "listFiles" | "search" | "find" | "ls" | "grep")
        )
}
