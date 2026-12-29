use super::{steps::Row, *};
use crate::{Prefs, Summary, bot::Preset, state::Timeline};

pub(super) enum Event {
    Open(String),
    Retry(String),
    Stop(String),
    Answer(Item, &'static str),
    Draft(String, String),
    Cite(String, String),
}

impl Event {
    pub(super) fn apply(self, m: &mut Model) {
        match self {
            Self::Open(id) => m.select(id),
            Self::Retry(id) => m.retry_task(id),
            Self::Stop(id) => m.interrupt_session(id),
            Self::Answer(item, decision) => m.answer(&item, decision),
            Self::Draft(session, reply) => {
                if session != m.prefs.selected {
                    m.select(session.clone());
                }
                let draft = m.drafts.entry(session).or_default();
                if !draft.is_empty() {
                    draft.push_str("\n\n");
                }
                draft.push_str(&reply);
                m.focus = true;
            }
            Self::Cite(task, text) => {
                let Some(link) = m.prefs.task_links.get(&task) else {
                    return;
                };
                if m.pending.contains(&link.source) || !m.summaries.contains_key(&link.source) {
                    return;
                }
                let source = link.source.clone();
                if let Some(seq) = m.summaries[&task].last_completed_seq {
                    m.prefs.read.insert(task.clone(), seq);
                    m.prefs.save();
                }
                let draft = m.drafts.entry(source.clone()).or_default();
                if !draft.is_empty() {
                    draft.push_str("\n\n");
                }
                draft.push_str(&format!(
                    "> {}\n> {}\n\n",
                    m.prefs.agent_name(&m.summaries[&task]),
                    text.replace('\n', "\n> ")
                ));
                if source != m.prefs.selected {
                    m.select(source);
                }
                m.focus = true;
            }
        }
    }
}

pub(super) fn context(ui: &mut Ui, m: &mut Model, issue: Option<&str>) {
    let t = ui.theme();
    if let Some(issue) = issue {
        ui.text(issue)
            .w_fill()
            .type_style(d::CAPTION)
            .text_color(t.warning);
    }
    let key = &m.prefs.selected;
    if let Some((_, quote)) = m.quotes.get(key) {
        let remove = ui
            .row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                ui.column()
                    .w(3)
                    .h(d::LABEL.line + 2)
                    .rounded(space::XXS)
                    .bg(t.accent)
                    .children(|_| {});
                let preview = ui
                    .text(quote.trim().lines().next().unwrap_or(""))
                    .type_style(d::LABEL)
                    .w_fill()
                    .truncate()
                    .muted()
                    .response();
                if preview.hovered() {
                    ui.tooltip(&preview, quote.chars().take(320).collect::<String>());
                }
                !m.pending.contains(key) && icon(ui, I::Close, tr!("remove-quote"))
            });
        if remove {
            m.quotes.remove(key);
            m.focus = true;
            ui.request_repaint();
        }
    }
}

pub(super) fn insert<'a>(
    rows: &mut Vec<Row<'a>>,
    parent: &str,
    prefs: &Prefs,
    sessions: &'a HashMap<String, Summary>,
) {
    let mut jobs = prefs
        .task_links
        .iter()
        .filter(|(_, link)| link.source == parent)
        .filter_map(|(id, link)| Some((link.after.as_deref(), sessions.get(id)?)))
        .collect::<Vec<_>>();
    if jobs.is_empty() {
        return;
    }
    jobs.sort_by_key(|(_, s)| (s.updated_at, &s.id));
    let mut by_message: HashMap<&str, Vec<_>> = HashMap::new();
    let mut tail = vec![];
    for (anchor, task) in jobs {
        if let Some(id) = anchor {
            by_message.entry(id).or_default().push(Row::Task(task));
        } else {
            tail.push(Row::Task(task));
        }
    }
    for row in std::mem::take(rows) {
        let group = by_message.remove(row.key().1);
        rows.push(row);
        if let Some(group) = group {
            rows.extend(group);
        }
    }
    // Anchors outside loaded history remain accessible until their page arrives.
    tail.extend(by_message.into_values().flatten());
    tail.sort_by_key(|r| match r {
        Row::Task(s) => (s.updated_at, &s.id),
        _ => unreachable!(),
    });
    rows.extend(tail);
}

pub(super) fn latest(view: &Timeline) -> Option<&Item> {
    view.items.iter().rev().find(|i| {
        matches!(i.kind, Kind::User | Kind::Error)
            || i.state == State::Cancelled
            || (i.kind == Kind::Assistant
                && (i.state == State::Failed
                    || !i.text.trim().is_empty()
                    || i.meta["questions"].is_array()))
    })
}

pub(super) fn result(view: &Timeline) -> Option<&str> {
    let item = latest(view)?;
    (!view.interrupted
        && item.kind == Kind::Assistant
        && item.state == State::Done
        && !item.meta["questions"].is_array())
    .then_some(item.text.as_str())
}

pub(super) fn retry_label(task: &Summary) -> &'static str {
    if task.status == Status::Failed {
        tr!("bot-retry-new-task")
    } else {
        tr!("retry")
    }
}

pub(super) fn card(
    ui: &mut Ui,
    task: &Summary,
    view: Option<&Timeline>,
    bot: Option<&Preset>,
    online: bool,
    pending: &HashSet<String>,
    answers: &mut questions::Answers,
) -> Option<Event> {
    let t = ui.theme();
    let view = view.filter(|v| v.synced && v.seq >= task.seq);
    let status = task.status;
    let last = view.and_then(latest);
    let can_retry = online
        && view
            .and_then(|v| crate::state::failed_request(task, v))
            .is_some();
    let name = task
        .bot_name
        .as_deref()
        .or_else(|| bot.map(|b| b.name.as_str()))
        .unwrap_or(tr!("bots"));
    let badge = match status {
        _ if !online => Some((tr!("connection-lost"), t.muted_foreground)),
        Status::Working => Some((tr!("in-progress"), t.accent)),
        Status::Blocked => Some((tr!("needs-attention"), t.warning)),
        Status::Failed => None,
        Status::Closed => Some((tr!("chat-closed"), t.muted_foreground)),
        Status::Idle
            if last.is_some_and(|item| item.kind == Kind::Error || item.state == State::Failed) =>
        {
            None
        }
        Status::Idle
            if view.is_some_and(|v| v.interrupted)
                || last.is_some_and(|item| {
                    item.state == State::Cancelled || item.kind == Kind::User
                }) =>
        {
            Some((tr!("stopped"), t.muted_foreground))
        }
        Status::Idle if task.last_completed_seq.is_some() => Some((tr!("completed"), t.success)),
        Status::Idle => Some((tr!("idle"), t.muted_foreground)),
    };
    let mut event = None;
    ui.column()
        .w_fill()
        .rounded(radius::PANEL)
        .border(1, t.border)
        .p(space::MD)
        .gap(space::SM)
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    if let Some(bot) = bot {
                        crate::bot::avatar(ui, bot, d::SMALL_CONTROL);
                    } else {
                        ui.icon(I::Layers).size(d::ICON);
                    }
                    ui.column().w_fill().children(|ui| {
                        ui.text(name)
                            .type_style(d::CONTROL)
                            .font_medium()
                            .w_fill()
                            .truncate();
                        ui.text(format!(
                            "{} · {}",
                            crate::folder(&task.cwd),
                            crate::session_title(task)
                        ))
                        .type_style(d::CAPTION)
                        .muted()
                        .w_fill()
                        .truncate();
                    });
                    if let Some((label, ink)) = badge {
                        if online && status == Status::Working {
                            d::spinner(ui, d::STATUS_ICON, label);
                        }
                        ui.text(label).type_style(d::CAPTION).text_color(ink);
                    }
                });
            let action = view.and_then(|v| v.pending().map(|item| (v, item)));
            let error = last.filter(|i| {
                i.kind == Kind::Error && matches!(status, Status::Idle | Status::Failed)
            });
            let reply = if status == Status::Idle {
                view.and_then(result)
            } else {
                None
            };
            if matches!(status, Status::Working | Status::Blocked)
                && let Some((v, item)) = action
            {
                event = ui.key(&item.id, |ui| {
                    super::action(ui, answers, v, online, pending)
                });
            } else if status == Status::Idle
                && let Some(item) = last.filter(|i| {
                    i.kind == Kind::Assistant
                        && i.state == State::Done
                        && i.meta["questions"].is_array()
                })
            {
                if !item.text.is_empty() {
                    ui.text(&item.text)
                        .w_fill()
                        .type_style(d::LABEL)
                        .selectable();
                }
                event = questions::inline(ui, answers, item, pending.contains(&task.id));
            } else if let Some(text) = reply {
                let mut preview = text.chars().take(200).collect::<String>();
                if preview.len() < text.len() {
                    preview.push('…');
                }
                ui.text(preview.split_whitespace().collect::<Vec<_>>().join(" "))
                    .type_style(d::LABEL)
                    .w_fill()
                    .selectable();
            } else if let Some(error) = error {
                ui.text(&error.text)
                    .type_style(d::CAPTION)
                    .text_color(t.danger)
                    .w_fill()
                    .line_clamp(2);
            } else if online
                && view.is_none()
                && matches!(status, Status::Idle | Status::Blocked | Status::Failed)
            {
                ui.text(tr!("bot-syncing-chat"))
                    .type_style(d::CAPTION)
                    .muted();
            }
            ui.row()
                .w_fill()
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    if let Some(reply) = reply
                        && ui
                            .button(tr!("cite-result"))
                            .icon(I::Quote)
                            .small()
                            .outline()
                            .clicked()
                    {
                        event = Some(Event::Cite(task.id.clone(), reply.to_owned()));
                    }
                    if status == Status::Working
                        && action.is_none()
                        && task.active_turn_id.is_some()
                        && ui
                            .button(tr!("stop-task"))
                            .icon(I::Stop)
                            .small()
                            .ghost()
                            .disabled(!online)
                            .clicked()
                    {
                        event = Some(Event::Stop(task.id.clone()));
                    }
                    if !can_retry {
                        ui.spacer();
                    }
                    if ui
                        .button(tr!("open-task"))
                        .small()
                        .ghost()
                        .icon(I::ArrowUpRight)
                        .clicked()
                    {
                        event = Some(Event::Open(task.id.clone()));
                    }
                    if can_retry {
                        ui.spacer();
                        if ui
                            .button(retry_label(task))
                            .icon(I::Refresh)
                            .small()
                            .outline()
                            .disabled(pending.contains(&task.id))
                            .clicked()
                        {
                            event = Some(Event::Retry(task.id.clone()));
                        }
                    }
                });
        });
    event
}
