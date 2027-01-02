//! Per-turn and per-operation reviews use the same inline file list.
use super::{I, Item, Typography, Ui, d, icon, radius, space};
use crate::{markdown::patch, media::Media};
use cpui::Color;
use std::{collections::HashSet, rc::Rc};

#[derive(Default)]
struct Review {
    files: Vec<File>,
    truncated: bool,
}

struct File {
    path: String,
    kind: String,
    previous: Option<String>,
    patches: Vec<(String, String)>,
    added: usize,
    removed: usize,
}

impl Review {
    fn push(&mut self, path: &str, moved: Option<&str>, kind: &str, text: &str) {
        let target = moved.unwrap_or(path);
        let index = self
            .files
            .iter()
            .position(|f| f.path == target)
            .unwrap_or_else(|| {
                self.files.push(File {
                    path: target.to_owned(),
                    kind: kind.into(),
                    previous: moved.map(|_| path.to_owned()),
                    patches: vec![],
                    added: 0,
                    removed: 0,
                });
                self.files.len() - 1
            });
        let file = &mut self.files[index];
        let mut body = text.trim_end_matches('\n');
        if (body.starts_with("diff --git ")
            || body.starts_with("--- ")
                && body.lines().nth(1).is_some_and(|s| s.starts_with("+++ ")))
            && let Some(start) = body.find("\n@@ ")
        {
            body = &body[start + 1..];
        }
        let marker = if kind == "add" { '+' } else { '-' };
        let raw = matches!(kind, "add" | "delete")
            && !body.starts_with("@@ ")
            && !body.starts_with("diff --git ")
            && !body.lines().all(|line| line.starts_with(marker));
        let mut patch = String::new();
        for line in body.lines() {
            let sign = if raw {
                marker
            } else {
                line.chars().next().unwrap_or(' ')
            };
            if raw {
                patch.push(sign);
            }
            file.added += usize::from(sign == '+');
            file.removed += usize::from(sign == '-');
            patch.push_str(line);
            patch.push('\n');
        }
        if !patch.is_empty() {
            file.patches.push((kind.to_owned(), patch));
        }
    }

    fn unified(&mut self, text: &str) {
        // Split at Git file boundaries, never at a deletion starting with "---".
        let starts =
            std::iter::once(0).chain(text.match_indices("\ndiff --git ").map(|(i, _)| i + 1));
        let mut ranges = starts.peekable();
        while let Some(start) = ranges.next() {
            let part = &text[start..ranges.peek().copied().unwrap_or(text.len())];
            let header = part.split_once("\n@@ ").map_or(part, |(h, _)| h);
            let value = |prefix: &str| {
                header
                    .lines()
                    .find_map(|s| s.strip_prefix(prefix))
                    .map(|s| s.trim_end_matches('\t').trim_matches('"'))
            };
            let old = value("--- ").and_then(|s| s.strip_prefix("a/"));
            let new = value("+++ ").and_then(|s| s.strip_prefix("b/"));
            let path = value("rename from ")
                .or(new)
                .or(old)
                .or_else(|| value("diff --git ").and_then(|s| s.split_once(" b/").map(|(_, p)| p)))
                .or_else(|| {
                    value("diff --git ").and_then(|s| s.split_once(" \"b/").map(|(_, p)| p))
                })
                .or_else(|| value("+++ "))
                .or_else(|| value("--- "))
                .unwrap_or(tr!("file-changes"));
            let kind = if value("new file mode ").is_some() || value("--- ") == Some("/dev/null") {
                "add"
            } else if value("deleted file mode ").is_some() || value("+++ ") == Some("/dev/null") {
                "delete"
            } else {
                "update"
            };
            let patch = part
                .find("\n@@ ")
                .map(|i| &part[i + 1..])
                .unwrap_or_else(|| {
                    if part.starts_with("diff --git ") {
                        ""
                    } else {
                        part
                    }
                });
            let moved = value("rename to ").map(git_path);
            self.push(&git_path(path), moved.as_deref(), kind, patch);
        }
    }

    fn parse(items: &[&Item]) -> Self {
        let mut review = Self::default();
        for item in items {
            review.truncated |=
                item.meta["truncated"] == true || item.text.ends_with("… [输出已截断]");
            if item.meta["aggregate"] == true || item.text.starts_with("diff --git ") {
                review.unified(&item.text);
            } else if let Some(files) = item.meta["changes"].as_array() {
                for file in files {
                    let start = file["start"].as_u64().unwrap_or_default() as usize;
                    let end = file["end"].as_u64().unwrap_or_default() as usize;
                    if let (Some(path), Some(text)) =
                        (file["path"].as_str(), item.text.get(start..end))
                    {
                        review.push(
                            path,
                            file["move_to"].as_str(),
                            file["kind"].as_str().unwrap_or_default(),
                            text,
                        );
                    }
                }
            } else if let Some(body) = item.text.strip_prefix("--- ") {
                for part in body.split("\n--- ") {
                    if let Some((path, patch)) = part.split_once('\n') {
                        review.push(path, None, "update", patch);
                    }
                }
            } else {
                review.push(tr!("file-changes"), None, "update", &item.text);
            }
        }
        review
    }
}

// Git can quote UTF-8 paths as sequences of octal bytes.
fn git_path(path: &str) -> String {
    let mut bytes = path.bytes().peekable();
    let mut decoded = Vec::with_capacity(path.len());
    while let Some(c) = bytes.next() {
        if c == b'\\' {
            match bytes.peek() {
                Some(b'0'..=b'3') => {
                    let mut digits = bytes.clone().take(3);
                    if let (Some(a), Some(b @ b'0'..=b'7'), Some(c @ b'0'..=b'7')) =
                        (digits.next(), digits.next(), digits.next())
                    {
                        decoded.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
                        bytes.nth(2);
                        continue;
                    }
                }
                Some(b'\\' | b'"') => {
                    decoded.push(bytes.next().unwrap());
                    continue;
                }
                _ => {}
            }
        }
        decoded.push(c);
    }
    String::from_utf8(decoded).unwrap_or_else(|_| path.to_owned())
}

fn counts(ui: &mut Ui, plus: usize, minus: usize) {
    let dark = ui.theme().is_dark();
    for (label, ink) in [
        (format!("+{plus}"), if dark { 0x84d9a2 } else { 0x157142 }),
        (format!("−{minus}"), if dark { 0xff9b9b } else { 0xb72734 }),
    ] {
        ui.text(label)
            .type_style(d::LABEL)
            .mono()
            .text_color(Color::hex(ink));
    }
}

pub(super) fn card(
    ui: &mut Ui,
    items: &[&Item],
    expanded: &mut HashSet<String>,
    media: &mut Media,
    summary: bool,
) -> bool {
    let first = items[0];
    let key = format!("review/{}/{}/{}", first.session, first.id, summary);
    let seq = items
        .iter()
        .map(|item| item.updated_seq)
        .collect::<Vec<_>>();
    let review = ui.local((&key, seq), || Rc::new(Review::parse(items)));
    let files = &review.files;
    if files.is_empty() {
        if !first.text.is_empty() {
            super::literal(ui, crate::markdown::Code::Fence("diff", false), &first.text);
        }
        return false;
    }
    let t = ui.theme();
    let mut opening = false;
    let total = files.len();
    let limit = if expanded.contains(&key) { total } else { 3 };
    let multiple = files.iter().any(|f| f.patches.len() > 1);
    ui.column()
        .w_fill()
        .border(1, t.border)
        .rounded(radius::PANEL)
        .px(space::MD)
        .py(space::XS)
        .children(|ui| {
            if summary {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .h(d::NAV_ROW)
                    .children(|ui| {
                        ui.icon(I::FileDiff)
                            .size(d::ICON)
                            .text_color(t.muted_foreground);
                        ui.text(tr!("turn-changes", total = total))
                            .type_style(d::CONTROL)
                            .font_semibold()
                            .w_fill()
                            .truncate();
                        if multiple {
                            ui.text(tr!("total")).type_style(d::CAPTION).muted();
                        }
                        if files.iter().any(|f| !f.patches.is_empty()) {
                            counts(
                                ui,
                                files.iter().map(|f| f.added).sum(),
                                files.iter().map(|f| f.removed).sum(),
                            );
                        }
                        let changes = || {
                            items
                                .iter()
                                .map(|i| i.text.as_str())
                                .collect::<Vec<_>>()
                                .join("\n")
                        };
                        if media.can_delegate
                            && items.iter().any(|i| !i.text.trim().is_empty())
                            && d::Glyph::Bot.button(ui, tr!("delegate-changes"))
                        {
                            media.task_quote = Some(changes());
                        }
                        if icon(ui, I::Copy, tr!("copy-turn-changes")) {
                            ui.copy_text(changes());
                            ui.toast(tr!("changes-copied"));
                        }
                    });
                ui.separator();
            }
            for (index, file) in files.iter().take(limit).enumerate() {
                ui.key(index, |ui| {
                    let id = format!("{key}/{index}/{}", file.path);
                    let mut open = if !summary && total == 1 {
                        !expanded.contains(&id)
                    } else {
                        expanded.contains(&id)
                    };
                    let available = !file.patches.is_empty();
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .h(d::NAV_ROW)
                        .children(|ui| {
                            let action = if file.previous.is_some() {
                                tr!("rename")
                            } else {
                                match file.kind.as_str() {
                                    "add" => tr!("add"),
                                    "delete" => tr!("delete"),
                                    "write" => tr!("write"),
                                    _ => "",
                                }
                            };
                            let name = file.path.rsplit(['/', '\\']).next().unwrap_or_default();
                            let mut label = if !available {
                                tr!("name-no-patch", name = name)
                            } else {
                                name.into()
                            };
                            let limit = ((ui.available_width() - 164.) / d::LABEL.size as f32)
                                .max(5.) as usize;
                            let mut width = 0;
                            if let Some((at, _)) = label.char_indices().find(|(_, c)| {
                                width += if c.is_ascii() { 1 } else { 2 };
                                width > limit * 2
                            }) {
                                label.truncate(at);
                                label.push('…');
                            }
                            let title = if open { tr!("collapse") } else { tr!("expand") };
                            if ui
                                .button(&label)
                                .icon(if !available {
                                    I::FileCode
                                } else if open {
                                    I::ChevronDown
                                } else {
                                    I::ChevronRight
                                })
                                .small()
                                .ghost()
                                .disabled(!available)
                                .aria_label(tr!(
                                    "file-change-label",
                                    title = title,
                                    file = &file.path
                                ))
                                .clicked()
                            {
                                if !expanded.remove(&id) {
                                    expanded.insert(id.clone());
                                }
                                open = !open;
                                opening |= open;
                            }
                            let folder = &file.path[..file.path.len() - name.len()];
                            ui.text(folder.trim_end_matches(['/', '\\']))
                                .w_fill()
                                .truncate()
                                .muted()
                                .type_style(d::CAPTION);
                            if !action.is_empty() {
                                ui.text(action).muted().type_style(d::CAPTION);
                            }
                            if available {
                                counts(ui, file.added, file.removed);
                            } else if file.kind != "delete" {
                                media.file_button(ui, std::path::Path::new(&file.path), None);
                            }
                        });
                    if available {
                        let panel = ui.reveal(("changes", &id), open);
                        opening |= super::steps::details(panel, &id, |ui| {
                            if let Some(old) = &file.previous {
                                ui.text(format!("{old} → {}", file.path))
                                    .type_style(d::CAPTION)
                                    .w_fill()
                                    .muted()
                                    .selectable();
                            }
                            for (n, (kind, change)) in file.patches.iter().enumerate() {
                                ui.key(n, |ui| {
                                    if file.patches.len() > 1 {
                                        ui.text(tr!("edit-number", number = n + 1))
                                            .muted()
                                            .type_style(d::CAPTION);
                                    }
                                    patch::show(ui, &file.path, kind, change, media);
                                });
                            }
                        });
                    }
                });
            }
            let show_toggle = total > 3;
            if show_toggle
                && ui
                    .button(if limit == total {
                        tr!("collapse-file-list").into()
                    } else {
                        tr!("expand-remaining-files", count = total - 3)
                    })
                    .small()
                    .ghost()
                    .clicked()
                && !expanded.remove(&key)
            {
                expanded.insert(key.clone());
            }
            if review.truncated {
                ui.text(tr!("changes-truncated"))
                    // Match the small button's label inset.
                    .when(show_toggle, |text| text.ml(t.spacing * 1.25))
                    .type_style(d::CAPTION)
                    .text_color(t.warning);
            }
        });
    opening
}

#[test]
fn review_prefers_net_diff_and_replays_multiple_edits_without_double_counting() {
    assert_eq!(git_path(r"src/\344\270\255.rs"), "src/中.rs");
    use super::{
        Kind, State,
        steps::{Row, rows},
    };
    use serde_json::json;
    let edit = |n: u64, text: &str| Item {
        id: n.to_string(),
        session: "s".into(),
        turn_id: Some("t".into()),
        created_seq: n,
        updated_seq: n,
        kind: Kind::Diff,
        state: State::Done,
        text: text.into(),
        meta: json!({}),
        blocks: vec![],
    };
    let mut items = vec![
        edit(1, "--- a.rs\n-甲\n+乙\n"),
        edit(2, "--- a.rs\n-乙\n+丙\n"),
    ];
    let mut answer = edit(3, "完成");
    answer.kind = Kind::Assistant;
    items.push(answer);
    let review = |items: &[Item]| {
        let rows = rows(items, None, false);
        let [Row::Steps(_), Row::Message { .. }, Row::Review(diffs)] = rows.as_slice() else {
            panic!("expected one review after the answer")
        };
        Review::parse(diffs)
    };
    let fallback = review(&items);
    assert_eq!(fallback.files.len(), 1);
    assert_eq!(fallback.files[0].patches.len(), 2);

    let mut net = edit(
        4,
        "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-甲\n+丙\n",
    );
    net.meta = json!({"aggregate":true});
    items.push(net);
    assert_eq!(rows(&items, Some("t"), false).len(), 2);
    let final_diff = review(&items);
    let file = &final_diff.files[0];
    assert_eq!(file.path, "a.rs");
    assert_eq!((file.added, file.removed, file.patches.len()), (1, 1, 1));

    items[3].text.clear();
    assert_eq!(rows(&items, None, false).len(), 2);
}
