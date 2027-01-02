pub(crate) mod commands;
pub(crate) mod completion;
mod controls;
mod mods;
pub(crate) mod questions;
mod quotes;
mod recall;
pub(crate) mod resume;
mod review;
mod steps;
mod tasks;
mod turns;
use super::{I, Model, actions, brand, icon};
use crate::design::{self as d, Typography, radius, space};
use crate::markdown::{Document, literal};
use crate::state::SendMode;
use cpui::{Key, Response, Shortcut, Ui};
use helmr_protocol::{Item, Kind, State, Status};
use std::collections::{HashMap, HashSet};
pub(crate) use steps::first_reply_seq;

const COMPOSER_GAP: i32 = space::XS;
const QUOTE_BAR_WIDTH: i32 = 3;

fn page_column<'u, 'a>(ui: &'u mut Ui<'a>, full_width: bool) -> cpui::Container<'u, 'a> {
    ui.column()
        .w_fill()
        .when(!full_width, |column| column.max_w(d::CONTENT_WIDTH))
}

struct CachedDocument {
    seq: u64,
    dark: bool,
    body: Document,
    quote: Option<String>,
}

#[derive(Default)]
pub struct Chat {
    cache: HashMap<(String, String), CachedDocument>,
    opening_step: bool,
    jump: Option<quotes::Jump>,
    pub(super) media: crate::media::Media,
    input: Option<Response>,
    editor: String,
    recall: Option<recall::Preview>,
    menu: completion::Menu,
    pub bots: crate::bot::Panel,
    controls: controls::Controls,
    composing: bool,
    focus_end: bool,
}

fn quote_row(
    ui: &mut Ui,
    quote: &str,
    expanded: bool,
    action: impl FnOnce(&mut Ui) -> bool,
) -> (bool, bool) {
    let accent = ui.theme().accent;
    ui.row()
        .w_fill()
        .gap(space::SM)
        .when(!expanded, |row| row.items_center())
        .children(|ui| {
            ui.column()
                .w(QUOTE_BAR_WIDTH)
                .h(d::LABEL.line + 2)
                .when(expanded, |bar| bar.h_fill())
                .rounded(space::XXS)
                .bg(accent)
                .children(|_| {});
            let text = if expanded {
                quote
            } else {
                quote.trim().lines().next().unwrap_or("")
            };
            let label = ui.text(text).type_style(d::LABEL).w_fill().muted();
            let preview = if expanded { label } else { label.truncate() }
                .selectable()
                .aria_description(tr!("jump-to-quote"))
                .response();
            if preview.hovered() {
                let hint = tr!("jump-to-quote");
                if expanded {
                    ui.tooltip(&preview, hint);
                } else {
                    ui.tooltip(
                        &preview,
                        format!("{}\n{hint}", quote.chars().take(320).collect::<String>()),
                    );
                }
            }
            // Dragging across the preview should still select text without navigating.
            let pointer = ui.pointer();
            let pressed = ui.input().pressed && preview.pressed();
            let start = ui.local_mut(
                ("quote-press", preview.id()),
                || None,
                |start| {
                    if pressed {
                        *start = pointer;
                    }
                    *start
                },
            );
            let dragged = start
                .zip(pointer)
                .is_some_and(|((x, y), (a, b))| (x - a).hypot(y - b) >= 3.);
            (crate::click(ui, &preview) && !dragged, action(ui))
        })
}

fn sent_quote(ui: &mut Ui, quote: &str) -> bool {
    let expanded = ui.local("quote-expanded", || false);
    let font = cpui::Font::new(d::CHAT_FONT, d::LABEL.size as f32);
    let width = ui.available_width() - (QUOTE_BAR_WIDTH + space::SM) as f32;
    let clipped = quote.contains('\n') || ui.font_system().measure(font, quote) > width;
    let (jump, toggle) = quote_row(ui, quote, expanded, |ui| {
        if expanded {
            icon(ui, I::ChevronUp, tr!("collapse-quote"))
        } else {
            clipped && icon(ui, I::ChevronDown, tr!("expand-quote"))
        }
    });
    if toggle {
        ui.local_mut("quote-expanded", || false, |v| *v = !expanded);
        ui.request_repaint();
    }
    jump
}

fn composer_button(
    ui: &mut Ui,
    icon: I,
    label: &str,
    hint: &str,
    enabled: bool,
    busy: bool,
) -> bool {
    let t = ui.theme();
    let stop = matches!(icon, I::Stop);
    ui.key(("composer-action", stop), |ui| {
        ui.stack()
            .size(d::ROW, d::ROW)
            .items_center()
            .justify_center()
            .children(|ui| {
                let hit = ui
                    .button("")
                    .aria_label(label)
                    .ghost()
                    .w_fill()
                    .disabled(!enabled)
                    .tooltip(hint)
                    .response();
                let hover = crate::motion::state(ui, "hover", enabled && hit.hovered());
                let pressed =
                    crate::motion::state(ui, "pressed", t.motion > 0. && enabled && hit.pressed());
                let ready = crate::motion::state(ui, "enabled", enabled);
                let bg = if stop {
                    t.foreground.alpha(0.12).mix(t.danger.alpha(0.18), hover)
                } else {
                    t.foreground.mix(t.accent, hover).alpha(0.23 + 0.77 * ready)
                };
                let ink = if !stop {
                    t.background
                } else if enabled {
                    t.foreground
                } else {
                    t.muted_foreground
                };
                ui.canvas(d::ROW, d::ROW)
                    .pointer_events_none()
                    .paint(move |p| {
                        let size = d::ROW as f32;
                        let pad = 1.5 * pressed;
                        let glyph = d::SEND_ICON as f32 - 2. * pressed;
                        let inset = (size - glyph) / 2.;
                        let side = size - 2. * pad;
                        p.rounded(cpui::Rect::new(pad, pad, side, side), side / 2., bg);
                        if !busy {
                            p.icon(icon, cpui::Rect::new(inset, inset, glyph, glyph), ink);
                        }
                    });
                if busy {
                    d::spinner(ui, d::ICON, tr!("sending"));
                }
                hit.clicked()
            })
    })
}

impl Chat {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        modal: bool,
        git: &mut crate::worktree::Panel,
    ) {
        self.media.enter(m);
        let key = m.prefs.selected.clone();
        let fresh = key.is_empty();
        let status = m.summaries.get(&key).map_or(Status::Idle, |s| s.status);
        if !m.error.is_empty() {
            let t = ui.theme();
            let shown = crate::motion::enter(ui, "error");
            ui.row()
                .w_fill()
                .opacity(shown)
                .translate(0, -4. * (1. - shown))
                .px(space::XL)
                .py(space::SM)
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    ui.icon(I::Alert).size(d::ICON).text_color(t.warning);
                    ui.text(&m.error)
                        .w_fill()
                        .type_style(d::CAPTION)
                        .selectable();
                    if !m.online
                        && !m.prefs.host.is_empty()
                        && ui.button(tr!("reconnect")).small().outline().clicked()
                    {
                        m.next_host = Some(m.prefs.host.clone());
                    }
                    if icon(ui, I::Close, tr!("dismiss")) {
                        m.error.clear();
                    }
                });
        }
        ui.key((m.compose_key().to_owned(), m.prefs.folder.clone()), |ui| {
            if fresh {
                let lift = (ui.window_size().1 - 440.).clamp(0., 64.);
                ui.column()
                    .fill()
                    .px(space::XXL)
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        page_column(ui, m.prefs.settings.full_width)
                            .items_center()
                            .gap(space::XXL)
                            .pb(lift)
                            .children(|ui| {
                                ui.column().items_center().gap(space::MD).children(|ui| {
                                    if let Some(bot) = m.choice().filter(|b| !b.id.is_empty()) {
                                        crate::bot::welcome(ui, m, bot);
                                    } else {
                                        brand(ui, d::WELCOME_MARK);
                                        // Balance the half-em of trailing space in the full-width question mark.
                                        ui.text(tr!("what-would-you-like-to-do"))
                                            .ml(d::DISPLAY.size / 2)
                                            .font_semibold()
                                            .type_style(d::DISPLAY)
                                            .letter_spacing(0.3);
                                    }
                                });
                                ui.key("composer", |ui| self.composer(ui, m, status, modal, git));
                            });
                    });
            } else {
                if let Some(source) = m
                    .prefs
                    .task_links
                    .get(&key)
                    .and_then(|link| m.summaries.get(&link.source))
                {
                    let view = m.timelines.get(&key).filter(|v| {
                        v.synced && m.summaries.get(&key).is_some_and(|s| v.seq >= s.seq)
                    });
                    let mut event = None;
                    ui.row()
                        .w_fill()
                        .px(space::XXL)
                        .pt(space::SM)
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            if ui
                                .button(tr!("source-chat"))
                                .icon(I::ChevronLeft)
                                .ghost()
                                .small()
                                .clicked()
                            {
                                event = Some(tasks::Event::Open(source.id.clone()));
                            }
                            ui.text(crate::session_title(source))
                                .w_fill()
                                .truncate()
                                .type_style(d::CAPTION)
                                .muted();
                            if status == Status::Idle
                                && let Some(answer) = view.and_then(tasks::result)
                                && ui
                                    .button(tr!("cite-result"))
                                    .small()
                                    .ghost()
                                    .icon(I::Quote)
                                    .disabled(m.pending.contains(&source.id))
                                    .clicked()
                            {
                                self.focus_end = true;
                                event = Some(tasks::Event::Cite(key.clone(), answer.to_owned()));
                            }
                        });
                    if let Some(event) = event {
                        event.apply(m);
                        return;
                    }
                }
                self.timeline(ui, m, &key, modal);
                if m.prefs.selected != key {
                    return;
                }
                let view = m.timelines.get(&key);
                let pending = view.and_then(|t| t.pending());
                let session = m.summaries.get(&key);
                let open_elsewhere = session.is_some_and(|s| s.open_elsewhere);
                let waiting = status == Status::Working
                    && view.is_none_or(|t| t.items.is_empty())
                    && session.is_some_and(|s| s.active_turn_id.is_some());
                let opening = status == Status::Working
                    && view.is_none_or(|t| t.items.is_empty())
                    && session.is_some_and(|s| s.title.is_some() && s.active_turn_id.is_none());
                let ended = matches!(status, Status::Failed | Status::Closed);
                let bottom = if pending.is_some() || ended {
                    space::SM
                } else {
                    COMPOSER_GAP
                };
                ui.column()
                    .w_fill()
                    .items_center()
                    .px(space::XXL)
                    .pt(space::SM)
                    .pb(bottom)
                    .children(|ui| {
                        page_column(ui, m.prefs.settings.full_width)
                            .gap(space::SM)
                            .children(|ui| {
                                if open_elsewhere {
                                    resume::open_elsewhere(ui, m, status);
                                    return;
                                }
                                if opening {
                                    ui.row().items_center().gap(space::SM).children(|ui| {
                                        d::spinner(ui, d::ICON, tr!("loading-chat-history"));
                                        ui.text(tr!("loading-chat-history"))
                                            .type_style(d::CAPTION)
                                            .muted();
                                    });
                                    return;
                                }
                                self.queue(ui, m, &key);
                                if let Some(item) = m.timelines.get(&key).and_then(|t| t.pending())
                                {
                                    let view = &m.timelines[&key];
                                    let blocking = item.meta["blocking"] != false;
                                    if let Some(event) = ui.key(&item.id, |ui| {
                                        action(
                                            ui,
                                            &mut m.answers,
                                            view,
                                            m.online,
                                            &m.pending,
                                            RequestPlacement::Composer,
                                        )
                                    }) {
                                        event.apply(m);
                                    }
                                    if blocking && m.delegate_target().is_none() {
                                        return;
                                    }
                                } else if waiting {
                                    steps::waiting(ui);
                                }
                                if ended {
                                    ui.row().w_fill().gap(space::SM).items_center().children(
                                        |ui| {
                                            ui.text(if status == Status::Closed {
                                                tr!("chat-closed")
                                            } else {
                                                tr!("chat-disconnected")
                                            })
                                            .muted();
                                            ui.spacer();
                                            if status == Status::Failed
                                                && m.timelines.get(&key).is_some_and(|t| t.resume)
                                            {
                                                let ready = m.online && !m.pending.contains(&key);
                                                if let Some(s) = m.summaries.get(&key)
                                                    && m.composer_capabilities(&s.provider)
                                                        .is_some_and(|c| c.permission_change)
                                                {
                                                    let provider = s.provider.clone();
                                                    let mode = s.settings.permission_mode.clone();
                                                    self.controls.permission(
                                                        ui,
                                                        m,
                                                        &provider,
                                                        mode.as_deref(),
                                                        true,
                                                        ready,
                                                    );
                                                }
                                                if ui
                                                    .button(tr!("bot-resume-chat"))
                                                    .icon(I::Refresh)
                                                    .outline()
                                                    .disabled(!ready)
                                                    .clicked()
                                                {
                                                    m.resume();
                                                }
                                            }
                                            if ui.button(tr!("new-chat")).primary().clicked() {
                                                m.new_chat();
                                            }
                                        },
                                    );
                                } else {
                                    ui.key("composer", |ui| {
                                        self.composer(ui, m, status, modal, git)
                                    });
                                }
                            });
                    });
            }
        });
    }

    fn queue(&mut self, ui: &mut Ui, m: &mut Model, key: &str) {
        let Some(view) = m.timelines.get(key).filter(|t| !t.queue.is_empty()) else {
            return;
        };
        let mut cancel = None;
        let mut edit = None;
        let mut steer = None;
        let can_edit = !m.pending.contains(key)
            && m.delegate_target().is_none()
            && view
                .pending()
                .is_none_or(|item| item.meta["blocking"] == false);
        let can_steer = m.steer_turn(key).is_some();
        let steering = view.steering();
        let t = ui.theme();
        crate::motion::page(ui, "queue")
            .w_fill()
            .rounded(radius::ROW)
            .bg(t.muted)
            .px(space::SM)
            .py(space::XS)
            .children(|ui| {
                let visible = if ui.window_size().1 < 540. { 1 } else { 3 };
                ui.scroll()
                    .w_fill()
                    .gap(space::XS)
                    .max_h(d::SMALL_CONTROL * visible + space::XS * (visible - 1))
                    .children(|ui| {
                        for (i, message) in view.queue.iter().enumerate() {
                            ui.row()
                                .w_fill()
                                .items_center()
                                .gap(space::SM)
                                .h(d::SMALL_CONTROL)
                                .children(|ui| {
                                    let position = tr!(
                                        "queued-position",
                                        index = i + 1,
                                        total = view.queue.len()
                                    );
                                    let (_, marker) = ui
                                        .row()
                                        .gap(space::XS)
                                        .items_center()
                                        .children_with_response(|ui| {
                                            ui.icon(I::Clock)
                                                .size(d::STATUS_ICON)
                                                .text_color(t.muted_foreground);
                                            ui.text(format_args!("{}/{}", i + 1, view.queue.len()))
                                                .type_style(d::CAPTION)
                                                .muted()
                                                .aria_label(&position);
                                        });
                                    if marker.hovered() {
                                        ui.tooltip(&marker, &position);
                                    }
                                    if !message.attachments.is_empty() {
                                        ui.icon(I::Paperclip).size(d::STATUS_ICON);
                                        ui.text(message.attachments.len())
                                            .type_style(d::LABEL)
                                            .muted();
                                    }
                                    let line = message.text.lines().next().unwrap_or("");
                                    let preview = ui
                                        .text(line)
                                        .type_style(d::LABEL)
                                        .w_fill()
                                        .truncate()
                                        .response();
                                    if preview.hovered() {
                                        let font = cpui::Font::ui(t.text_size(d::LABEL.size));
                                        if message.text.lines().nth(1).is_some()
                                            || ui.font_system().measure(font, line)
                                                > preview.rect().w
                                        {
                                            ui.tooltip(
                                                &preview,
                                                message.text.chars().take(280).collect::<String>(),
                                            );
                                        }
                                    }
                                    let disabled = !m.online
                                        || !view.synced
                                        || m.pending.contains(&message.id)
                                        || message.steering.is_some();
                                    if message.steering.is_some() {
                                        d::spinner(ui, d::STATUS_ICON, tr!("sending"));
                                    }
                                    if can_steer {
                                        let button = ui
                                            .button(tr!("steer"))
                                            .outline()
                                            .small()
                                            .aria_label(tr!("steer-queued", index = i + 1))
                                            .disabled(disabled || steering)
                                            .response();
                                        if button.hovered() {
                                            ui.tooltip(&button, tr!("steer-action"));
                                        }
                                        if button.clicked() {
                                            steer = Some(message.id.clone());
                                        }
                                    }
                                    let issue = m.edit_queue_issue(message);
                                    let button = ui
                                        .button(tr!("edit"))
                                        .outline()
                                        .small()
                                        .aria_label(tr!("edit-queued", index = i + 1))
                                        .disabled(disabled || !can_edit || issue.is_some())
                                        .response();
                                    if button.hovered()
                                        && let Some(hint) = issue
                                    {
                                        ui.tooltip(&button, hint);
                                    }
                                    if button.clicked() {
                                        edit = Some(message.clone());
                                    }
                                    if d::removal(ui, |ui| {
                                        ui.button(tr!("withdraw"))
                                            .outline()
                                            .small()
                                            .disabled(disabled)
                                            .clicked()
                                    }) {
                                        cancel = Some(message.id.clone());
                                    }
                                });
                        }
                    });
            });
        if let Some(id) = steer {
            m.steer_queued(id);
        } else if let Some(message) = edit {
            self.recall = None;
            self.menu = Default::default();
            m.edit_queued(message);
        } else if let Some(id) = cancel {
            m.cancel_queued(id);
        }
    }

    fn composer(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        status: Status,
        modal: bool,
        git: &mut crate::worktree::Panel,
    ) {
        let key = m.prefs.selected.clone();
        let fresh = key.is_empty();
        if self.editor != m.compose_key() {
            m.compose_key().clone_into(&mut self.editor);
            self.input = None;
            self.recall = None;
            self.menu = Default::default();
        }
        let t = ui.theme();
        let delegating = m.delegate_target().is_some();
        let working = !delegating && matches!(status, Status::Working | Status::Blocked);
        let connecting = working
            && status == Status::Working
            && m.summaries
                .get(&key)
                .is_some_and(|s| s.active_turn_id.is_none());
        let queue = working && !connecting && m.timelines.get(&key).is_some_and(|t| t.can_queue);
        if m.queue_drafts.contains(&key) && !m.pending.contains(&key) && !m.has_content(&key) {
            m.queue_drafts.remove(&key);
        }
        let queue_draft = m.queue_drafts.contains(&key);
        let can_steer = queue && m.steer_turn(&key).is_some();
        let queued = m.timelines.get(&key).map_or(0, |t| t.queue.len());
        let full = queue && queued >= helmr_protocol::MAX_QUEUED;
        let hidden = fresh && m.all_agents_hidden() && m.choice().is_none();
        let needs_agent = fresh
            && m.choice()
                .is_none_or(|choice| !m.capabilities.contains_key(&choice.provider));
        if !modal && m.online {
            let cwd = m
                .delegate_target()
                .map_or(&*m.prefs.folder, |target| target.cwd(&m.prefs.folder))
                .to_owned();
            let providers = if let Some(target) = m.delegate_target() {
                vec![target.bot.provider.clone()]
            } else if fresh {
                m.providers
                    .iter()
                    .filter(|id| {
                        !m.prefs.hidden_agents.contains(*id)
                            || m.choice().is_some_and(|p| p.provider == **id)
                    })
                    .cloned()
                    .collect()
            } else {
                m.summaries
                    .get(&key)
                    .map(|s| vec![s.provider.clone()])
                    .unwrap_or_default()
            };
            for agent in providers {
                if m.catalog(&agent, &cwd).is_none() {
                    m.request_models(&agent, &cwd);
                }
            }
        }
        m.request_model_controls();
        let model_error = if let Some(target) = m.delegate_target() {
            m.delegation_issue(target)
        } else if m
            .composer_model()
            .is_some_and(|model| model.controls.needs_probe)
        {
            Some(tr!("agent-config-loading"))
        } else if fresh {
            m.choice().and_then(|c| m.draft_model(c).err())
        } else {
            None
        };
        let has_files = m.files.get(&m.file_key()).is_some_and(|f| !f.is_empty());
        let ready_files = !has_files || m.can_attach();
        let ready = m.online
            && ready_files
            && !m.pending.contains(&key)
            && model_error.is_none()
            && if fresh {
                !needs_agent && m.prefs.can_compose()
            } else {
                m.timelines.get(&key).is_some_and(|t| t.synced)
            };
        let mut send = false;
        let ime = !ui.input().preedit.is_empty();
        let typing = self.composing || ime;
        self.composing = ime;
        // The IME consumes its confirmation key. A separate Enter can arrive in the
        // same frame as the commit, before the textarea applies the committed text.
        let enter = !modal
            && !ime
            && self.input.as_ref().is_some_and(|r| {
                ui.key_pressed_on(r, Key::Enter)
                    // A click and Enter can arrive together, before the textarea gains focus.
                    || (ui.input().pressed
                        && ui.key_pressed(Key::Enter)
                        && ui.input().pointer.is_some_and(|(x, y)| r.rect().contains(x, y)))
            });
        let modified = if enter {
            // Prefer the modifiers at key-down, even if released before this frame.
            let input = ui.input();
            let mut fallback = if input.command {
                Shortcut::command(Key::Enter)
            } else {
                Shortcut::new(Key::Enter)
            };
            fallback.mods.shift = input.shift;
            let key = input
                .shortcuts
                .iter()
                .copied()
                .find(|k| k.key == Key::Enter.into())
                .unwrap_or(fallback);
            (key != Shortcut::new(Key::Enter)).then_some(key)
        } else {
            None
        };
        let handle_keys = !modal && !typing && modified.is_none();
        let disabled = (fresh || delegating || queue_draft) && m.pending.contains(&key);
        if handle_keys && !disabled {
            self.recall_keys(ui, m);
        }
        let accept = handle_keys && self.input.as_ref().is_some_and(|r| self.menu.keys(ui, r));
        let text = self.composer_text(m);
        let resume = !delegating && commands::argument(text, "/resume").is_some();
        let bot_command = commands::argument(text, "/bot").is_some();
        let local = resume || bot_command || commands::argument(text, "/automation").is_some();
        let binding = modified.and_then(|key| {
            actions::COMPOSER_KEYS
                .into_iter()
                .find(|&i| actions::shortcut(&m.prefs.settings, i) == Some(key))
        });
        let send_key = match binding {
            Some(actions::SEND_OR_STEER) => true,
            Some(actions::QUEUE_ONLY) => queue && !local,
            Some(actions::NEW_LINE) => false,
            _ if modified.is_some() => {
                // Don't turn a removed shortcut into a newline.
                ui.take_key(Key::Enter);
                false
            }
            _ => !m.prefs.settings.command_enter,
        };
        // The menu may have taken Enter before the textarea applies this frame's edits.
        let entered = enter
            && send_key
            && (!working || queue || local)
            && (accept || ui.take_key(Key::Enter));
        let wants_steer = if entered {
            binding == Some(actions::SEND_OR_STEER)
        } else {
            m.prefs.settings.steer_followups && !queue_draft
        };
        let mode = if !working || local {
            SendMode::Start
        } else if wants_steer && can_steer {
            SendMode::Steer
        } else {
            SendMode::Queue
        };
        let steering =
            mode == SendMode::Steer && m.timelines.get(&key).is_some_and(|v| v.steering());
        if working
            && !modal
            && !typing
            && self
                .input
                .as_ref()
                .is_some_and(|r| ui.key_pressed_on(r, Key::Escape))
            && ui.take_key(Key::Escape)
        {
            m.interrupt();
        }
        ui.column().w_fill().gap(COMPOSER_GAP).children(|ui| {
            let (_, card) = ui
                .column()
                .w_fill()
                .bg(t.background.mix(t.muted_foreground, 0.12))
                .rounded(radius::BUBBLE)
                .border(1, t.border)
                .focus_within(|s| s.border(1, t.muted_foreground.alpha(0.65)))
                .px(space::MD)
                .pt(space::LG)
                .pb(space::MD)
                .gap(space::SM)
                .children_with_response(|ui| {
                    self.media.draft(ui, m, modal);
                    if delegating || m.quotes.contains_key(&key) {
                        tasks::context(ui, m, model_error.filter(|_| delegating), &mut self.jump);
                    }
                    let quoted = m.quotes.contains_key(&key);
                    let has_input = m.files.get(&m.file_key()).is_some_and(|f| !f.is_empty());
                    let draft = match &mut self.recall {
                        Some(preview) => &mut preview.text,
                        None => m.drafts.entry(self.editor.clone()).or_default(),
                    };
                    let mentions = m.bots_enabled
                        && m.prefs.settings.show_bots
                        && m.bots.iter().any(|bot| !bot.paused);
                    let placeholder = if delegating {
                        tr!("dispatch-placeholder")
                    } else if mode == SendMode::Steer {
                        tr!("steer-placeholder")
                    } else if full {
                        tr!("queue-full-placeholder")
                    } else if queue {
                        tr!("queue-message-placeholder")
                    } else if connecting {
                        tr!("connecting-placeholder")
                    } else if working {
                        tr!("working-placeholder")
                    } else if fresh && mentions {
                        tr!("new-chat-mentions-placeholder")
                    } else if mentions {
                        tr!("reply-mentions-placeholder")
                    } else if fresh {
                        tr!("new-chat-placeholder")
                    } else {
                        tr!("reply-placeholder")
                    };
                    let r = ui.column().w_fill().px(space::XS).children(|ui| {
                        let mut input = t.with_font_size(m.prefs.settings.body_size);
                        if !t.is_dark() {
                            input.muted_foreground = t.muted_foreground.mix(t.foreground, 0.2);
                        }
                        ui.with_theme(input, |ui| {
                            // Leave room for the tabs, welcome or conversation, and composer controls.
                            let mut height = ui.window_size().1 - 360.;
                            if quoted {
                                height -= (d::SMALL_CONTROL + space::SM) as f32;
                            }
                            if has_input {
                                height -= (d::DETAIL_ROW + 2 * space::SM) as f32;
                            }
                            let line = (ui.theme().font_size * 1.5).round();
                            let rows = (height / line) as u32;
                            ui.textarea(draft)
                                .multiline(2)
                                .max_rows(rows.clamp(2, 20))
                                .unframed()
                                .w_fill()
                                .placeholder(placeholder)
                                .disabled(disabled)
                                .response()
                        })
                    });
                    if m.focus {
                        ui.focus(&r);
                        if std::mem::take(&mut self.focus_end) || queue_draft {
                            ui.select_text(&r, draft.len()..draft.len());
                        }
                        m.focus = false;
                    }
                    if !modal && !typing && !disabled {
                        recall::ctrl_c(ui, &r, draft);
                    }
                    if self.input.is_some_and(|previous| previous.id() != r.id()) {
                        self.menu = Default::default();
                    }
                    self.input = Some(r);
                    let entered = entered && (r.focused() || r.pressed() || r.clicked());
                    if entered
                        && !accept
                        && m.online
                        && (needs_agent || model_error.is_some())
                        && (!draft.trim().is_empty() || has_input)
                    {
                        ui.toast(if hidden {
                            tr!("agents-disabled-hint")
                        } else if m.providers.is_empty() {
                            tr!("set-up-an-agent-first")
                        } else {
                            model_error.unwrap_or(tr!("select-a-model-first"))
                        });
                    }
                    let mut has_draft = !draft.trim().is_empty() || has_input || quoted;
                    if r.changed() {
                        if self.recall.is_some() {
                            self.accept_recall(m);
                        } else if let Some(aliases) = m.skill_aliases.get_mut(&self.editor) {
                            aliases.retain_matches(&m.drafts[&self.editor]);
                        }
                    }
                    if r.pasted() && !modal {
                        self.media.paste(ui, m);
                        has_draft |= m.has_content(&self.editor);
                    }
                    let can_send =
                        (ready && has_draft && !steering && !(mode == SendMode::Queue && full))
                            || (bot_command && m.online && !m.pending.contains(&key));
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            ui.row()
                                .w_fill()
                                .items_center()
                                .gap(space::XXS)
                                .children(|ui| {
                                    let busy = working || m.pending.contains(&key);
                                    let mut theme = ui.theme();
                                    if busy && m.online {
                                        // Keep the active turn's read-only settings legible.
                                        theme.disabled_opacity = 1.;
                                    }
                                    ui.with_theme(theme, |ui| {
                                        self.controls.show(ui, m, busy);
                                    });
                                });
                            if delegating {
                                let font = cpui::Font::ui(t.font_size_sm);
                                let width = ui
                                    .font_system()
                                    .measure(font, tr!("cancel"))
                                    .max(ui.font_system().measure(font, tr!("dispatch")))
                                    .ceil()
                                    + t.spacing * 2.5;
                                if ui
                                    .button(tr!("cancel"))
                                    .small()
                                    .outline()
                                    .w(width)
                                    .tooltip(tr!("cancel-dispatch"))
                                    .disabled(m.pending.contains(&key))
                                    .clicked()
                                {
                                    m.delegates.remove(&key);
                                    m.focus = true;
                                    ui.request_repaint();
                                }
                                let hint = model_error.unwrap_or(if !ready_files {
                                    tr!("attachments-unsupported")
                                } else {
                                    tr!("dispatch-scope")
                                });
                                let pressed = ui
                                    .button(tr!("dispatch"))
                                    .small()
                                    .w(width)
                                    .primary()
                                    .tooltip(hint)
                                    .disabled(!can_send)
                                    .clicked();
                                send = can_send && (entered || pressed);
                                return;
                            }
                            if connecting && !bot_command {
                                d::spinner(ui, d::ICON, tr!("connecting"));
                                return;
                            }
                            if working {
                                let hint = if queued > 0 {
                                    tr!("stop-cancels-queue", queued = queued)
                                } else {
                                    tr!("stop").to_string()
                                };
                                if composer_button(ui, I::Stop, tr!("stop"), &hint, m.online, false)
                                {
                                    m.interrupt();
                                    return;
                                }
                                if !has_draft || (!local && !queue) {
                                    return;
                                }
                            }
                            let label = match mode {
                                SendMode::Start if local => tr!("run"),
                                SendMode::Start => tr!("send-message"),
                                SendMode::Queue => tr!("queue"),
                                SendMode::Steer => tr!("steer"),
                            };
                            let hint = if !m.online {
                                tr!("waiting-for-core")
                            } else if hidden {
                                tr!("agents-disabled-hint")
                            } else if fresh && m.providers.is_empty() {
                                tr!("set-up-an-agent-first")
                            } else if needs_agent {
                                tr!("select-a-model-first")
                            } else if let Some(message) = model_error {
                                message
                            } else if resume {
                                tr!("resume-description")
                            } else if mode == SendMode::Steer {
                                tr!("steer-action")
                            } else if mode == SendMode::Queue {
                                if full {
                                    tr!("queue-full-placeholder")
                                } else if wants_steer {
                                    tr!("steer-fallback")
                                } else {
                                    tr!("queue-action")
                                }
                            } else {
                                let settings = &m.prefs.settings;
                                let send = if settings.command_enter {
                                    actions::key_label(settings, actions::SEND_OR_STEER)
                                } else {
                                    "Enter".to_owned()
                                };
                                &tr!(
                                    "enter-hint",
                                    send = send,
                                    newline = actions::key_label(settings, actions::NEW_LINE)
                                )
                            };
                            let pressed = composer_button(
                                ui,
                                I::ArrowUp,
                                label,
                                hint,
                                can_send,
                                m.pending.contains(&key),
                            );
                            send = can_send && (entered || pressed);
                        });
                });
            if modal
                || typing
                || ((entered || send) && !accept)
                || self.recall.is_some()
                || !m.online
                || (fresh && m.pending.contains(""))
            {
                self.menu = Default::default();
            } else if let Some(input) = &self.input {
                self.menu.show(ui, m, input, &card, accept);
                if accept && self.menu.has_candidates() {
                    send = false;
                }
            }
            git.branch_picker(ui, m);
        });
        let picked = self.menu.local.take();
        if delegating != m.delegate_target().is_some() {
            self.menu = Default::default();
            return;
        }
        if let Some(id) = self.menu.mention.take() {
            self.bots.mention(ui, m, &id);
            return;
        }
        if send {
            self.accept_recall(m);
        }
        if (send || picked.is_some()) && self.local_command(ui, m, picked) {
            return;
        }
        if send {
            m.error.clear();
            m.focus = true;
            m.send(mode);
        }
    }

    fn timeline(&mut self, ui: &mut Ui, m: &mut Model, key: &str, modal: bool) {
        let Some(view) = m.timelines.get(key) else {
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .gap(space::SM)
                .children(|ui| {
                    if m.online {
                        d::spinner(ui, d::ICON, tr!("syncing-chat"));
                        ui.text(tr!("bot-syncing-chat"))
                            .muted()
                            .type_style(d::CAPTION);
                    } else {
                        ui.text(tr!("reconnect-to-read"))
                            .muted()
                            .type_style(d::LABEL);
                    }
                });
            return;
        };
        if self.cache.len() > 300 {
            self.cache.clear();
        }
        let session = m.summaries.get(key);
        let active = session.and_then(|s| s.active_turn_id.as_ref());
        let open_elsewhere = session.is_some_and(|s| s.open_elsewhere);
        let answer_mode = m.inline_answer_mode(key);
        let replies = questions::replies(view);
        let retry = session
            .filter(|_| !open_elsewhere)
            .filter(|s| m.online && crate::state::failed_request(s, view).is_some())
            .and_then(|s| tasks::latest(view).map(|last| (s, last.id.as_str())));
        let mut rows = steps::rows(&view.items, active.map(String::as_str), view.interrupted);
        let waiting_after = match rows.last() {
            Some(steps::Row::Message { item, .. })
                if item.kind == Kind::User
                    && active.is_some()
                    && session.is_some_and(|s| s.status == Status::Working)
                    && view.pending().is_none() =>
            {
                Some(item.id.as_str())
            }
            _ => None,
        };
        tasks::insert(&mut rows, key, &m.prefs, &m.summaries);
        let changes = m.prefs.model_changes.get(key);
        let pending = m.pending_changes.get(key);
        // Older versions also saved switches made on the welcome screen.
        let first_reply = if changes.is_some() || pending.is_some() {
            first_reply_seq(view)
        } else {
            None
        };
        if let Some(change) = pending.filter(|_| first_reply.is_some()) {
            rows.push(steps::Row::PendingChange(change));
        }
        let mut visible = HashSet::new();
        let mut event = None;
        let mut share = None;
        let mut quote = None;
        let can_quote = !open_elsewhere && !modal && !m.pending.contains(key);
        self.media
            .selection
            .begin(ui, key, &m.prefs.settings, can_quote);
        self.media.can_delegate = m.online
            && !open_elsewhere
            && m.bots_enabled
            && m.prefs.settings.show_bots
            && !m.pending.contains(key)
            && !matches!(
                m.summaries.get(key).map(|s| s.status),
                Some(Status::Failed | Status::Closed)
            );
        // Track the tail outside the virtual list. Scrolling, prepends and streamed
        // text updates leave its key alone.
        // The first activity replaces the waiting label at the same position.
        let arrival = match rows.last() {
            None | Some(steps::Row::Steps(_)) => 1.,
            Some(row) => crate::motion::enter(ui, ("latest", row.key())),
        };
        let (list, history) = ui.stack().fill().children(|ui| {
            let (list, area) = ui.column().fill().children_with_response(|ui| {
                ui.list(rows.len())
                    .estimated_row_height(96)
                    .stick_to_end()
                    .fill()
                    .row_key(|row| rows[row].key())
                    .show(|ui, row| {
                        let after_steps = row > 0 && matches!(rows[row - 1], steps::Row::Steps(_));
                        let top = match &rows[row] {
                            steps::Row::Stopped(_) => 0,
                            steps::Row::Review(_) | steps::Row::Steps(_) => space::XS,
                            steps::Row::Message { item, .. }
                                if after_steps && item.kind == Kind::Assistant =>
                            {
                                space::XS
                            }
                            _ => space::MD,
                        };
                        let shown = if row + 1 == rows.len() { arrival } else { 1. };
                        ui.column()
                            .w_fill()
                            .opacity(shown)
                            .translate(0, 6. * (1. - shown))
                            .px(d::TURN_WIDTH + space::XS)
                            .items_center()
                            .children(|ui| {
                                page_column(ui, m.prefs.settings.full_width)
                                    .font(d::CHAT_FONT)
                                    .pt(top)
                                    .pb(space::MD)
                                    .gap(space::XS)
                                    .children(|ui| {
                                        let size = m.prefs.settings.body_size;
                                        match &rows[row] {
                                            steps::Row::PendingChange(change) => {
                                                controls::switch_notice(ui, change);
                                            }
                                            steps::Row::Task(task) => {
                                                let timeline = m.timelines.get(&task.id);
                                                if (task.pending_count > 0
                                                    || matches!(
                                                        task.status,
                                                        Status::Idle
                                                            | Status::Blocked
                                                            | Status::Failed
                                                    ))
                                                    && timeline.is_none_or(|v| {
                                                        !v.synced || v.seq < task.seq
                                                    })
                                                {
                                                    visible.insert(task.id.clone());
                                                }
                                                let bot = task.bot_id.as_ref().and_then(|id| {
                                                    m.bots.iter().find(|b| b.id == *id)
                                                });
                                                if let Some(clicked) = tasks::card(
                                                    ui,
                                                    task,
                                                    timeline,
                                                    bot,
                                                    m.online,
                                                    &m.pending,
                                                    &mut m.answers,
                                                ) {
                                                    event = Some(clicked);
                                                }
                                            }
                                            steps::Row::Message { item, stopped } => {
                                                if item.kind == Kind::User
                                                    && first_reply
                                                        .is_some_and(|seq| seq < item.created_seq)
                                                    && let Some(change) =
                                                        changes.and_then(|v| v.get(&item.id))
                                                {
                                                    ui.column().w_fill().pb(space::XL).children(
                                                        |ui| {
                                                            controls::switch_notice(ui, change);
                                                        },
                                                    );
                                                }
                                                self.media.selection.message(&item.id);
                                                self.media.selection.enabled = can_quote
                                                    && matches!(
                                                        item.kind,
                                                        Kind::User | Kind::Assistant
                                                    );
                                                let task = retry
                                                    .filter(|(_, id)| *id == item.id)
                                                    .map(|(task, _)| {
                                                        (task, m.pending.contains(&task.id))
                                                    });
                                                if let Some(click) = self.message(
                                                    ui,
                                                    (item, *stopped),
                                                    size,
                                                    task,
                                                    rows.get(row + 1),
                                                    &replies,
                                                ) {
                                                    event = Some(click);
                                                }
                                                self.media.selection.enabled = false;
                                                if waiting_after == Some(item.id.as_str()) {
                                                    ui.column()
                                                        .pt(space::MD)
                                                        .children(steps::waiting);
                                                }
                                                if let Some((text, position)) =
                                                    self.media.selection.picked.take()
                                                {
                                                    let source = crate::state::QuoteSource {
                                                        item: item.id.clone(),
                                                        position: Some(position),
                                                    };
                                                    quote = Some((source, text));
                                                }
                                                if item.kind == Kind::Assistant
                                                    && item.state == State::Done
                                                    && item.meta["questions"].is_array()
                                                    && let Some(reply) = questions::inline(
                                                        ui,
                                                        &mut m.answers,
                                                        item,
                                                        answer_mode,
                                                        replies
                                                            .status
                                                            .get(item.id.as_str())
                                                            .copied(),
                                                        self.media.selection.prompt(),
                                                    )
                                                {
                                                    event = Some(reply);
                                                }
                                                self.media.selection.message("");
                                            }
                                            steps::Row::Stopped(_) => {
                                                ui.text(tr!("stopped"))
                                                    .muted()
                                                    .type_style(d::CAPTION);
                                            }
                                            steps::Row::Review(items) => {
                                                self.opening_step |= review::card(
                                                    ui,
                                                    items,
                                                    &mut m.expanded,
                                                    &mut self.media,
                                                    true,
                                                );
                                            }
                                            steps::Row::Steps(group) => {
                                                self.steps(
                                                    ui,
                                                    group,
                                                    session,
                                                    &rows[row + 1..],
                                                    &mut m.expanded,
                                                    size,
                                                );
                                            }
                                        }
                                        if let Some(text) = self.media.task_quote.take() {
                                            share = Some((rows[row].key().1.to_owned(), text));
                                        }
                                    });
                            });
                    })
            });
            // An explicit disclosure should grow below the pointer, even at the
            // bottom of the chat. Automatic disclosures still follow the reply.
            if std::mem::take(&mut self.opening_step) && ui.is_scrolled_to_end(&list) {
                ui.set_scroll_offset(&list, ui.scroll_offset(&list));
            }
            let jump = !ui.is_scrolled_to_end(&list);
            ui.reveal("latest-button", jump).children(|ui, shown| {
                let mut theme = ui.theme();
                theme.radius = theme.control_height / 2.;
                ui.row()
                    .absolute()
                    .inset_x(0)
                    .bottom(space::SM as f32 * shown)
                    .opacity(shown)
                    .justify_center()
                    .children(|ui| {
                        let clicked = ui.with_theme(theme, |ui| {
                            ui.button(tr!("jump-to-latest-message"))
                                .outline()
                                .icon(I::ArrowDown)
                                .icon_only()
                                .tooltip(tr!("jump-to-latest-message"))
                                .clicked()
                        });
                        if clicked {
                            ui.scroll_to_end(&list);
                        }
                    });
            });
            turns::show(
                ui,
                &rows,
                &list,
                area.rect().h,
                active.map(String::as_str),
                modal,
            );
            let jump = session.and_then(|session| {
                mods::Panel {
                    session,
                    prefs: &m.prefs,
                    bots: &m.bots,
                }
                .show(ui, &rows, &mut m.expanded, modal)
            });
            if let Some(row) = jump {
                if let steps::Row::Task(task) = &rows[row] {
                    event = Some(tasks::Event::Open(task.id.clone()));
                } else {
                    ui.set_top_row(&list, row, 0.);
                    ui.request_repaint();
                }
            }
            let mut history = false;
            if let Some(before) = view.before
                && m.online
                && view.synced
                && !modal
                && let Some(metrics) = ui.scroll_metrics(&list)
                && metrics.viewport > 0.
                && metrics.offset <= 160.
                && (metrics.max_offset() == 0. || !ui.is_scrolled_to_end(&list))
            {
                // Leaving the top drops this state, allowing a failed request to be retried.
                let previous = ui.local_mut(
                    "history",
                    || None,
                    |cursor| match *cursor {
                        Some(last) if last != before => cursor.take(),
                        _ => cursor.replace(before),
                    },
                );
                if previous.is_some_and(|cursor| cursor != before) {
                    // Metrics still describe the previous page. Let row_key restore the anchor.
                    ui.request_repaint();
                } else if view.loading || previous.is_none() {
                    history = !view.loading;
                    ui.row()
                        .absolute()
                        .inset_x(0)
                        .top(space::XS)
                        .justify_center()
                        .children(|ui| {
                            d::spinner(ui, d::ICON, tr!("loading-older-messages"));
                        });
                }
            }
            (list, history)
        });
        if ui.is_scrolled_to_end(&list)
            && !modal
            && ui.window_focused()
            && let Some(seq) = m.summaries.get(key).and_then(|s| s.last_completed_seq)
            && seq <= view.seq
            && m.prefs.read.get(key).copied().unwrap_or(0) < seq
        {
            m.prefs.read.insert(key.into(), seq);
            m.prefs.save();
        }
        if let Some(y) = self.media.selection.reveal_y.take()
            && let Some(viewport) = ui.scroll_viewport(&list)
        {
            let offset = ui.scroll_offset(&list) + y - viewport.y - viewport.h * 0.35;
            ui.set_scroll_offset(&list, offset.max(0.));
        }
        let loading_quote = self.locate_quote(ui, m, &rows, &list);
        if history || loading_quote {
            m.history();
        }
        m.watch_tasks(visible);
        if let Some(quote) = quote {
            m.quotes.insert(key.to_owned(), quote);
            m.focus = true;
            self.focus_end = true;
            ui.request_repaint();
        } else if let Some(click) = event {
            self.focus_end = matches!(click, tasks::Event::Cite(..));
            click.apply(m);
        } else if share.is_some() {
            self.bots.picker(ui, m, share);
        }
    }

    fn message(
        &mut self,
        ui: &mut Ui,
        (item, stopped): (&Item, bool),
        body_size: i32,
        retry: Option<(&crate::Summary, bool)>,
        next: Option<&steps::Row<'_>>,
        replies: &questions::Replies<'_>,
    ) -> Option<tasks::Event> {
        let t = ui.theme();
        let user = item.kind == Kind::User;
        let copy = |ui: &mut Ui| {
            ui.copy_text(&item.text);
            ui.toast(tr!("markdown-copied"));
        };
        if !item.blocks.is_empty() {
            ui.column().w_fill().gap(space::SM).children(|ui| {
                for b in &item.blocks {
                    if let Some(path) = b["path"].as_str() {
                        let row = ui.row().w_fill();
                        let row = if user { row.justify_end() } else { row };
                        row.children(|ui| {
                            self.media.card(ui, path, "", b["type"] == "image", user);
                        });
                    }
                }
            });
        }
        match item.kind {
            Kind::Attachment => {}
            Kind::Question => questions::history(ui, item),
            Kind::User | Kind::Assistant if item.text.is_empty() => {}
            Kind::User | Kind::Assistant => {
                if user {
                    let max = ui.available_width() * 0.84;
                    ui.row().w_fill().justify_end().children(|ui| {
                        let (_, bubble) = ui
                            .column()
                            .max_w(max)
                            .rounded(radius::BUBBLE)
                            .bg(t.muted)
                            .px(space::LG)
                            .py(space::SM)
                            .gap(space::XS)
                            .children_with_response(|ui| {
                                if let Some((card, parts)) = replies.messages.get(item.id.as_str())
                                {
                                    if let Some(prompt) =
                                        questions::sent(ui, parts, body_size, &mut self.media)
                                    {
                                        self.jump = Some(quotes::Jump::direct(
                                            &item.session,
                                            (*card).into(),
                                            prompt,
                                        ));
                                    }
                                } else {
                                    self.document(ui, item, body_size);
                                }
                            });
                        ui.context_menu(&bubble).children(|ui| {
                            if ui.menu_item(tr!("copy-markdown")).icon(I::Copy).clicked() {
                                copy(ui);
                            }
                        });
                    });
                } else {
                    self.document(ui, item, body_size);
                }
            }

            Kind::Notice if item.meta["unsent"] == true => {
                ui.row()
                    .w_fill()
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        ui.text(if item.meta["steer"] == true {
                            tr!("steer-unconfirmed")
                        } else {
                            tr!("unsent")
                        })
                        .type_style(d::CAPTION)
                        .muted();
                        ui.text(&item.text)
                            .type_style(d::LABEL)
                            .muted()
                            .w_fill()
                            .truncate()
                            .selectable();
                        if icon(ui, I::Copy, tr!("copy-unsent-message")) {
                            ui.copy_text(&item.text);
                            ui.toast(tr!("unsent-message-copied"));
                        }
                    });
            }
            Kind::Error => {
                ui.text(&item.text)
                    .text_color(t.danger)
                    .selectable()
                    .w_fill();
            }
            _ => {
                ui.text(&item.text)
                    .text_color(t.muted_foreground)
                    .selectable()
                    .w_fill();
            }
        }
        // Older imports stored progress and replies as plain messages. Keep all
        // their text, but show the copy button only below the last one.
        let plain_reply = |i: &Item| {
            i.kind == Kind::Assistant
                && i.state == State::Done
                && i.created_seq == i.updated_seq
                && !i.text.is_empty()
                && i.blocks.is_empty()
                && i.meta.as_object().is_some_and(|meta| meta.is_empty())
        };
        if !stopped
            && retry.is_none()
            && item.turn_id.is_some()
            && plain_reply(item)
            && let Some(steps::Row::Message {
                item: following, ..
            }) = next
            && following.turn_id == item.turn_id
            && plain_reply(following)
        {
            return None;
        }
        let copyable = !item.text.is_empty()
            && (user || (item.kind == Kind::Assistant && item.state != State::Streaming));
        if !copyable && retry.is_none() {
            return None;
        }
        let row = ui.row().w_fill().items_center().gap(space::SM);
        let row = if user { row.justify_end() } else { row };
        row.children(|ui| {
            if copyable && icon(ui, I::Copy, tr!("copy-markdown")) {
                copy(ui);
            }
            if stopped {
                ui.text(tr!("stopped")).muted().type_style(d::CAPTION);
            }
            if let Some((task, disabled)) = retry
                && ui
                    .row()
                    .disabled(disabled)
                    .children(|ui| icon(ui, I::Refresh, tasks::retry_label(task)))
            {
                return Some(tasks::Event::Retry(task.id.clone()));
            }
            None
        })
    }
}

enum RequestPlacement {
    Composer,
    Task,
}

// Keep the right-hand actions aligned while letting longer translations grow.
fn task_button(ui: &mut Ui, label: &str, icon: Option<I>, disabled: bool) -> bool {
    ui.row().min_w(88).children(|ui| {
        let button = ui.button(label).small().w_fill().disabled(disabled);
        match icon {
            Some(icon) => button.icon(icon).outline().clicked(),
            None => button.primary().clicked(),
        }
    })
}

fn action(
    ui: &mut Ui,
    answers: &mut questions::Answers,
    view: &crate::state::Timeline,
    online: bool,
    pending: &HashSet<String>,
    placement: RequestPlacement,
) -> Option<tasks::Event> {
    let mut requests = view
        .items
        .iter()
        .filter(|i| i.state == State::Pending)
        .collect::<Vec<_>>();
    requests.sort_by_key(|i| i.meta["blocking"] == false);
    let count = requests.len();
    let index = ui.local_mut("request", String::new, |id| {
        requests.iter().position(|i| &i.id == id).unwrap_or(0)
    });
    let item = *requests.get(index)?;
    let disabled = !online || !view.synced || pending.contains(&item.id);
    let (result, next) = ui.key(&item.id, |ui| {
        request_card(ui, answers, item, disabled, index, count, placement)
    });
    if next {
        ui.local_mut("request", String::new, |id| {
            id.clone_from(&requests[(index + 1) % count].id)
        });
        ui.request_repaint();
    }
    result
}

fn request_card(
    ui: &mut Ui,
    answers: &mut questions::Answers,
    item: &Item,
    disabled: bool,
    index: usize,
    count: usize,
    placement: RequestPlacement,
) -> (Option<tasks::Event>, bool) {
    let t = ui.theme();
    let mut result = None;
    let mut next = false;
    let embedded = matches!(placement, RequestPlacement::Task);
    ui.column()
        .w_fill()
        .gap(space::MD)
        .when(!embedded, |panel| {
            panel.p(space::LG).rounded(radius::PANEL).bg(t.muted)
        })
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.icon(I::Alert).size(d::ICON).text_color(t.warning);
                    let title = if item.meta["blocking"] == false {
                        tr!("optional-question")
                    } else if item.kind == Kind::Question {
                        tr!("waiting-for-your-answer")
                    } else if item.meta["method"] == "session/request_permission" {
                        tr!("allow-this-tool-call")
                    } else if item.meta["method"] == "item/fileChange/requestApproval" {
                        tr!("allow-file-edits")
                    } else {
                        tr!("allow-this-command")
                    };
                    ui.text(title).type_style(d::CONTROL).font_semibold();
                    if count > 1 {
                        next = ui
                            .button(tr!("next-request", current = index + 1, total = count))
                            .small()
                            .outline()
                            .icon_end(I::ChevronRight)
                            .clicked();
                    }
                    if !embedded {
                        ui.spacer();
                        if task_button(ui, tr!("stop-task"), Some(I::Stop), disabled) {
                            result = Some(tasks::Event::Stop(item.session.clone()));
                        }
                    }
                });
            let max_height = (ui.window_size().1 * 0.32).clamp(80., 240.);
            if item.kind == Kind::Approval {
                let mut detail = item.meta["detail"].clone();
                let mut lines = Vec::new();
                if let Some(fields) = detail.as_object_mut() {
                    for key in ["threadId", "turnId", "itemId"] {
                        fields.remove(key);
                    }
                    for (key, label) in [
                        ("command", tr!("command")),
                        ("cwd", tr!("folder")),
                        ("reason", tr!("reason")),
                        ("grantRoot", tr!("allowed-folder")),
                    ] {
                        if let Some(value) = fields.get(key).and_then(|v| v.as_str()) {
                            lines.push(format!("{label}  {value}"));
                            fields.remove(key);
                        }
                    }
                    fields.retain(|_, v| !v.is_null());
                }
                if !detail.is_null() && !detail.as_object().is_some_and(|o| o.is_empty()) {
                    lines.push(serde_json::to_string_pretty(&detail).unwrap_or_default());
                }
                if lines.is_empty() {
                    lines.push(if item.text.is_empty() {
                        tr!("no-details-provided").to_owned()
                    } else {
                        item.text.clone()
                    });
                }
                ui.scroll().w_fill().max_h(max_height).children(|ui| {
                    ui.text(lines.join("\n"))
                        .mono()
                        .selectable()
                        .w_fill()
                        .type_style(d::LABEL);
                });
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui
                            .button(tr!("deny"))
                            .when(embedded, |button| button.small())
                            .outline()
                            .disabled(disabled)
                            .clicked()
                        {
                            result = Some(tasks::Event::Answer(item.clone(), "decline"));
                        }
                        let allow = tr!("allow-once");
                        let approved = if embedded {
                            task_button(ui, allow, None, disabled)
                        } else {
                            ui.button(allow).primary().disabled(disabled).clicked()
                        };
                        if approved {
                            result = Some(tasks::Event::Answer(item.clone(), "accept"));
                        }
                    });
            } else {
                let (filled, total) = ui
                    .scroll()
                    .w_fill()
                    .max_h(max_height)
                    .children(|ui| answers.form(ui, item, disabled));
                let mut label = tr!("submit-answer").to_owned();
                if total > 1 {
                    label.push_str(&format!("  {filled}/{total}"));
                }
                let disabled = disabled || total == 0 || filled != total;
                let submitted = if embedded {
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .children(|ui| task_button(ui, &label, None, disabled))
                } else {
                    ui.button(label).primary().disabled(disabled).clicked()
                };
                if submitted {
                    result = Some(tasks::Event::Answer(item.clone(), ""));
                }
            }
        });
    (result, next)
}
