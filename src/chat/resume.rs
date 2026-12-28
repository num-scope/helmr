//! The native history picker is scoped to one host and agent, independently of global search.
use super::{I, Key, Model, Typography, Ui, completion, d, radius, space};
use cpui::Shortcut;
use helmr_protocol::{Command, CompletionSource, Error, Kind};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

pub const DIALOG: &str = "native-history";

#[derive(Deserialize)]
struct Thread {
    handle: String,
    id: String,
    cwd: String,
    title: String,
    preview: String,
    updated_at: u64,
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
    preview: Option<String>,
    messages: Vec<(Kind, String)>,
    pub opening: Option<String>,
    pub error: String,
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
            self.rows
                .extend(rows.into_iter().filter(|r| ids.insert(r.id.clone())));
            self.next = data["cursor"].as_str().map(str::to_owned);
        } else {
            self.error = "无法读取历史对话".into();
        }
    }

    pub fn preview_reply(&mut self, handle: String, data: Value, error: Option<Error>) {
        if self.preview.as_ref() != Some(&handle) {
            return;
        }
        self.messages = serde_json::from_value(data["messages"].clone()).unwrap_or_default();
        if self.messages.is_empty() {
            self.messages.push((
                Kind::Notice,
                error
                    .map(|e| e.message)
                    .unwrap_or_else(|| "没有可预览的文字".into()),
            ));
        }
    }
}

impl Model {
    pub(super) fn can_browse_history(&self) -> bool {
        self.completions.native_history
            && matches!(completion::agent_source(self), Some(CompletionSource::Agent{provider,..})
            if matches!(provider.as_str(),"codex"|"pi"|"grok") && self.capabilities.get(&provider).is_some_and(|c|c.resume))
    }

    pub(super) fn open_history(&mut self, ui: &mut Ui, query: String) {
        let Some(CompletionSource::Agent { provider, .. }) = completion::agent_source(self) else {
            return;
        };
        self.native = Picker {
            provider,
            folder: self.prefs.folder.clone(),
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
            picker.preview = None;
            picker.messages.clear();
        }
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
        let codex = p.provider == "codex";
        let root = self.prefs.workspace.root(&p.folder);
        let repo = codex
            && self
                .prefs
                .workspace
                .worktrees
                .values()
                .any(|w| w.project == root);
        let host = if self.prefs.host.is_empty() {
            "本机"
        } else {
            &self.prefs.host
        };
        let title = format!("{} 历史对话", crate::provider_name(&p.provider));
        let mut pick = None;
        let mut fetch = None;
        let mut preview = None;
        ui.dialog(DIALOG).title(title).children(|ui| {
            let t = ui.theme();
            let ime = !ui.input().preedit.is_empty();
            let keys = !p.composing && !ime && p.opening.is_none();
            p.composing = ime;
            let up = keys && ui.take_key(Key::Up);
            let down = keys && ui.take_key(Key::Down);
            let enter = keys && ui.take_key(Key::Enter);
            let mut show_preview = codex && keys && ui.shortcut_pressed(Shortcut::new('t').ctrl());
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::XS)
                .children(|ui| {
                    for (scope, label) in [(0, "当前目录"), (1, "同一仓库"), (2, "全部目录")]
                    {
                        if scope == 1 && !repo {
                            continue;
                        }
                        let button = ui.button(label);
                        let button = if scope == p.scope {
                            button.outline()
                        } else {
                            button.ghost()
                        };
                        if button.clicked() && scope != p.scope {
                            p.scope = scope;
                            fetch = Some(false);
                        }
                    }
                    ui.spacer();
                    ui.text(host).truncate().type_style(d::CAPTION).muted();
                });
            let changed = ui
                .text_input(&mut p.query)
                .icon(I::Search)
                .placeholder("筛选历史对话")
                .aria_label("筛选历史对话")
                .clearable()
                .autofocus()
                .w_fill()
                .response()
                .changed();
            if fetch.is_some() {
                return;
            }
            if changed {
                p.selected = 0;
                p.preview = None;
            }
            let query = p.query.trim().to_lowercase();
            let rows = p
                .rows
                .iter()
                .filter(|r| {
                    query.is_empty()
                        || format!("{} {} {} {}", r.title, r.preview, r.cwd, r.id)
                            .to_lowercase()
                            .contains(&query)
                })
                .collect::<Vec<_>>();
            let n = rows.len();

            if !p.error.is_empty() {
                ui.text(&p.error).type_style(d::LABEL).text_color(t.danger);
                if ui.button("重试").outline().clicked() {
                    fetch = Some(false);
                }
            }
            if n > 0 {
                p.selected = p.selected.min(n - 1);
                if up {
                    p.selected = (p.selected + n - 1) % n;
                }
                if down {
                    p.selected = (p.selected + 1) % n;
                }
                let current = rows[p.selected];
                if up || down {
                    p.preview = None;
                }
                let room =
                    (ui.window_size().1 as i32 - 296).clamp(2 * d::DETAIL_ROW, 6 * d::DETAIL_ROW);
                if p.preview.is_some() {
                    ui.text(&current.title)
                        .type_style(d::CONTROL)
                        .font_medium()
                        .truncate()
                        .w_fill();
                    ui.scroll().w_fill().h(room).children(|ui| {
                        ui.column().w_fill().gap(space::SM).children(|ui| {
                            if p.messages.is_empty() {
                                ui.text("正在读取预览…").type_style(d::LABEL).muted();
                            }
                            for (kind, text) in &p.messages {
                                let who = match kind {
                                    Kind::User => "你",
                                    Kind::Assistant => "Codex",
                                    _ => "预览",
                                };
                                ui.text(who).type_style(d::CAPTION).text_color(t.accent);
                                ui.text(text).w_fill().type_style(d::LABEL);
                            }
                        });
                    });
                } else {
                    ui.scroll()
                        .w_fill()
                        .h(room.min(n as i32 * d::DETAIL_ROW))
                        .children(|ui| {
                            ui.column().w_fill().gap(0).children(|ui| {
                                for (i, r) in rows.iter().enumerate() {
                                    let active = p.selected == i;
                                    let (_, row) = ui
                                        .row()
                                        .w_fill()
                                        .h(d::DETAIL_ROW)
                                        .px(space::MD)
                                        .items_center()
                                        .gap(space::SM)
                                        .rounded(radius::ROW)
                                        .bg(t.accent.alpha(if active { 0.12 } else { 0. }))
                                        .hover(|s| s.bg(t.foreground.alpha(0.07)))
                                        .children_with_response(|ui| {
                                            crate::agent::mark(ui, &p.provider);
                                            ui.column().gap(space::XXS).w_fill().children(|ui| {
                                                ui.text(&r.title)
                                                    .type_style(d::CONTROL)
                                                    .font_medium()
                                                    .truncate()
                                                    .w_fill();
                                                let detail = if p.scope == 0
                                                    && !r.preview.is_empty()
                                                    && r.preview != r.title
                                                {
                                                    r.preview.replace('\n', " ")
                                                } else {
                                                    crate::compact_path(&r.cwd)
                                                };
                                                ui.text(detail)
                                                    .type_style(d::CAPTION)
                                                    .muted()
                                                    .w_fill()
                                                    .truncate();
                                            });
                                            if r.updated_at > 0 {
                                                ui.text(crate::sidebar::age(r.updated_at))
                                                    .type_style(d::CAPTION)
                                                    .muted();
                                            }
                                        });
                                    if active && (up || down || changed) {
                                        ui.scroll_into_view(&row);
                                    }
                                    if crate::click(ui, &row) {
                                        pick = Some(r.handle.clone());
                                    }
                                }
                            });
                        });
                }
                ui.row()
                    .w_fill()
                    .gap(space::SM)
                    .items_center()
                    .children(|ui| {
                        ui.text(format!("{} / {n}", p.selected + 1))
                            .type_style(d::CAPTION)
                            .muted();
                        ui.spacer();
                        if codex
                            && ui
                                .button(if p.preview.is_some() {
                                    "返回列表"
                                } else {
                                    "预览  ⌃T"
                                })
                                .ghost()
                                .clicked()
                        {
                            show_preview = true;
                        }
                        if ui
                            .button(if p.opening.is_some() {
                                "正在打开…"
                            } else {
                                "继续对话  ↵"
                            })
                            .disabled(p.opening.is_some())
                            .clicked()
                            || enter
                        {
                            pick = Some(current.handle.clone());
                        }
                    });
                if show_preview {
                    if p.preview.take().is_none() {
                        preview = Some(current.handle.clone());
                        p.preview = preview.clone();
                        p.messages.clear();
                    }
                    ui.request_repaint();
                }
            } else if p.error.is_empty() && p.ticket.is_none() {
                let line = if !query.is_empty() {
                    "没有匹配的历史对话"
                } else if p.scope == 2 {
                    "该智能体还没有已保存的对话"
                } else {
                    "这个目录没有历史对话，可以切换到「全部目录」"
                };
                ui.text(line).type_style(d::LABEL).muted();
            }
            if p.ticket.is_some() {
                ui.text("正在读取历史对话…").type_style(d::LABEL).muted();
            } else if p.next.is_some()
                && p.preview.is_none()
                && ui.button("加载更早的对话").ghost().clicked()
            {
                fetch = Some(true);
            }
        });
        if p.opening.is_some() {
            return false;
        }
        if let Some(handle) = pick {
            if self.pending.contains("") {
                ui.toast("正在创建对话，请稍后再试");
                return false;
            }
            let op_id = Uuid::new_v4().to_string();
            let permission_mode = self
                .native
                .rows
                .iter()
                .find(|row| row.handle == handle)
                .and_then(|row| self.preferred_permission(&row.cwd, &self.native.provider));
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
                self.native.error = self.error.clone();
            }
        } else if let Some(more) = fetch {
            self.load_threads(more);
        } else if let Some(handle) = preview
            && !self.submit(Command::Preview { handle })
        {
            self.native.preview = None;
            self.native.error = self.error.clone();
        }
        false
    }
}
