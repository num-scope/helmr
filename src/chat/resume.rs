//! The native history picker is scoped to one host and agent, independently of global search.
use super::{I, Key, Model, Typography, Ui, completion, d, radius, space};
use helmr_protocol::{Command, CompletionSource, Error};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

pub const DIALOG: &str = "native-history";

pub(super) fn open_elsewhere(ui: &mut Ui, m: &mut Model, status: helmr_protocol::Status) {
    let disabled = !m.online
        || m.pending.contains(&m.prefs.selected)
        || status != helmr_protocol::Status::Failed;
    let border = ui.theme().border;
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::MD)
        .pl(space::XL)
        .pr(space::MD)
        .py(space::LG)
        .rounded(space::XL)
        .border(1, border)
        .children(|ui| {
            ui.icon(I::LockKeyhole).size(d::SEND_ICON);
            ui.column().w_fill().gap(space::XS).children(|ui| {
                ui.text(tr!("chat-open-elsewhere"))
                    .type_style(d::LABEL)
                    .font_semibold();
                ui.text(tr!("chat-retry-after-close"))
                    .type_style(d::LABEL)
                    .muted();
            });
            ui.column().w(1).h(space::XXL).bg(border).children(|_| {});
            ui.row().gap(space::XS).items_center().children(|ui| {
                if ui.button(tr!("retry")).ghost().disabled(disabled).clicked() {
                    m.resume();
                }
                if ui
                    .button(tr!("fork-chat"))
                    .ghost()
                    .disabled(disabled)
                    .clicked()
                {
                    m.fork_thread();
                }
            });
        });
}

#[derive(Deserialize)]
struct Thread {
    handle: String,
    id: String,
    cwd: String,
    title: String,
    updated_at: u64,
}

impl Thread {
    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || [&self.title, &self.cwd, &self.id]
                .iter()
                .any(|text| text.to_lowercase().contains(query))
    }

    fn row(
        &self,
        ui: &mut Ui,
        provider: &str,
        selected: bool,
        show_folder: bool,
    ) -> cpui::Response {
        let t = ui.theme();
        let focus = crate::motion::state(ui, ("history", &self.handle), selected);
        let (_, row) = ui
            .row()
            .w_fill()
            .h(if show_folder {
                d::DETAIL_ROW
            } else {
                d::NAV_ROW
            })
            .px(space::MD)
            .items_center()
            .gap(space::MD)
            .rounded(radius::ROW)
            .bg(t.accent.alpha(0.13 * focus))
            .hover(|s| s.bg(t.foreground.alpha(0.07)))
            .children_with_response(|ui| {
                crate::agent::mark(ui, provider);
                ui.column().gap(space::XXS).w_fill().children(|ui| {
                    ui.text(&self.title)
                        .type_style(d::CONTROL)
                        .font_medium()
                        .truncate()
                        .w_fill();
                    if show_folder {
                        ui.text(crate::compact_path(&self.cwd))
                            .type_style(d::CAPTION)
                            .muted()
                            .w_fill()
                            .truncate();
                    }
                });
                if self.updated_at > 0 {
                    ui.text(crate::sidebar::age(self.updated_at))
                        .type_style(d::CAPTION)
                        .muted();
                }
            });
        row
    }
}

#[derive(Default)]
pub(crate) struct Picker {
    provider: String,
    folder: String,
    scope: usize,
    query: String,
    composing: bool,
    rows: Vec<Thread>,
    selected: usize,
    ticket: Option<String>,
    next: Option<String>,
    reveal: bool,
    pub opening: Option<String>,
    error: String,
}

impl Picker {
    pub fn receive(&mut self, ticket: String, data: Value, error: Option<Error>) {
        if self.ticket.as_ref() != Some(&ticket) {
            return;
        }
        self.ticket = None;
        if let Some(e) = error {
            self.error = e.message;
            return;
        }
        if let Ok(rows) = serde_json::from_value::<Vec<Thread>>(data["items"].clone()) {
            let mut ids = self
                .rows
                .iter()
                .map(|t| t.id.clone())
                .collect::<std::collections::HashSet<_>>();
            let offset = self.rows.len();
            self.rows
                .extend(rows.into_iter().filter(|r| ids.insert(r.id.clone())));
            self.next = data["cursor"]
                .as_str()
                .filter(|c| !c.is_empty() && Some(*c) != self.next.as_deref())
                .map(str::to_owned);
            // Move to the first new match only after the next page has arrived.
            let query = self.query.trim().to_lowercase();
            if self.opening.is_none() && self.rows[offset..].iter().any(|r| r.matches(&query)) {
                self.selected = self.rows[..offset]
                    .iter()
                    .filter(|r| r.matches(&query))
                    .count();
                self.reveal = true;
            }
        } else {
            self.error = tr!("load-history-failed").into();
        }
    }
}

impl Model {
    pub(super) fn can_browse_history(&self) -> bool {
        self.completions.native_history
            && matches!(completion::agent_source(self), Some(CompletionSource::Agent{provider,..})
            if self.composer_capabilities(&provider).is_some_and(|c| c.history.unwrap_or(c.resume)))
    }

    pub(super) fn open_history(&mut self, ui: &mut Ui, query: String) {
        let Some(CompletionSource::Agent { provider, .. }) = completion::agent_source(self) else {
            return;
        };
        self.native = Picker {
            provider,
            folder: self.prefs.folder.clone(),
            scope: if self.prefs.folder.is_empty() { 2 } else { 0 },
            query,
            ..Default::default()
        };
        self.load_threads(false);
        ui.open_dialog(DIALOG);
    }

    fn load_threads(&mut self, more: bool) {
        let picker = &mut self.native;
        if !more {
            picker.rows.clear();
            picker.selected = 0;
            picker.next = None;
        }
        picker.ticket = None;
        picker.error.clear();
        let w = &self.prefs.workspace;
        let folders = match picker.scope {
            0 => vec![picker.folder.clone()],
            1 => {
                let root = w.root(&picker.folder);
                std::iter::once(root.to_string())
                    .chain(
                        w.worktrees
                            .iter()
                            .filter(|(_, link)| link.project == root)
                            .map(|(cwd, _)| cwd.clone()),
                    )
                    .collect()
            }
            _ => Vec::new(),
        };
        let ticket = Uuid::new_v4().to_string();
        let cmd = Command::Threads {
            ticket: ticket.clone(),
            provider: picker.provider.clone(),
            folders,
            cursor: picker.next.clone(),
        };
        if self.submit(cmd) {
            self.native.ticket = Some(ticket);
        } else {
            self.native.error = self.error.clone();
        }
    }

    pub(crate) fn history_dialog(&mut self, ui: &mut Ui) -> bool {
        if !ui.is_dialog_open(DIALOG) {
            if !self.native.provider.is_empty() {
                self.native = Default::default();
            }
            return false;
        }
        let p = &mut self.native;
        if p.provider.is_empty() {
            ui.close_dialog(DIALOG);
            return true;
        }
        let root = self.prefs.workspace.root(&p.folder);
        let repo = matches!(p.provider.as_str(), "codex" | "claude" | "antigravity")
            && self
                .prefs
                .workspace
                .worktrees
                .values()
                .any(|w| w.project == root);
        let host = if self.prefs.host.is_empty() {
            tr!("local")
        } else {
            &self.prefs.host
        };
        let title = tr!(
            "agent-chat-history",
            agent = crate::provider_name(&p.provider)
        );
        let mut pick = None;
        let mut fetch = None;
        ui.dialog(DIALOG).title(title).children(|ui| {
            let t = ui.theme();
            let opening = p.opening.is_some();
            let ime = !ui.input().preedit.is_empty();
            let keys = !p.composing && !ime && !opening;
            p.composing = ime;
            let up = keys && ui.take_key(Key::Up);
            let down = keys && ui.take_key(Key::Down);
            let enter = keys && ui.take_key(Key::Enter);

            ui.row()
                .w_fill()
                .items_center()
                .gap(space::XS)
                .children(|ui| {
                    let mut scope = p.scope;
                    if ui.segmented(&mut scope).small().children(|group| {
                        group.item(0, tr!("current-folder"));
                        if repo {
                            group.item(1, tr!("same-repository"));
                        }
                        group.item(2, tr!("all-folders"));
                    }) && !opening
                    {
                        p.scope = scope;
                        fetch = Some(false);
                    }
                    ui.spacer();
                    ui.icon(if self.prefs.host.is_empty() {
                        I::Monitor
                    } else {
                        I::Server
                    })
                    .size(d::STATUS_ICON)
                    .text_color(t.muted_foreground);
                    ui.text(host).truncate().type_style(d::CAPTION).muted();
                });
            let field = ui
                .text_input(&mut p.query)
                .icon(I::Search)
                .placeholder(tr!("filter-chat-history"))
                .aria_label(tr!("filter-chat-history"))
                .clearable()
                .autofocus()
                .disabled(opening)
                .w_fill()
                .response();
            if field.changed() {
                p.selected = 0;
                p.reveal = true;
            }
            let query = p.query.trim().to_lowercase();
            let rows = p
                .rows
                .iter()
                .filter(|r| r.matches(&query))
                .collect::<Vec<_>>();
            let n = if fetch.is_some() { 0 } else { rows.len() };
            let loading = fetch.is_some() || p.ticket.is_some();
            // Two rows with paths occupy the same height as three compact rows.
            let group = 2 * d::DETAIL_ROW;
            let room = ((ui.window_size().1 as i32 - 268) / group).clamp(2, 3) * group;
            if n == 0 {
                ui.column()
                    .w_fill()
                    .h(room)
                    .items_center()
                    .justify_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if loading {
                            d::spinner(ui, d::ICON, tr!("loading-chat-history"));
                        } else if p.error.is_empty() {
                            let line = if !query.is_empty() {
                                tr!("no-matching-chats")
                            } else if p.scope == 2 {
                                tr!("history-empty")
                            } else {
                                tr!("folder-history-empty")
                            };
                            ui.text(line).type_style(d::LABEL).muted();
                        } else {
                            ui.text(&p.error)
                                .type_style(d::LABEL)
                                .text_color(t.danger)
                                .line_clamp(3);
                        }
                    });
            } else {
                p.selected = p.selected.min(n - 1);
                if up {
                    p.selected = (p.selected + n - 1) % n;
                }
                if down {
                    p.selected = (p.selected + 1) % n;
                }
                let reveal = std::mem::take(&mut p.reveal) || up || down;
                let show_folder = p.scope != 0;
                ui.scroll().w_fill().h(room).children(|ui| {
                    ui.column().w_fill().gap(0).children(|ui| {
                        for (i, thread) in rows.iter().enumerate() {
                            let active = i == p.selected;
                            let row = thread.row(ui, &p.provider, active, show_folder);
                            if active && reveal {
                                ui.scroll_into_view(&row);
                            }
                            if !opening && crate::click(ui, &row) {
                                p.selected = i;
                                pick = Some(thread.handle.clone());
                            }
                        }
                    });
                });
            }
            ui.row()
                .w_fill()
                .gap(space::MD)
                .items_center()
                .children(|ui| {
                    if !loading && !p.error.is_empty() {
                        if ui
                            .button(tr!("retry"))
                            .outline()
                            .tooltip(&p.error)
                            .disabled(opening)
                            .clicked()
                        {
                            fetch = Some(p.next.is_some());
                        }
                        if n > 0 {
                            ui.text(tr!("load-history-failed"))
                                .type_style(d::LABEL)
                                .text_color(t.danger);
                        }
                    } else if loading && n > 0 {
                        d::spinner(ui, d::ICON, tr!("loading-chat-history"));
                        ui.text(tr!("loading-chat-history"))
                            .type_style(d::LABEL)
                            .muted();
                    } else if !loading
                        && p.next.is_some()
                        && ui
                            .button(tr!("load-older-chats"))
                            .icon(I::ChevronDown)
                            .ghost()
                            .disabled(opening)
                            .clicked()
                    {
                        fetch = Some(true);
                    }
                    ui.spacer();
                    if n > 0 {
                        ui.text(format!("{} / {n}", p.selected + 1))
                            .type_style(d::CAPTION)
                            .muted();
                    }
                    if (ui
                        .button(if opening {
                            tr!("opening")
                        } else {
                            tr!("resume-chat")
                        })
                        .disabled(opening || n == 0)
                        .clicked()
                        || (enter && n > 0))
                        && let Some(current) = rows.get(p.selected)
                    {
                        pick = Some(current.handle.clone());
                    }
                });
        });
        if p.opening.is_some() {
            return false;
        }
        if let Some(handle) = pick {
            if self.pending.contains("") {
                ui.toast(tr!("chat-creation-busy"));
                return false;
            }
            let op_id = Uuid::new_v4().to_string();
            let permission_mode =
                self.composer_capabilities(&self.native.provider)
                    .and_then(|caps| {
                        self.prefs
                            .settings
                            .chat
                            .permission(&self.native.provider, &caps.permission_modes)
                    });
            let model = self.composer_model();
            let cmd = Command::OpenThread {
                op_id: op_id.clone(),
                handle,
                permission_mode,
                model: model.map(|m| m.id.clone()),
                model_source: model.map(|m| m.source.clone()),
            };
            if self.submit(cmd) {
                self.native.opening = Some(op_id);
            } else {
                ui.toast(tr!("submit-failed"));
            }
        } else if let Some(more) = fetch {
            self.load_threads(more);
        }
        false
    }
}

#[test]
fn older_chats_select_the_first_new_match_and_ignore_stale_pages() {
    use serde_json::json;

    let row = |id: &str, title: &str| {
        json!({
            "id": id, "handle": id, "title": title, "cwd": "/project", "updated_at": 1
        })
    };
    let mut picker = Picker {
        query: "search".into(),
        ticket: Some("first".into()),
        ..Default::default()
    };
    let first = json!({"items":[row("a","Setup"), row("b","Search")], "cursor":"older"});
    picker.receive("first".into(), first, None);
    picker.ticket = Some("more".into());
    let more = json!({"items":[row("b","Search"), row("c","Tests"), row("d","Search UI")]});
    picker.receive("stale".into(), more.clone(), None);
    assert_eq!(picker.next.as_deref(), Some("older"));
    picker.receive("more".into(), more, None);
    assert_eq!(picker.rows.len(), 4);
    assert_eq!(picker.selected, 1);
    assert!(picker.next.is_none());
}
