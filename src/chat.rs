pub(crate) mod commands;
pub(crate) mod completion;
mod controls;
pub(crate) mod resume;
mod review;
mod steps;
mod turns;
use super::{I, Model, brand, icon};
use crate::design::{self as d, Typography, radius, space};
use crate::markdown::{Document, literal};
use cpui::{Key, Response, Ui};
use helmr_protocol::{Item, Kind, State, Status};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Chat {
    cache: HashMap<(String, String), (u64, bool, Document)>,
    pub(super) media: crate::media::Media,
    input: Option<Response>,
    menu: completion::Menu,
    pub bots: crate::bot::Panel,
    controls: controls::Controls,
    composing: bool,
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
            ui.row()
                .w_fill()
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
                        ui.column()
                            .w_fill()
                            .max_w(d::CONTENT_WIDTH)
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
                self.timeline(ui, m, &key, modal);
                ui.column()
                    .w_fill()
                    .items_center()
                    .px(space::XXL)
                    .pt(space::SM)
                    .pb(space::SM)
                    .children(|ui| {
                        ui.column()
                            .w_fill()
                            .max_w(d::CONTENT_WIDTH)
                            .gap(space::SM)
                            .children(|ui| {
                                self.queue(ui, m, &key);
                                if let Some(item) =
                                    m.timelines.get(&key).and_then(|t| t.pending()).cloned()
                                {
                                    ui.key(&item.id, |ui| action(ui, m, &item));
                                    return;
                                } else if status == Status::Working
                                    && m.timelines
                                        .get(&key)
                                        .and_then(|t| t.items.last())
                                        .is_none_or(|i| i.kind == Kind::User)
                                {
                                    ui.row().gap(space::SM).items_center().children(|ui| {
                                        ui.spinner();
                                        ui.text(tr!("working")).type_style(d::CAPTION).muted();
                                    });
                                }
                                if matches!(status, Status::Failed | Status::Closed) {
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
                                                    && m.capabilities
                                                        .get(&s.provider)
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

    fn queue(&self, ui: &mut Ui, m: &mut Model, key: &str) {
        let Some(view) = m.timelines.get(key).filter(|t| !t.queue.is_empty()) else {
            return;
        };
        let mut cancel = None;
        let t = ui.theme();
        ui.column()
            .w_fill()
            .rounded(radius::ROW)
            .bg(t.muted)
            .px(space::SM)
            .py(space::XS)
            .children(|ui| {
                let visible = if ui.window_size().1 < 540. { 1 } else { 3 };
                ui.scroll()
                    .w_fill()
                    .max_h(d::SMALL_CONTROL * visible)
                    .children(|ui| {
                        for (i, message) in view.queue.iter().enumerate() {
                            ui.row()
                                .w_fill()
                                .items_center()
                                .gap(space::SM)
                                .h(d::SMALL_CONTROL)
                                .children(|ui| {
                                    ui.text(format!("排队 {}/{}", i + 1, view.queue.len()))
                                        .type_style(d::CAPTION)
                                        .muted();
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
                                    if d::removal(ui, |ui| {
                                        ui.button("撤回")
                                            .outline()
                                            .small()
                                            .disabled(
                                                !m.online
                                                    || !view.synced
                                                    || m.pending.contains(&message.id),
                                            )
                                            .clicked()
                                    }) {
                                        cancel = Some(message.id.clone());
                                    }
                                });
                        }
                    });
            });
        if let Some(id) = cancel {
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
        let t = ui.theme();
        let working = matches!(status, Status::Working | Status::Blocked);
        let connecting = status == Status::Working
            && m.summaries
                .get(&key)
                .is_some_and(|s| s.active_turn_id.is_none());
        let queue = working && m.timelines.get(&key).is_some_and(|t| t.can_queue);
        let queued = m.timelines.get(&key).map_or(0, |t| t.queue.len());
        let full = queue && queued >= helmr_protocol::MAX_QUEUED;
        let hidden = fresh && m.all_agents_hidden() && m.choice().is_none();
        let needs_agent = fresh
            && m.choice()
                .is_none_or(|choice| !m.capabilities.contains_key(&choice.provider));
        if !modal && m.online {
            let cwd = m.prefs.folder.clone();
            let providers = if fresh {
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
        let model_error = if fresh {
            m.choice().and_then(|c| m.draft_model(c).err())
        } else {
            None
        };
        let has_files = m.files.get(&m.file_key()).is_some_and(|f| !f.is_empty());
        let ready_files = !has_files || m.can_attach();
        let ready = m.online
            && ready_files
            && !m.pending.contains(&key)
            && if fresh {
                !needs_agent && model_error.is_none() && !m.prefs.folder.is_empty()
            } else {
                m.timelines.get(&key).is_some_and(|t| t.synced)
            };
        let mut send = false;
        let ime = !ui.input().preedit.is_empty();
        let typing = self.composing || ime;
        self.composing = ime;
        // A committed candidate and its Enter key can arrive in the same frame.
        if typing
            && !modal
            && self
                .input
                .as_ref()
                .is_some_and(|r| ui.key_pressed_on(r, Key::Enter))
        {
            ui.take_key(Key::Enter);
        }
        // Shift may be released before the frame handles Enter. Leave the key to the textarea.
        let shortcuts = &ui.input().shortcuts;
        let shift_enter = shortcuts
            .iter()
            .any(|k| k.mods.shift && k.key == Key::Enter.into());
        let option_enter = shortcuts
            .iter()
            .any(|k| k.mods.alt && k.key == Key::Enter.into());
        let handle_keys = !modal && !typing && !shift_enter;
        let accept = handle_keys
            && !option_enter
            && self.input.as_ref().is_some_and(|r| self.menu.keys(ui, r));
        let resume = m
            .drafts
            .get(m.compose_key())
            .is_some_and(|text| commands::argument(text, "/resume").is_some());
        let entered = handle_keys
            && (if working && !resume {
                queue && option_enter
            } else {
                !option_enter
            })
            && !ui.input().shift
            && (queue || !m.prefs.settings.command_enter || ui.input().command)
            && self
                .input
                .as_ref()
                .is_some_and(|r| ui.key_pressed_on(r, Key::Enter))
            && ui.take_key(Key::Enter);
        if working
            && !modal
            && !typing
            && self
                .input
                .as_ref()
                .is_some_and(|r| ui.key_pressed_on(r, Key::Escape))
        {
            m.interrupt();
        }
        ui.column().w_fill().gap(space::XS).children(|ui| {
            let (_, card) = ui
                .column()
                .w_fill()
                .bg(t.background)
                .rounded(radius::BUBBLE)
                .shadow_sm()
                .border(1, t.border_strong)
                .focus_within(|s| s.border(1, t.muted_foreground.alpha(0.65)))
                .px(space::MD)
                .pt(space::LG)
                .pb(space::MD)
                .gap(space::SM)
                .children_with_response(|ui| {
                    self.media.draft(ui, m, modal);
                    let has_input = m.files.get(&m.file_key()).is_some_and(|f| !f.is_empty());
                    let editor = m.compose_key().to_owned();
                    let draft = m.drafts.entry(editor.clone()).or_default();
                    let placeholder = if full {
                        "队列已满，可先写下消息…"
                    } else if queue {
                        "写下下一条消息，按 ⌥↵ 排队…"
                    } else if connecting {
                        "正在连接智能体，可先写下消息…"
                    } else if working {
                        "先写下下一条消息，当前任务结束后再发送…"
                    } else if fresh {
                        "描述任务，@ 引用文件，/ 选择命令或技能"
                    } else {
                        "继续对话，@ 引用文件，/ 选择命令或技能"
                    };
                    let r = ui.column().w_fill().px(space::XS).children(|ui| {
                        ui.with_theme(t.with_font_size(m.prefs.settings.body_size), |ui| {
                            // Leave room for the tabs, welcome or conversation, and composer controls.
                            let mut height = ui.window_size().1 - 360.;
                            if has_input {
                                height -= (d::DETAIL_ROW + 2 * space::SM) as f32;
                            }
                            let line = (ui.theme().font_size * 1.5).round();
                            let rows = (height / line) as u32;
                            ui.textarea(draft)
                                .multiline(3)
                                .max_rows(rows.clamp(3, 20))
                                .unframed()
                                .w_fill()
                                .placeholder(placeholder)
                                .disabled(fresh && m.pending.contains(""))
                                .response()
                        })
                    });
                    if m.focus {
                        ui.focus(&r);
                        m.focus = false;
                    }
                    let pasted = r.pasted();
                    if r.changed()
                        && let Some(aliases) = m.skill_aliases.get_mut(&editor)
                    {
                        aliases.retain_matches(draft);
                    }
                    if self.input.is_some_and(|previous| previous.id() != r.id()) {
                        self.menu = Default::default();
                    }
                    self.input = Some(r);
                    if entered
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
                    let can_send = ready && (!draft.trim().is_empty() || has_input);
                    if pasted && !modal {
                        self.media.paste(ui, m);
                    }
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            let width = ui.available_width();
                            ui.row()
                                .w_fill()
                                .items_center()
                                .gap(space::XXS)
                                .children(|ui| {
                                    self.controls.show(ui, m, &mut self.bots, working, width);
                                });
                            if connecting {
                                ui.spinner();
                            } else if working {
                                if resume {
                                    let pressed =
                                        ui.button("执行").outline().disabled(!can_send).clicked();
                                    send = can_send && (entered || pressed);
                                } else if queue {
                                    let pressed = ui
                                        .button("排队")
                                        .outline()
                                        .disabled(!can_send || full)
                                        .clicked();
                                    send = can_send && !full && (entered || pressed);
                                }
                                let stop = ui
                                    .button("停止")
                                    .icon(I::Stop)
                                    .outline()
                                    .disabled(!m.online);
                                let stop = if queued > 0 {
                                    stop.tooltip(format!("同时取消 {queued} 条排队消息"))
                                } else {
                                    stop
                                };
                                if stop.clicked() {
                                    m.interrupt();
                                }
                            } else {
                                let bg = if can_send {
                                    t.foreground
                                } else {
                                    t.foreground.alpha(0.23)
                                };
                                let hint = if !m.online {
                                    "等待后台连接"
                                } else if fresh && m.providers.is_empty() {
                                    "请先配置智能体"
                                } else if needs_agent {
                                    "请先选择模型"
                                } else if let Some(message) = model_error {
                                    message
                                } else if !m.prefs.settings.command_enter {
                                    "Enter 发送 · Shift + Enter 换行"
                                } else if cfg!(target_os = "macos") {
                                    "⌘ Enter 发送 · Shift + Enter 换行"
                                } else {
                                    "Ctrl + Enter 发送 · Shift + Enter 换行"
                                };
                                let pressed = ui.stack().size(d::ROW, d::ROW).children(|ui| {
                                    let response = ui
                                        .button("发送消息")
                                        .aria_label("发送消息")
                                        .icon(I::ArrowUp)
                                        .icon_only()
                                        .ghost()
                                        .disabled(!can_send)
                                        .tooltip(hint)
                                        .response();
                                    ui.column()
                                        .fill()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(if response.hovered() && can_send {
                                            t.accent
                                        } else {
                                            bg
                                        })
                                        .children(|ui| {
                                            if m.pending.contains(&key) {
                                                ui.spinner().size(d::ICON).aria_label("发送中");
                                            } else {
                                                ui.icon(I::ArrowUp)
                                                    .size(d::SEND_ICON)
                                                    .text_color(t.background);
                                            }
                                        });
                                    response.clicked()
                                });
                                send = can_send && (entered || pressed);
                            }
                        });
                });
            if modal || typing || entered || send || !m.online || (fresh && m.pending.contains(""))
            {
                self.menu = Default::default();
            } else if let Some(input) = &self.input {
                self.menu.show(ui, m, input, &card, accept);
            }
            git.branch_picker(ui, m);
        });
        let picked = self.menu.local.take();
        if (send || picked.is_some()) && self.local_command(ui, m, picked) {
            return;
        }
        if send {
            m.error.clear();
            m.focus = true;
            m.send(working);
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
                        ui.spinner().size(d::ICON).aria_label(tr!("syncing-chat"));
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
        let mut history = false;
        if view.before.is_some() {
            ui.row().w_fill().justify_center().children(|ui| {
                history = ui
                    .button(tr!("load-older-messages"))
                    .ghost()
                    .small()
                    .disabled(view.loading || !m.online)
                    .clicked();
            });
        }
        if self.cache.len() > 300 {
            self.cache.clear();
        }
        let active = m.summaries.get(key).and_then(|s| s.active_turn_id.as_ref());
        let rows = steps::rows(&view.items, active.map(String::as_str), view.interrupted);
        let list = ui.stack().fill().children(|ui| {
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
                        ui.column()
                            .w_fill()
                            .px(d::TURN_WIDTH + space::XS)
                            .items_center()
                            .children(|ui| {
                                ui.column()
                                    .w_fill()
                                    .max_w(d::CONTENT_WIDTH)
                                    .pt(top)
                                    .pb(space::MD)
                                    .gap(space::XS)
                                    .children(|ui| {
                                        let size = m.prefs.settings.body_size;
                                        match &rows[row] {
                                            steps::Row::Message { item, stopped } => {
                                                self.message(ui, item, size, *stopped)
                                            }
                                            steps::Row::Stopped(_) => {
                                                ui.text(tr!("stopped"))
                                                    .muted()
                                                    .type_style(d::CAPTION);
                                            }
                                            steps::Row::Review(items) => {
                                                review::card(
                                                    ui,
                                                    items,
                                                    &mut m.expanded,
                                                    &mut self.media,
                                                    true,
                                                );
                                            }
                                            steps::Row::Steps(group) => {
                                                let running = active.is_some()
                                                    && active == group[0].item.turn_id.as_ref()
                                                    && row + 1 == rows.len();
                                                self.steps(
                                                    ui,
                                                    group,
                                                    running,
                                                    &mut m.expanded,
                                                    size,
                                                );
                                            }
                                        }
                                    });
                            });
                    })
            });
            if !ui.is_scrolled_to_end(&list) {
                let mut theme = ui.theme();
                theme.radius = theme.control_height / 2.;
                ui.row()
                    .absolute()
                    .inset_x(0)
                    .bottom(space::SM)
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
            }
            turns::show(
                ui,
                &rows,
                &list,
                area.rect().h,
                active.map(String::as_str),
                modal,
            );
            list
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
        if history {
            m.history();
        }
    }

    fn message(&mut self, ui: &mut Ui, item: &Item, body_size: i32, stopped: bool) {
        let t = ui.theme();
        let user = item.kind == Kind::User;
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
            Kind::User | Kind::Assistant => {
                if item.text.is_empty() {
                    return;
                }
                let copy = |ui: &mut Ui| {
                    ui.copy_text(&item.text);
                    ui.toast(tr!("markdown-copied"));
                };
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
                            .children_with_response(|ui| {
                                self.document(ui, item, body_size);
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
                if user || item.state != State::Streaming {
                    let row = ui.row().w_fill().items_center().gap(space::SM);
                    let row = if user { row.justify_end() } else { row };
                    row.children(|ui| {
                        if icon(ui, I::Copy, tr!("copy-markdown")) {
                            copy(ui);
                        }
                        if stopped {
                            ui.text(tr!("stopped")).muted().type_style(d::CAPTION);
                        }
                    });
                }
            }

            Kind::Notice if item.meta["unsent"] == true => {
                ui.row()
                    .w_fill()
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        ui.text("未发送").type_style(d::CAPTION).muted();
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
            _ => {
                ui.text(&item.text)
                    .text_color(if item.kind == Kind::Error {
                        t.danger
                    } else {
                        t.muted_foreground
                    })
                    .selectable()
                    .w_fill();
            }
        }
    }
}

fn action(ui: &mut Ui, m: &mut Model, item: &Item) {
    let t = ui.theme();
    let disabled = !m.online || m.pending.contains(&item.id);
    ui.column()
        .w_fill()
        .p(space::LG)
        .gap(space::MD)
        .rounded(radius::PANEL)
        .bg(t.muted)
        .children(|ui| {
            let count = m.timelines.get(&item.session).map_or(0, |v| {
                v.items.iter().filter(|i| i.state == State::Pending).count()
            });
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    ui.icon(I::Alert).size(d::ICON).text_color(t.warning);
                    let title = if item.kind == Kind::Question {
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
                        ui.text(tr!("more-items", count = count - 1))
                            .muted()
                            .type_style(d::CAPTION);
                    }
                    ui.spacer();
                    if ui
                        .button(tr!("stop-task"))
                        .small()
                        .ghost()
                        .disabled(disabled)
                        .clicked()
                    {
                        m.interrupt();
                    }
                });
            let max_height = (ui.window_size().1 * 0.32).clamp(80., 180.);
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
                            .outline()
                            .disabled(disabled)
                            .clicked()
                        {
                            m.answer(item, "decline");
                        }
                        if ui
                            .button(tr!("allow-once"))
                            .primary()
                            .disabled(disabled)
                            .clicked()
                        {
                            m.answer(item, "accept");
                        }
                    });
            } else {
                let mut ready = !disabled;
                ui.scroll().w_fill().max_h(max_height).children(|ui| {
                    for q in item.meta["questions"].as_array().into_iter().flatten() {
                        let Some(id) = q["id"].as_str() else {
                            continue;
                        };
                        ui.column()
                            .w_fill()
                            .gap(space::SM)
                            .pb(space::XS)
                            .children(|ui| {
                                ui.text(q["question"].as_str().unwrap_or(tr!("enter-an-answer")))
                                    .font_medium()
                                    .w_fill();
                                let answer =
                                    m.answers.entry(format!("{}/{id}", item.id)).or_default();
                                if let Some(options) =
                                    q["options"].as_array().filter(|o| !o.is_empty())
                                {
                                    ui.radio_group(answer)
                                        .aria_label(
                                            q["question"].as_str().unwrap_or(tr!("options")),
                                        )
                                        .children(|group| {
                                            for label in
                                                options.iter().filter_map(|o| o["label"].as_str())
                                            {
                                                group.item(label.to_owned(), label);
                                            }
                                        });
                                }
                                ui.text_input(answer)
                                    .aria_label(q["question"].as_str().unwrap_or(tr!("answer")))
                                    .w_fill()
                                    .placeholder(tr!("type-an-answer"));
                                ready &= !answer.trim().is_empty();
                            });
                    }
                });
                if ui
                    .button(tr!("submit-answer"))
                    .primary()
                    .disabled(!ready)
                    .clicked()
                {
                    m.answer(item, "");
                }
            }
        });
}
