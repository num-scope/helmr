use super::{Chat, HashMap, HashSet, I, Item, Kind, State, Typography, Ui, d, literal, space};
use crate::markdown::Document;

pub(super) enum Row<'a> {
    Message(&'a Item),
    Steps(Vec<Step<'a>>),
}

pub(super) struct Step<'a> {
    pub(super) item: &'a Item,
    result: Option<&'a Item>,
}

impl Row<'_> {
    pub fn key(&self) -> &str {
        match self {
            Self::Message(i) => &i.id,
            Self::Steps(s) => &s[0].item.id,
        }
    }
}

fn call_id(item: &Item) -> Option<&str> {
    item.meta["call_id"]
        .as_str()
        .or_else(|| item.id.strip_suffix("/result"))
}

pub(super) fn rows(items: &[Item]) -> Vec<Row<'_>> {
    let mut pair = HashMap::new();
    for item in items {
        if item.kind == Kind::ToolCall {
            pair.insert((&item.turn_id, item.id.as_str()), None);
        }
    }
    for result in items.iter().filter(|i| i.kind == Kind::ToolResult) {
        if let Some(id) = call_id(result)
            && let Some(slot) = pair.get_mut(&(&result.turn_id, id))
        {
            *slot = Some(result);
        }
    }
    let mut rows = Vec::new();
    for i in items {
        let step = match i.kind {
            Kind::Progress if i.text.trim().is_empty() && i.state == State::Done => continue,
            Kind::Progress | Kind::ToolCall | Kind::Diff | Kind::Plan => true,
            Kind::Approval | Kind::Question => {
                if i.state == State::Pending {
                    continue;
                }
                true
            }
            Kind::ToolResult
                if call_id(i).is_some_and(|id| pair.contains_key(&(&i.turn_id, id))) =>
            {
                continue;
            }
            Kind::ToolResult => true,
            Kind::Assistant => i.meta["phase"] == "commentary",
            _ => false,
        };
        if !step {
            rows.push(Row::Message(i));
            continue;
        }
        let result = pair.get(&(&i.turn_id, i.id.as_str())).copied().flatten();
        let entry = Step { item: i, result };
        if let Some(Row::Steps(group)) = rows.last_mut()
            && group[0].item.turn_id == i.turn_id
        {
            group.push(entry);
        } else {
            rows.push(Row::Steps(vec![entry]));
        }
    }
    rows
}

fn fold(
    ui: &mut Ui,
    user: &mut HashSet<String>,
    key: &str,
    auto: bool,
    title: &str,
    busy: bool,
    failed: bool,
) -> bool {
    let closed = format!("-{key}");
    let open = user.contains(key) || (auto && !user.contains(&closed));
    let t = ui.theme();
    let clicked = ui
        .row()
        .w_fill()
        .items_center()
        .gap(space::XS)
        .children(|ui| {
            if busy && key.starts_with("steps/") {
                ui.spinner().size(d::STATUS_ICON).aria_label("进行中");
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
            } else if busy {
                t.foreground
            } else {
                t.muted_foreground
            };
            ui.with_theme(theme, |ui| {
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
                        if open { "收起" } else { "展开" },
                        title
                    ))
                    .clicked()
            })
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
        return !open;
    }
    open
}

impl Chat {
    pub(super) fn document(&mut self, ui: &mut Ui, item: &Item, size: i32) {
        let dark = ui.theme().is_dark();
        let key = (item.session.clone(), item.id.clone());
        if self
            .cache
            .get(&key)
            .is_none_or(|(seq, theme, _)| *seq != item.updated_seq || *theme != dark)
        {
            let doc = Document::parse(&item.text, dark, item.state != State::Streaming);
            self.cache
                .insert(key.clone(), (item.updated_seq, dark, doc));
        }
        self.cache[&key].2.render(ui, size, &mut self.media);
    }
    pub(super) fn steps(
        &mut self,
        ui: &mut Ui,
        group: &[Step<'_>],
        active: bool,
        user: &mut HashSet<String>,
        size: i32,
    ) {
        let first = group[0].item;
        let key = format!("steps/{}/{}", first.session, first.id);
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
                0 => "不到 1 秒".into(),
                1..=59 => format!("{seconds} 秒"),
                _ => format!("{} 分 {} 秒", seconds / 60, seconds % 60),
            }
        });
        let title = if failures > 0 {
            format!("{count} 个步骤 · {failures} 项失败")
        } else if interrupted {
            format!("已停止 · {count} 个步骤")
        } else if let Some(elapsed) = elapsed {
            if active {
                format!("正在处理 · {elapsed}")
            } else {
                format!("已用时 {elapsed}")
            }
        } else if active {
            format!("正在处理 · {count} 个步骤")
        } else {
            format!("已完成 {count} 个步骤")
        };
        let expanded = fold(
            ui,
            user,
            &key,
            active || failures > 0,
            &title,
            active,
            failures > 0,
        );
        ui.separator();
        if !expanded {
            return;
        }
        ui.column()
            .w_fill()
            .pt(space::SM)
            .gap(space::SM)
            .children(|ui| {
                for step in group {
                    ui.key(&step.item.id, |ui| self.step(ui, step, user, size));
                }
            });
    }
    fn step(&mut self, ui: &mut Ui, step: &Step<'_>, user: &mut HashSet<String>, size: i32) {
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
                "已答复".to_string()
            } else {
                "请求已失效".to_string()
            }
        } else if let Some(title) = i.meta["title"].as_str() {
            title.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            match i.kind {
                Kind::Plan => "计划".into(),
                Kind::Diff => "文件变更".into(),
                Kind::ToolResult => "输出".into(),
                Kind::ToolCall => format!("运行 {}", i.text.lines().next().unwrap_or_default()),
                _ => "思考摘要".into(),
            }
        };
        if failed {
            title.insert_str(0, "失败 · ");
        }
        if i.state == State::Cancelled {
            title.insert_str(0, "已停止 · ");
        }
        if let Some(ms) = i.meta["duration_ms"].as_u64().filter(|m| *m >= 1000) {
            title.push_str(&format!(" · {:.1} 秒", ms as f32 / 1000.));
        }
        if let Some(code) = i.meta["exit_code"].as_i64().filter(|c| *c != 0) {
            title.push_str(&format!(" · 退出码 {code}"));
        }
        let output = step.result.map(|r| r.text.as_str()).unwrap_or("");
        if i.text.is_empty() && output.is_empty() {
            ui.row()
                .w_fill()
                .h(d::SMALL_CONTROL)
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    if busy {
                        ui.icon(I::Clock)
                            .size(d::STATUS_ICON)
                            .text_color(t.muted_foreground);
                    } else {
                        ui.icon(if failed { I::Close } else { I::Check })
                            .text_color(t.muted_foreground)
                            .size(d::STATUS_ICON);
                    }
                    ui.text(&title)
                        .type_style(d::LABEL)
                        .w_fill()
                        .truncate()
                        .text_color(if failed { t.danger } else { t.muted_foreground });
                });
            return;
        }
        let key = format!("item/{}/{}", i.session, i.id);
        let show = failed || (busy && matches!(i.kind, Kind::Plan | Kind::Progress));
        if !fold(ui, user, &key, show, &title, busy, failed) {
            return;
        }
        ui.column()
            .w_fill()
            .gap(space::SM)
            .pb(space::SM)
            .children(|ui| {
                if matches!(i.kind, Kind::Progress | Kind::Plan) {
                    self.document(ui, i, size);
                } else if !i.text.is_empty() {
                    literal(
                        ui,
                        match i.kind {
                            Kind::Diff => "diff",
                            Kind::ToolCall if i.meta["type"].is_null() => "命令",
                            _ => "输出",
                        },
                        &i.text,
                    );
                }
                if !output.is_empty() {
                    literal(ui, "输出", output);
                }
            });
    }
}
