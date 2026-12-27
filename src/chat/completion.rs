use super::*;
use cpui::{Align, Place, Side};
use helmr_protocol::{Command, CompletionSource, Completions};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

// Kept on Model so a reply from one host cannot populate another host's menu.
#[derive(Default)]
pub(crate) struct Cache {
    pub enabled: bool,
    current: Option<Request>,
}

struct Request {
    cwd: String,
    source: CompletionSource,
    at: Instant,
    result: Option<Result<Completions, String>>,
}

impl Cache {
    pub fn receive(
        &mut self,
        cwd: &str,
        source: &CompletionSource,
        data: serde_json::Value,
        error: Option<helmr_protocol::Error>,
    ) {
        if let Some(req) = &mut self.current
            && req.cwd == cwd
            && &req.source == source
        {
            req.result = Some(match error {
                Some(e) => Err(e.message),
                None => serde_json::from_value(data).map_err(|_| "无法读取候选项".to_owned()),
            });
        }
    }
}

#[derive(Debug, PartialEq)]
struct Token {
    range: Range<usize>,
    files: bool,
    query: String,
}

fn token(text: &str, caret: usize) -> Option<Token> {
    let typed = text.get(..caret)?;
    let (start, files) = if typed.starts_with('/') && !typed.contains(char::is_whitespace) {
        if typed[1..].contains('/') {
            return None;
        }
        (0, false)
    } else {
        let start = typed.rfind('@')?;
        if typed[..start].ends_with(|c: char| c.is_ascii_alphanumeric() || "._+-/@".contains(c))
            || typed[start..].contains(char::is_whitespace)
        {
            return None;
        }
        (start, true)
    };
    let query = &typed[start + 1..];
    if query.starts_with('"') || query.len() > 4096 {
        return None;
    }
    Some(Token {
        range: start..caret,
        files,
        query: query.to_owned(),
    })
}

fn source(m: &Model, token: &Token) -> Option<CompletionSource> {
    if token.files {
        return Some(CompletionSource::Files {
            query: token.query.clone(),
        });
    }
    let session = m.summaries.get(&m.prefs.selected);
    let choice = m.choice();
    let provider = session
        .map(|s| &s.provider)
        .or_else(|| choice.map(|c| &c.provider))?;
    let model = m
        .options
        .get(m.compose_key())
        .map(|o| &o.source)
        .or_else(|| session.and_then(|s| s.model_source.as_ref()))
        .or_else(|| {
            choice
                .and_then(|c| m.draft_model(c).ok().flatten())
                .map(|m| &m.source)
        });
    Some(CompletionSource::Agent {
        provider: provider.clone(),
        profile: model.and_then(|s| s.profile.clone()),
        session: session.map(|s| s.id.clone()),
    })
}

impl Model {
    fn candidates(
        &mut self,
        ui: &mut Ui,
        token: &Token,
        changed: bool,
        elapsed: Duration,
    ) -> Result<Option<&Completions>, &str> {
        if self.prefs.folder.is_empty() {
            return Err("请先选择项目");
        }
        if !self.completions.enabled {
            return Err("请更新此主机上的 Helmr 后台以使用补全");
        }
        let source = source(self, token).ok_or("请先选择模型")?;
        let ttl = Duration::from_secs(if token.files { 3 } else { 30 });
        let refresh = self.completions.current.as_ref().is_none_or(|req| {
            req.cwd != self.prefs.folder
                || req.source != source
                || (changed
                    && req
                        .result
                        .as_ref()
                        .is_some_and(|r| r.is_err() || req.at.elapsed() > ttl))
        });
        if refresh {
            // Coalesce keystrokes while the previous search is still walking a large tree.
            if token.files
                && self.completions.current.as_ref().is_some_and(|req| {
                    matches!(req.source, CompletionSource::Files { .. })
                        && req.result.is_none()
                        && req.at.elapsed() < ttl
                        && req.cwd == self.prefs.folder
                })
            {
                ui.request_repaint_after(ttl);
                return Ok(None);
            }
            let delay = Duration::from_millis(90).saturating_sub(elapsed);
            if token.files && !token.query.is_empty() && !delay.is_zero() {
                ui.request_repaint_after(delay);
                return Ok(None);
            }
            let cwd = self.prefs.folder.clone();
            let sent = self.submit(Command::Complete {
                cwd: cwd.clone(),
                source: source.clone(),
            });
            self.completions.current = Some(Request {
                cwd,
                source,
                at: Instant::now(),
                result: (!sent).then(|| Err("无法加载候选项".into())),
            });
        }
        self.completions
            .current
            .as_ref()
            .and_then(|r| r.result.as_ref())
            .map(|r| r.as_ref().map_err(String::as_str))
            .transpose()
    }
}

struct Row<'a> {
    label: &'a str,
    detail: &'a str,
    kind: &'static str,
}

#[derive(Default)]
pub(super) struct Menu {
    active: Option<Token>,
    dismissed: bool,
    selected: usize,
    count: usize,
    loading: bool,
    scroll: bool,
    changed: Option<Instant>,
    panel: Option<cpui::Rect>,
}

impl Menu {
    pub(super) fn keys(&mut self, ui: &mut Ui, input: &Response) -> bool {
        if self.active.is_none() || self.dismissed || !input.focused() {
            return false;
        }
        if ui.key_pressed_on(input, Key::Escape) && ui.take_key(Key::Escape) {
            self.dismissed = true;
            return false;
        }
        if ui.input().shift || ui.input().command {
            return false;
        }
        if self.count > 0 {
            for (key, step) in [(Key::Up, self.count - 1), (Key::Down, 1)] {
                if ui.key_pressed_on(input, key) && ui.take_key(key) {
                    self.selected = (self.selected + step) % self.count;
                    self.scroll = true;
                }
            }
        }
        if self.count == 0 && !self.loading {
            return false;
        }
        let pick = [Key::Enter, Key::Tab]
            .into_iter()
            .any(|key| ui.key_pressed_on(input, key) && ui.take_key(key));
        pick && self.count > 0
    }

    pub(super) fn show(&mut self, ui: &mut Ui, m: &mut Model, input: &Response, accept: bool) {
        let pointer_inside = self
            .panel
            .zip(ui.input().pointer)
            .is_some_and(|(p, (x, y))| p.contains(x, y));
        let draft = m.drafts.get(m.compose_key()).map_or("", String::as_str);
        let active = ui
            .text_selection(input)
            .filter(|s| s.range().is_empty() && (input.focused() || pointer_inside))
            .and_then(|s| token(draft, s.caret));
        let changed = self.active != active;
        if changed {
            self.active = active;
            self.dismissed = false;
            self.changed = Some(Instant::now());
            self.selected = 0;
            self.scroll = true;
        }
        let Some(active) = &self.active else {
            self.panel = None;
            return;
        };
        if self.dismissed {
            return;
        }
        let next = draft[active.range.end..].chars().next();
        let elapsed = self.changed.map_or(Duration::ZERO, |t| t.elapsed());
        let mut rows = Vec::new();
        let result = m.candidates(ui, active, changed, elapsed);
        self.loading = matches!(result, Ok(None));
        let hint = match result {
            Err(message) => message,
            Ok(None) => "正在加载…",
            Ok(Some(Completions::Files { paths, truncated })) => {
                for path in paths {
                    rows.push(Row {
                        label: path.rsplit('/').next().unwrap(),
                        detail: path,
                        kind: "文件",
                    });
                }
                if *truncated {
                    "继续输入以缩小范围"
                } else if rows.is_empty() {
                    "没有匹配的文件"
                } else {
                    ""
                }
            }
            Ok(Some(Completions::Commands(commands))) => {
                let q = active.query.to_lowercase();
                let skills = matches!(q.as_str(), "skills" | "skill" | "技能");
                for c in commands {
                    if (skills && c.skill)
                        || c.invocation.to_lowercase().contains(&q)
                        || c.description.to_lowercase().contains(&q)
                    {
                        rows.push(Row {
                            label: &c.invocation,
                            detail: &c.description,
                            kind: if c.skill { "技能" } else { "命令" },
                        });
                    }
                }
                if !q.is_empty() {
                    rows.sort_by_cached_key(|r| {
                        let label = r
                            .label
                            .trim_start_matches(['/', '$'])
                            .trim_start_matches("skill:")
                            .to_lowercase();
                        (label != q, !label.starts_with(&q), !label.contains(&q))
                    });
                }
                if rows.is_empty() {
                    "没有匹配的命令或技能"
                } else {
                    ""
                }
            }
        };
        self.scroll |= self.count == 0 && !rows.is_empty();
        self.count = rows.len();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        let (panel, clicked) = popup(ui, input, &rows, self.selected, self.scroll, hint);
        self.panel = Some(panel);
        self.scroll = false;
        if let Some(row) = clicked
            .or_else(|| (accept && !changed).then_some(self.selected))
            .and_then(|i| rows.get(i))
        {
            let mut insert = if active.files {
                let path = row.detail;
                if path.contains(char::is_whitespace) || path.contains('"') {
                    format!("@{path:?}")
                } else {
                    format!("@{path}")
                }
            } else {
                row.label.to_owned()
            };
            if !next.is_some_and(char::is_whitespace) {
                insert.push(' ');
            }
            ui.replace_text(input, active.range.clone(), &insert);
            if next == Some(' ') {
                let caret = active.range.start + insert.len() + 1;
                ui.select_text(input, caret..caret);
            }
            ui.focus(input);
            self.dismissed = true;
        }
    }
}

fn popup(
    ui: &mut Ui,
    input: &Response,
    rows: &[Row<'_>],
    selected: usize,
    scroll: bool,
    hint: &str,
) -> (cpui::Rect, Option<usize>) {
    let t = ui.theme();
    let place = Place::Anchored {
        anchor: input.rect(),
        side: Side::Top,
        align: Align::Start,
    };
    let window = ui.window_size().1;
    let room = input.rect().y.max(window - input.rect().bottom());
    let height = ((window * 0.45).min(room - 48.)) as i32;
    let width = input.rect().w.clamp(260., 480.);
    let mut clicked = None;
    let (_, panel) = ui
        .overlay_for(input, place)
        .w(width)
        .bg(t.surface)
        .rounded(radius::PANEL)
        .shadow_md()
        .border(1, t.border)
        .p(space::XS)
        .children_with_response(|ui| {
            if !rows.is_empty() {
                let n = (height / d::DETAIL_ROW).clamp(1, 6).min(rows.len() as i32);
                ui.scroll().w_fill().h(d::DETAIL_ROW * n).children(|ui| {
                    for (i, row) in rows.iter().enumerate() {
                        ui.stack().w_fill().h(d::DETAIL_ROW).children(|ui| {
                            let mut theme = t;
                            theme.control_height = d::DETAIL_ROW as f32;
                            let r = ui.with_theme(theme, |ui| {
                                ui.button("")
                                    .ghost()
                                    .w_fill()
                                    .aria_label(format!(
                                        "{} {} {}",
                                        row.kind, row.label, row.detail
                                    ))
                                    .response()
                            });
                            if r.clicked() {
                                clicked = Some(i);
                            }
                            if i == selected && scroll {
                                ui.scroll_into_view(&r);
                            }
                            let content = ui
                                .row()
                                .fill()
                                .items_center()
                                .gap(space::SM)
                                .px(space::SM)
                                .rounded(radius::ROW);
                            let content = if i == selected {
                                content.bg(t.muted)
                            } else {
                                content
                            };
                            content.children(|ui| {
                                let icon = match row.kind {
                                    "文件" => I::File,
                                    "技能" => I::Zap,
                                    _ => I::Terminal,
                                };
                                ui.icon(icon).size(d::ICON).text_color(if i == selected {
                                    t.accent
                                } else {
                                    t.muted_foreground
                                });
                                ui.column().w_fill().gap(space::XXS).children(|ui| {
                                    ui.text(row.label)
                                        .type_style(d::LABEL)
                                        .font_medium()
                                        .w_fill()
                                        .truncate();
                                    if !row.detail.is_empty() && row.detail != row.label {
                                        ui.text(row.detail)
                                            .type_style(d::CAPTION)
                                            .muted()
                                            .w_fill()
                                            .truncate();
                                    }
                                });
                                ui.text(row.kind).type_style(d::CAPTION).muted();
                            });
                        });
                    }
                });
            }
            ui.row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .px(space::SM)
                .items_center()
                .children(|ui| {
                    ui.text(hint)
                        .type_style(d::CAPTION)
                        .muted()
                        .w_fill()
                        .truncate();
                    if !rows.is_empty() {
                        ui.text("↑↓ 选择    ↵ 填入    Esc 关闭")
                            .type_style(d::CAPTION)
                            .muted();
                    }
                });
        });
    (panel.rect(), clicked)
}

#[cfg(test)]
#[test]
fn completion_respects_caret_and_command_boundaries() {
    let text = "看一下@src/示例 后面的文字";
    let caret = text.find(' ').unwrap();
    let active = token(text, caret).unwrap();
    assert!(active.files);
    assert_eq!(&text[active.range], "@src/示例");
    assert_eq!(token("/review", 7).unwrap().query, "review");
    for plain in [
        "dev@example.com",
        "https://host/x",
        "a/b",
        "/usr/bin",
        "/review 参数",
        "@src/lib.rs ",
    ] {
        assert!(token(plain, plain.len()).is_none(), "{plain}");
    }
}
