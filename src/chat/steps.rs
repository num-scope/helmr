use super::{Chat, HashMap, HashSet, I, Item, Kind, State, Typography, Ui, d, literal, space};
use crate::markdown::Code;
use crate::markdown::Document;

// The icon, gap and small button's leading padding make up one text indent.
const STEP_INDENT: i32 = d::BODY.size * 2;

// Keep the native text/button in charge of layout, hit testing and accessibility.
// Paint only the moving highlight over its visible glyphs.
pub(super) fn shimmer(ui: &mut Ui, label: &str, font: cpui::Font, left: i32, height: i32) {
    let theme = ui.theme();
    if theme.motion == 0. || !ui.window_focused() || label.is_empty() {
        return;
    }
    let room = ui.available_width() - left as f32;
    let fonts = ui.font_system();
    let width = fonts.measure(font, label);
    if width > room {
        return;
    }
    let metrics = fonts.metrics(font);
    let top = (height as f32 - metrics.ascent - metrics.descent) / 2.;
    let radius = (width * 0.35).clamp(24., 64.);
    let phase = (ui.elapsed().as_secs_f64() % 2.) as f32 / 2.;
    let center = phase * (width + 2. * radius) - radius;
    let mut lit = Vec::new();
    fonts.clusters(font, label, cpui::TextDirection::of(label), |cluster| {
        let distance = (cluster.x + cluster.width / 2. - center).abs() / radius;
        if distance < 1. {
            let light = 0.5 + 0.5 * (distance * std::f32::consts::PI).cos();
            lit.push((cluster.x, cluster.range, light));
        }
    });
    let layer = ui.row().absolute().left(left).top(0).children(|ui| {
        ui.canvas(width.ceil(), height)
            .pointer_events_none()
            .paint(|p| {
                for (x, range, light) in lit {
                    p.text(font, (x, top), &label[range], theme.foreground.alpha(light));
                }
            })
    });
    let rect = layer.rect();
    if rect.bottom() >= 0. && rect.y < ui.window_size().1 {
        ui.request_repaint_after(std::time::Duration::from_millis(40));
    }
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

    fn fold_key(&self, kind: &str) -> String {
        format!("{kind}/{}/{}", self.item.session, self.item.id)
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
        if exploration(step.item)
            && let Some(chunk) = group
                .chunk_by(|a, b| exploration(a.item) && exploration(b.item))
                .find(|chunk| chunk.len() > 1 && chunk.iter().any(|s| s.item.id == step.item.id))
        {
            open(chunk[0].fold_key("explore"));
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
        let mut review = vec![];
        let mut stopped = interrupted
            && active.is_none()
            && turn.last().map(|i| &i.id) == items.last().map(|i| &i.id);
        for i in turn {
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
        if stopped && (active.is_none() || active != turn[0].turn_id.as_deref()) {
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

struct StepLabel<'a> {
    title: &'a str,
    state: State,
    glyph: I,
    live: bool,
}

fn fold(
    ui: &mut Ui,
    user: &mut HashSet<String>,
    key: &str,
    auto: bool,
    label: StepLabel<'_>,
) -> Option<f32> {
    let StepLabel {
        title,
        state,
        glyph,
        live,
    } = label;
    let busy = state == State::Streaming;
    let failed = state == State::Failed;
    let closed = format!("-{key}");
    let open = user.contains(key) || (auto && !user.contains(&closed));
    let t = ui.theme();
    let sweep = busy
        && (live || (!open && key.starts_with("steps/")))
        && t.motion > 0.
        && ui.window_focused();
    let clicked = ui
        .row()
        .w_fill()
        .items_center()
        .gap(space::XS)
        .children(|ui| {
            if busy && key.starts_with("steps/") {
                d::spinner(ui, d::STATUS_ICON, tr!("in-progress"));
            } else {
                ui.icon(if failed { I::Alert } else { glyph })
                    .size(d::STATUS_ICON)
                    .text_color(if failed {
                        t.danger
                    } else if busy {
                        t.accent
                    } else {
                        t.muted_foreground
                    });
            }
            let max = ((ui.available_width() - 64.) / d::LABEL.size as f32).max(6.) as usize;
            let mut label = String::new();
            let mut width = 0;
            for c in title.chars() {
                width += if c.is_ascii() { 1 } else { 2 };
                if width > max * 2 {
                    label.push('…');
                    break;
                }
                label.push(c);
            }
            let mut theme = t;
            theme.foreground = if failed {
                t.danger
            } else if busy && !sweep {
                t.foreground
            } else {
                t.muted_foreground
            };
            let clicked = ui.with_theme(theme, |ui| {
                ui.button(&label)
                    .icon_end(if open {
                        I::ChevronDown
                    } else {
                        I::ChevronRight
                    })
                    .ghost()
                    .small()
                    .aria_label(format!(
                        "{} · {}",
                        if open { tr!("collapse") } else { tr!("expand") },
                        title
                    ))
                    .clicked()
            });
            if sweep {
                shimmer(
                    ui,
                    &label,
                    cpui::Font::ui(t.font_size_sm),
                    STEP_INDENT,
                    d::SMALL_CONTROL,
                );
            }
            clicked
        });
    if clicked {
        if open {
            user.remove(key);
            user.insert(closed);
        } else {
            user.remove(&closed);
            user.insert(key.into());
        }
        ui.request_repaint();
    }
    let expanded = open != clicked;
    let shown = crate::motion::state(ui, ("expanded", key), expanded);
    expanded.then_some(shown)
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
        let cached = self.cache.entry(key).or_insert_with(|| {
            let mut body = Document::parse(text, dark, !streaming);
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
                let fade = streaming
                    && item.kind == Kind::Assistant
                    && ui.theme().motion > 0.
                    && ui.window_focused()
                    && cached.dark == dark;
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
        active_turn: Option<&str>,
        following: &[Row<'_>],
        user: &mut HashSet<String>,
        size: i32,
    ) {
        let first = group[0].item;
        let active = active_turn.is_some()
            && active_turn == first.turn_id.as_deref()
            && following
                .iter()
                .all(|row| matches!(row, Row::Task(_) | Row::PendingChange(_)));
        let key = group[0].fold_key("steps");
        let failures = group
            .iter()
            .filter(|s| s.item.state == State::Failed)
            .count();
        let interrupted = group.iter().any(|s| s.item.state == State::Cancelled);
        let count = group.len();
        let elapsed = first.meta["turn_started_at"].as_u64().map(|start| {
            let end = if active {
                ui.request_repaint_after(std::time::Duration::from_secs(1));
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64
            } else {
                group
                    .iter()
                    .filter_map(|s| s.item.meta["updated_at"].as_u64())
                    .max()
                    .unwrap_or(start)
            };
            let seconds = end.saturating_sub(start) / 1000;
            match seconds {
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
            }
        });
        let title = if failures > 0 {
            tr!("steps-with-failures", count = count, failures = failures)
        } else if interrupted {
            tr!("steps", count = count)
        } else if let Some(elapsed) = elapsed {
            if active {
                tr!("working-elapsed", elapsed = elapsed)
            } else {
                tr!("elapsed-steps", elapsed = elapsed, count = count)
            }
        } else if active {
            tr!("working-steps", count = count)
        } else {
            tr!("completed-steps", count = count)
        };
        // A plan can remain in progress while the agent runs several tools.
        // Highlight one activity, falling back to the summary when it is folded.
        let current = group.iter().rfind(|s| {
            s.item.state == State::Streaming
                && matches!(s.item.kind, Kind::Progress | Kind::ToolCall)
        });
        // A steer splits the steps into groups that share the same final reply.
        let unanswered_failure = failures > 0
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
        let expanded = fold(
            ui,
            user,
            &key,
            active || unanswered_failure,
            StepLabel {
                title: &title,
                state: if failures > 0 {
                    State::Failed
                } else if active {
                    State::Streaming
                } else {
                    State::Done
                },
                glyph: I::Clock,
                live: current.is_none(),
            },
        );
        ui.separator();
        let Some(shown) = expanded else {
            return;
        };
        ui.column()
            .opacity(shown)
            .w_fill()
            .pt(space::SM)
            .gap(space::XS)
            .children(|ui| {
                for group in group.chunk_by(|a, b| exploration(a.item) && exploration(b.item)) {
                    if let [step] = group {
                        let live = active && current.is_some_and(|s| s.item.id == step.item.id);
                        ui.key(&step.item.id, |ui| self.step(ui, step, user, size, live));
                        continue;
                    }
                    let key = group[0].fold_key("explore");
                    let label = StepLabel {
                        title: &tr!("file-activity-count", count = group.len()),
                        state: State::Done,
                        glyph: I::FileSearch,
                        live: false,
                    };
                    if let Some(shown) = fold(ui, user, &key, false, label) {
                        ui.column()
                            .opacity(shown)
                            .w_fill()
                            .pl(STEP_INDENT)
                            .gap(space::XS)
                            .children(|ui| {
                                for step in group {
                                    ui.key(&step.item.id, |ui| {
                                        self.step(ui, step, user, size, false)
                                    });
                                }
                            });
                    }
                }
            });
    }
    fn step(
        &mut self,
        ui: &mut Ui,
        step: &Step<'_>,
        user: &mut HashSet<String>,
        size: i32,
        live: bool,
    ) {
        let i = step.item;
        let busy = i.state == State::Streaming;
        let failed = i.state == State::Failed;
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
        if ty == "pi" {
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
        let attachments =
            |item: &Item| !item.blocks.is_empty() || item.meta["images_omitted"] == true;
        let detail = !i.text.is_empty()
            || !output.is_empty()
            || step.change.is_some()
            || attachments(i)
            || step.result.is_some_and(attachments)
            || plan.is_some();
        if !detail {
            ui.row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .items_center()
                .gap(STEP_INDENT - d::STATUS_ICON)
                .children(|ui| {
                    ui.icon(if failed { I::Alert } else { glyph })
                        .size(d::STATUS_ICON)
                        .text_color(if failed {
                            t.danger
                        } else if busy {
                            t.accent
                        } else {
                            t.muted_foreground
                        });
                    ui.text(&title)
                        .type_style(d::LABEL)
                        .w_fill()
                        .truncate()
                        .text_color(if failed { t.danger } else { t.muted_foreground });
                    if live {
                        let font = cpui::Font::new(d::CHAT_FONT, d::LABEL.size as f32);
                        shimmer(ui, &title, font, STEP_INDENT, d::SMALL_CONTROL);
                    }
                });
            return;
        }
        let key = step.fold_key("item");
        let show = busy && matches!(i.kind, Kind::Progress | Kind::Plan);
        let label = StepLabel {
            title: &title,
            state: i.state,
            glyph,
            live,
        };
        let Some(shown) = fold(ui, user, &key, show, label) else {
            return;
        };
        ui.column()
            .opacity(shown)
            .w_fill()
            .pl(STEP_INDENT)
            .gap(space::SM)
            .pb(space::XS)
            .children(|ui| {
                if let Some(entries) = plan {
                    if let Some(note) = i.meta["explanation"].as_str().filter(|s| !s.is_empty()) {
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
                    super::review::card(ui, &[i], user, &mut self.media, false);
                } else if !i.text.is_empty() {
                    let label = if ty == "commandExecution"
                        || (ty.is_empty() && i.kind == Kind::ToolCall)
                    {
                        Code::Command
                    } else if matches!(ty, "pi" | "acp" | "mcpToolCall" | "dynamicToolCall")
                        && i.meta["call_id"].is_string()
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
                    super::review::card(ui, &[change], user, &mut self.media, false);
                }
                if !output.is_empty() {
                    literal(ui, if failed { Code::Error } else { Code::Output }, output);
                }
                for item in std::iter::once(i).chain(step.result) {
                    for block in &item.blocks {
                        if let Some(path) = block["path"].as_str() {
                            self.media
                                .card(ui, path, "", block["type"] == "image", false);
                        } else if let Some(data) = block["data"].as_str() {
                            self.media.tool_image(ui, data);
                        }
                    }
                    if item.meta["images_omitted"] == true {
                        ui.text(tr!("image-limit")).muted().type_style(d::CAPTION);
                    }
                }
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
