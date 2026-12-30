use super::*;
use editor::field;
pub(super) fn mode(v: Mode) -> &'static str {
    match v {
        Mode::Read => tr!("work-readonly"),
        Mode::Isolate => tr!("work-tree"),
        Mode::Current => tr!("work-current"),
    }
}
fn select<T: PartialEq + Clone>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: &[(T, String)],
    glyph: Option<cpui::IconSource>,
) {
    let t = ui.theme();
    let name = choices
        .iter()
        .find(|(k, _)| k == value)
        .map_or(tr!("work-choose"), |(_, v)| v.as_str());
    let anchor = ui.stack().w_fill().h(d::ROW).children(|ui| {
        let hit = ui
            .button("")
            .w_fill()
            .outline()
            .aria_label(format!("{label} · {name}"))
            .response();
        ui.row()
            .fill()
            .px(space::MD)
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                if let Some(glyph) = glyph {
                    crate::agent::draw(ui, glyph, t.muted_foreground);
                }
                ui.text(name).type_style(d::LABEL).w_fill().truncate();
                ui.icon(I::ChevronDown)
                    .size(d::STATUS_ICON)
                    .text_color(t.muted_foreground);
            });
        hit
    });
    ui.dropdown_menu(&anchor).children(|ui| {
        for (k, v) in choices {
            if ui.menu_item(v).checked(k == value).clicked() {
                *value = k.clone();
            }
        }
    });
}

pub(super) fn pick<T: PartialEq + Clone>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: &[(T, String)],
) {
    field(ui, label, |ui| select(ui, label, value, choices, None));
}

fn labeled(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.column().w_fill().gap(space::SM).children(|ui| {
        ui.text(label).type_style(d::LABEL).font_medium();
        body(ui);
    });
}

fn input(ui: &mut Ui, label: &str, s: &mut String, placeholder: &str) {
    field(ui, label, |ui| {
        ui.text_input(s)
            .w_fill()
            .aria_label(label)
            .placeholder(placeholder);
    });
}
pub(super) fn prompt(ui: &mut Ui, label: &str, s: &mut String, placeholder: &str) {
    field(ui, label, |ui| {
        ui.textarea(s)
            .w_fill()
            .multiline(3)
            .max_rows(6)
            .aria_label(label)
            .placeholder(placeholder);
    });
}
pub(super) fn owners(m: &Model) -> Vec<(String, String)> {
    m.bots
        .iter()
        .filter(|b| !b.paused)
        .map(|b| (b.id.clone(), b.name.clone()))
        .collect()
}
fn scope(ui: &mut Ui, m: &Model, step: &mut Step, index: usize, custom: &mut Option<usize>) {
    let t = ui.theme();
    let mut fixed = false;
    ui.row().w_fill().gap(space::MD).children(|ui| {
        labeled(ui, tr!("work-owner"), |ui| {
            let glyph = m
                .bots
                .iter()
                .find(|b| b.id == step.bot)
                .map(|b| avatar_icon(b, t.is_dark()));
            let mut choices = owners(m);
            if let Some(b) = m.bots.iter().find(|b| b.id == step.bot && b.paused) {
                choices.push((b.id.clone(), format!("{} · {}", b.name, tr!("paused"))));
            }
            select(ui, tr!("work-owner"), &mut step.bot, &choices, glyph);
        });
        labeled(ui, tr!("project"), |ui| {
            if let Some(bot) = m
                .bots
                .iter()
                .find(|b| b.id == step.bot && !b.folder.is_empty())
            {
                step.folder.clone_from(&bot.folder);
                fixed = true;
                ui.row()
                    .w_fill()
                    .h(d::ROW)
                    .px(space::MD)
                    .items_center()
                    .gap(space::SM)
                    .rounded(d::radius::ROW)
                    .bg_muted()
                    .children(|ui| {
                        ui.icon(I::Folder)
                            .size(d::ICON)
                            .text_color(t.muted_foreground);
                        ui.text(crate::folder(&step.folder))
                            .type_style(d::LABEL)
                            .w_fill()
                            .truncate();
                    });
                return;
            }
            let mut paths = m
                .prefs
                .workspace
                .root_projects()
                .map(|p| {
                    (
                        p.folder.clone(),
                        format!("{} · {}", p.space, crate::folder(&p.folder)),
                    )
                })
                .collect::<Vec<_>>();
            if !m.prefs.folder.is_empty() && !paths.iter().any(|(p, _)| p == &m.prefs.folder) {
                paths.push((m.prefs.folder.clone(), m.prefs.folder.clone()));
            }
            for (p, link) in &m.prefs.workspace.worktrees {
                paths.push((
                    p.clone(),
                    format!("{} · {}", crate::folder(&link.project), link.branch),
                ));
            }
            if !step.folder.is_empty() && !paths.iter().any(|(p, _)| p == &step.folder) {
                paths.push((step.folder.clone(), crate::folder(&step.folder).to_owned()));
            }
            select(
                ui,
                tr!("project"),
                &mut step.folder,
                &paths,
                Some(I::Folder.into()),
            );
        });
    });
    if !fixed && (*custom == Some(index) || step.folder.is_empty()) {
        ui.row()
            .w_fill()
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                ui.text_input(&mut step.folder)
                    .w_fill()
                    .aria_label(tr!("folder"))
                    .placeholder(tr!("bot-absolute-path-hint"));
                if icon(ui, I::Check, tr!("collapse")) {
                    *custom = None;
                } else {
                    *custom = Some(index);
                }
            });
    } else {
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                let path = ui
                    .text(&step.folder)
                    .type_style(d::CAPTION)
                    .muted()
                    .w_fill()
                    .truncate()
                    .response();
                ui.tooltip(&path, &step.folder);
                if fixed {
                    ui.text(tr!("work-project-fixed"))
                        .type_style(d::CAPTION)
                        .muted();
                } else if icon(ui, I::Edit, tr!("work-custom-dir")) {
                    *custom = Some(index);
                }
            });
    }
}
pub(super) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(PartialEq, Eq)]
enum Field {
    Title,
    Trigger,
    Prompt(usize),
    Scope(usize),
    Delivery,
}

#[derive(Default)]
pub(super) struct Issues(Vec<(Field, String)>);
impl Issues {
    fn show(&self, ui: &mut Ui, field: Field, locate: &mut bool) {
        for (_, message) in self.0.iter().filter(|(k, _)| k == &field) {
            let color = ui.theme().danger;
            let row = ui
                .text(message)
                .w_fill()
                .type_style(d::CAPTION)
                .text_color(color)
                .response();
            if *locate {
                ui.scroll_into_view(&row);
                if row.rect().h > 0. {
                    *locate = false;
                }
                ui.request_repaint();
            }
        }
    }
    pub(super) fn any(&self) -> bool {
        !self.0.is_empty()
    }
}
pub(super) fn validate(r: &Rule, m: &Model) -> Issues {
    let mut errors = Vec::new();
    if r.name.trim().is_empty() || r.name.len() > 180 {
        errors.push((Field::Title, tr!("work-title-needed").to_owned()));
    }
    if r.timed() && !r.paused && !matches!(r.next_after(now()), Ok(Some(_))) {
        errors.push((Field::Trigger, tr!("work-future-needed").to_owned()));
    }
    if r.trigger == Trigger::File
        && (r.filter.trim().is_empty()
            || Path::new(&r.filter)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_))))
    {
        errors.push((Field::Trigger, tr!("work-file-needed").to_owned()));
    }
    if r.trigger == Trigger::Finished
        && !m
            .work
            .board
            .rules
            .iter()
            .any(|o| o.id == r.filter && o.id != r.id && o.trigger != Trigger::Finished)
    {
        errors.push((Field::Trigger, tr!("work-from-needed").to_owned()));
    }
    if r.trigger == Trigger::Webhook && !m.work.board.inbound && !r.paused {
        errors.push((Field::Trigger, tr!("work-pause-first").to_owned()));
    }
    for (i, s) in r.steps.iter().enumerate() {
        if s.prompt.trim().is_empty() || s.prompt.len() > 8192 {
            errors.push((Field::Prompt(i), tr!("work-prompt-needed", step = i + 1)));
        }
        if !m
            .bots
            .iter()
            .any(|b| b.id == s.bot && (r.trigger != Trigger::Manual || !b.paused))
        {
            errors.push((Field::Scope(i), tr!("work-owner-needed", step = i + 1)));
        }
        if s.folder.trim().is_empty() || s.folder.len() > 4096 {
            errors.push((Field::Scope(i), tr!("work-folder-needed", step = i + 1)));
        }
    }
    if !r.paused && r.outbound && !m.work.board.outbound {
        errors.push((Field::Delivery, tr!("work-outbound-off").to_owned()));
    }
    Issues(errors)
}

fn zone_picker(ui: &mut Ui, value: &mut String) {
    static ZONES: std::sync::LazyLock<Vec<(String, &'static str)>> =
        std::sync::LazyLock::new(|| time_zones().map(|s| (s.to_owned(), s)).collect());
    ui.combobox(value, &ZONES)
        .w_fill()
        .placeholder(tr!("work-zone"))
        .aria_label(tr!("work-zone"));
}

pub(super) fn reschedule(r: &mut Rule) {
    let date = format_time(now() + 86400000, &r.zone);
    let time = r.schedule.split_whitespace().nth(2).unwrap_or("09:00");
    r.schedule = format!("ONCE {} {time}", &date[..10]);
    r.paused = false;
}

fn calendar(ui: &mut Ui, r: &mut Rule, m: &Model) {
    let mut time = now();
    let mut dates = Vec::new();
    for _ in 0..3 {
        let Ok(Some(at)) = r.next_after(time) else {
            break;
        };
        let date = format_time(at, &r.zone);
        dates.push(date);
        time = at;
    }
    let t = ui.theme();
    if let Some(reason) = list::once_status(m, r) {
        note(ui, I::Clock, reason, t.warning);
        if small(ui, tr!("work-reschedule")) {
            reschedule(r);
            ui.request_repaint();
        }
    } else if dates.is_empty() {
        note(ui, I::Alert, tr!("work-clock-error"), t.danger);
    } else {
        let label = if r.paused || list::blocked_owner(m, r).is_some() {
            tr!("work-possible")
        } else {
            tr!("work-preview")
        };
        let text = format!("{}    {}", label, dates.join("    ·    "));
        note(ui, I::Clock, &text, t.accent);
    }
}

impl Panel {
    pub(super) fn edit(&mut self, ui: &mut Ui, m: &Model) {
        let r = &mut self.draft;
        let issues = if self.check_fields {
            validate(r, m)
        } else {
            Issues::default()
        };
        let t = ui.theme();
        input(ui, tr!("work-title"), &mut r.name, tr!("work-title"));
        issues.show(ui, Field::Title, &mut self.locate_error);
        if self.guessed && r.timed() {
            note(ui, I::Alert, tr!("work-estimate"), t.warning);
        }
        if let Some((_, message)) = list::blocked_owner(m, r) {
            note(ui, I::Pause, &message, t.warning);
        }
        ui.separator();
        ui.column().w_fill().gap(space::MD).children(|ui| {
            let mut triggers = [
                Trigger::Schedule,
                Trigger::Patrol,
                Trigger::Review,
                Trigger::Failure,
                Trigger::Commit,
                Trigger::File,
                Trigger::Reconnect,
                Trigger::Finished,
                Trigger::Webhook,
            ]
            .into_iter()
            .map(|t| (t, trigger(t).to_owned()))
            .collect::<Vec<_>>();
            if r.id.is_empty() {
                triggers.push((Trigger::Manual, trigger(Trigger::Manual).into()));
            }
            let old = r.trigger;
            ui.row().w_fill().gap(space::MD).children(|ui| {
                labeled(ui, tr!("work-trigger"), |ui| {
                    let glyph = list::trigger_icon(r.trigger);
                    select(
                        ui,
                        tr!("work-trigger"),
                        &mut r.trigger,
                        &triggers,
                        Some(glyph.into()),
                    );
                });
                if r.timed() {
                    self.calendar.frequency(ui, r);
                }
            });
            if old != r.trigger {
                r.filter.clear();
                r.changed_only = false;
                if r.trigger == Trigger::Patrol && r.steps[0].prompt.is_empty() {
                    r.steps[0].prompt = tr!("work-inspect").into();
                }
            }
            if r.timed() {
                self.calendar.show(ui, r, m)
            }
            match r.trigger {
                Trigger::Webhook => {
                    if !m.work.board.inbound {
                        note(ui, I::Alert, tr!("work-hook-help"), t.warning);
                    } else if !r.id.is_empty() {
                        ui.row().w_fill().items_center().children(|ui| {
                            let path = format!("/hooks/{}", r.id);
                            ui.text(&path).type_style(d::CODE).w_fill().truncate();
                            if icon(ui, I::Copy, tr!("copy-path")) {
                                ui.copy_text(path);
                                ui.toast(tr!("copied"));
                            }
                        });
                    } else {
                        hint(ui, tr!("work-path-after"));
                    }
                }
                Trigger::Review | Trigger::Failure => {
                    input(ui, tr!("work-match"), &mut r.filter, tr!("work-optional"))
                }
                Trigger::Finished => {
                    let choices = m
                        .work
                        .board
                        .rules
                        .iter()
                        .filter(|o| o.id != r.id && o.trigger != Trigger::Finished)
                        .map(|o| (o.id.clone(), o.name.clone()))
                        .collect::<Vec<_>>();
                    pick(ui, tr!("work-from"), &mut r.filter, &choices);
                }
                Trigger::File => input(ui, tr!("work-path"), &mut r.filter, "src/main.rs"),
                Trigger::Commit => input(ui, tr!("work-path"), &mut r.filter, tr!("work-optional")),
                _ => (),
            }
            if r.trigger == Trigger::Manual {
                r.paused = false;
            } else if r.paused || (r.trigger == Trigger::Webhook && !m.work.board.inbound) {
                ui.checkbox(&mut r.paused, tr!("work-save-paused"));
            }
            issues.show(ui, Field::Trigger, &mut self.locate_error);
        });
        ui.separator();
        let locked = matches!(
            r.trigger,
            Trigger::Review
                | Trigger::Failure
                | Trigger::Webhook
                | Trigger::Patrol
                | Trigger::File
                | Trigger::Reconnect
        );
        let count = r.steps.len();
        let mut remove = false;
        for (index, s) in r.steps.iter_mut().enumerate() {
            ui.key(index, |ui| {
                let (_, row) = ui
                    .column()
                    .w_fill()
                    .gap(space::MD)
                    .children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .gap(space::SM)
                            .children(|ui| {
                                ui.row()
                                    .px(space::SM)
                                    .py(space::XXS)
                                    .rounded(d::radius::SMALL)
                                    .bg(t.accent.alpha(0.1))
                                    .children(|ui| {
                                        ui.text((index + 1).to_string())
                                            .text_color(t.accent)
                                            .type_style(d::CAPTION)
                                            .font_semibold();
                                    });
                                ui.text(tr!("bot-task"))
                                    .type_style(d::CONTROL)
                                    .font_semibold();
                                ui.spacer();
                                if locked {
                                    ui.icon(I::ShieldCheck)
                                        .size(d::STATUS_ICON)
                                        .text_color(t.muted_foreground);
                                    ui.text(tr!("work-readonly")).type_style(d::CAPTION).muted();
                                }
                                if index > 0
                                    && index == count - 1
                                    && d::remove_icon(ui, I::Trash, tr!("remove"))
                                {
                                    remove = true;
                                }
                            });
                        ui.textarea(&mut s.prompt)
                            .w_fill()
                            .aria_label(tr!("bot-task"))
                            .multiline(3)
                            .max_rows(8)
                            .placeholder(tr!("work-task-help"));
                        issues.show(ui, Field::Prompt(index), &mut self.locate_error);
                        ui.column()
                            .w_fill()
                            .gap(space::XS)
                            .children(|ui| scope(ui, m, s, index, &mut self.custom_path));
                        issues.show(ui, Field::Scope(index), &mut self.locate_error);
                        if locked {
                            s.mode = Mode::Read;
                        } else {
                            ui.segmented(&mut s.mode)
                                .aria_label(tr!("work-mode"))
                                .w_fill()
                                .children(|group| {
                                    for (mode, glyph) in [
                                        (Mode::Read, I::Eye),
                                        (Mode::Isolate, I::GitBranch),
                                        (Mode::Current, I::Folder),
                                    ] {
                                        group.item(mode, self::mode(mode)).icon(glyph);
                                    }
                                });
                            match s.mode {
                                Mode::Isolate => hint(ui, tr!("work-tree-help")),
                                Mode::Current => {
                                    note(ui, I::Alert, tr!("work-current-help"), t.warning)
                                }
                                _ => hint(ui, tr!("work-run-mode")),
                            }
                        }
                        if r.trigger == Trigger::Manual && s.mode == Mode::Isolate {
                            ui.checkbox(&mut s.include_edits, tr!("work-include"));
                        } else {
                            s.include_edits = false
                        }
                        if index > 0 {
                            field(ui, tr!("work-after"), |ui| {
                                for start in (0..index).step_by(4) {
                                    ui.row().w_fill().gap(space::MD).children(|ui| {
                                        for j in start..(start + 4).min(index) {
                                            let mut on = s.after.contains(&j);
                                            ui.checkbox(
                                                &mut on,
                                                format!("{} {}", tr!("work-step"), j + 1),
                                            );
                                            if !on {
                                                s.after.retain(|n| *n != j)
                                            } else if !s.after.contains(&j) {
                                                s.after.push(j)
                                            }
                                        }
                                    });
                                }
                                if s.after.is_empty() {
                                    hint(ui, tr!("work-parallel"))
                                }
                            });
                        }
                    });
                if self.scroll_step == Some(index) {
                    ui.scroll_into_view(&row);
                    if row.rect().h > 0. {
                        self.scroll_step = None;
                    }
                    ui.request_repaint();
                }
            });
            if index + 1 < count {
                ui.separator();
            }
        }
        if remove {
            r.steps.pop();
            self.custom_path = None;
        }
        if count < 12
            && ui
                .button(tr!("work-add"))
                .icon(I::Plus)
                .outline()
                .w_fill()
                .clicked()
        {
            let mut s = r.steps.last().cloned().unwrap_or_default();
            s.prompt.clear();
            s.after = vec![count - 1];
            r.steps.push(s);
            self.scroll_step = Some(count);
            ui.request_repaint();
        }
        if r.trigger == Trigger::Patrol {
            r.notify = true;
        }
        if r.trigger != Trigger::Manual || m.work.board.outbound || r.outbound {
            ui.separator();
            if ui
                .button(tr!("work-options"))
                .icon(I::Settings)
                .icon_end(if self.advanced {
                    I::ChevronUp
                } else {
                    I::ChevronDown
                })
                .outline()
                .small()
                .clicked()
            {
                self.advanced = !self.advanced;
            }
            if self.advanced {
                ui.column().w_fill().gap(space::MD).children(|ui| {
                    if r.trigger != Trigger::Manual {
                        field(ui, tr!("work-overlap"), |ui| {
                            ui.segmented(&mut r.queue).w_fill().children(|group| {
                                group.item(false, tr!("work-skip"));
                                group.item(true, tr!("work-enqueue"));
                            });
                        });
                        if r.timed() {
                            ui.checkbox(&mut r.changed_only, tr!("work-precheck"));
                            if r.changed_only {
                                input(ui, tr!("work-path"), &mut r.filter, tr!("work-optional"));
                            }
                        }
                        if r.trigger != Trigger::Patrol {
                            ui.checkbox(&mut r.notify, tr!("work-notify"));
                        }
                    }
                    if m.work.board.outbound || r.outbound {
                        ui.checkbox(&mut r.outbound, tr!("work-send"));
                    }
                });
            }
        }
        issues.show(ui, Field::Delivery, &mut self.locate_error);
    }
    pub(super) fn new_rule(&mut self, ui: &mut Ui, m: &Model) {
        ui.column().w_fill().gap(space::SM).children(|ui| {
            section(ui, I::Edit, tr!("work-input-title"));
            ui.textarea(&mut self.request)
                .w_fill()
                .multiline(4)
                .max_rows(8)
                .aria_label(tr!("work-description"))
                .placeholder(tr!("work-input-hint"));
        });
        if self.old_request.is_some()
            && ui
                .button(tr!("work-undo-example"))
                .small()
                .outline()
                .icon(I::RotateCcw)
                .clicked()
        {
            self.request = self.old_request.take().unwrap();
        }
        scope(ui, m, &mut self.draft.steps[0], 0, &mut self.custom_path);
        ui.separator();
        self.examples(ui, m);
        let step = &self.draft.steps[0];
        if step.folder.trim().is_empty() || !m.bots.iter().any(|b| b.id == step.bot && !b.paused) {
            note(ui, I::Alert, tr!("work-ai-owner"), ui.theme().warning);
        } else {
            hint(ui, tr!("work-ai-hint"));
        }
    }

    pub(super) fn examples(&mut self, ui: &mut Ui, m: &Model) {
        let t = ui.theme();
        ui.column().w_fill().gap(space::XS).children(|ui| {
            ui.text(tr!("work-examples"))
                .type_style(d::LABEL)
                .font_medium()
                .muted();
            for (glyph, text) in [
                (I::CalendarCheck, tr!("work-example-docs")),
                (I::GitCommit, tr!("work-example-git")),
                (I::Alert, tr!("work-example-fail")),
            ] {
                let hit = ui.stack().w_fill().h(40).children(|ui| {
                    let hit = list::row_button(ui, 40, text, "");
                    ui.row()
                        .fill()
                        .px(space::SM)
                        .items_center()
                        .gap(space::MD)
                        .children(|ui| {
                            ui.icon(glyph).size(d::ICON).text_color(t.accent);
                            ui.text(text).w_fill().truncate().type_style(d::LABEL);
                            ui.icon(I::ArrowUpRight)
                                .size(d::STATUS_ICON)
                                .text_color(t.muted_foreground);
                        });
                    hit
                });
                if crate::click(ui, &hit) {
                    if self.tab == Tab::Rules {
                        self.draft = plan::default_rule(m);
                        if let Some(id) = &self.scope_bot
                            && let Some(bot) = m.bots.iter().find(|b| &b.id == id)
                        {
                            self.draft.steps[0].bot.clone_from(id);
                            self.draft.steps[0]
                                .folder
                                .clone_from(if bot.folder.is_empty() {
                                    &m.prefs.folder
                                } else {
                                    &bot.folder
                                });
                        }
                        self.tab = Tab::New;
                    }
                    if !self.request.trim().is_empty()
                        && self.request != text
                        && self.old_request.is_none()
                    {
                        self.old_request = Some(self.request.clone());
                    }
                    self.request = text.into();
                    ui.request_repaint();
                }
            }
        });
    }

    pub(super) fn propose(&mut self, ui: &mut Ui, m: &Model) {
        let empty = self.request.trim().is_empty();
        let manual = ui.button(tr!("work-manual-edit")).outline().clicked();
        let step = &self.draft.steps[0];
        let available =
            !step.folder.trim().is_empty() && m.bots.iter().any(|b| b.id == step.bot && !b.paused);
        ui.spacer();
        if ui
            .button(tr!("work-ai"))
            .icon(I::Sparkle)
            .outline()
            .disabled(empty || !available)
            .clicked()
        {
            let rule = plan::request(m, &self.draft, &self.request);
            self.id.clear();
            self.send(
                Action::Save {
                    revision: m.work.board.revision,
                    rule,
                },
                Tab::Detail,
            );
        }
        if ui
            .button(tr!("work-parse"))
            .primary()
            .icon_end(I::ArrowRight)
            .disabled(empty)
            .clicked()
            || manual
        {
            let step = &self.draft.steps[0];
            let mut rule = plan::default_rule(m);
            rule.steps[0].bot = step.bot.clone();
            rule.steps[0].folder = step.folder.clone();
            if !manual {
                self.guessed = plan::describe(&mut rule, &self.request);
            } else {
                rule.steps[0].prompt = self.request.trim().to_owned();
            }
            self.check_fields = false;
            self.draft = rule;
            self.tab = Tab::Edit;
            self.edit_from = Some(Tab::New);
            self.calendar = Default::default();
        }
    }
}

#[derive(Default)]
pub(super) struct Calendar {
    bound: Option<String>,
    preset: usize,
    time: String,
    date: String,
    monthday: String,
    days: [bool; 7],
}
impl Calendar {
    pub(super) fn bind(&mut self, pattern: &str) {
        *self = Self {
            bound: Some(pattern.to_owned()),
            preset: 6,
            time: "09:00".into(),
            monthday: "1".into(),
            days: [true, false, false, false, false, false, false],
            ..Default::default()
        };
        if let Some((date, time)) = pattern
            .strip_prefix("ONCE ")
            .and_then(|s| s.split_once(' '))
        {
            self.preset = 0;
            self.time = time.into();
            self.date = date.into();
            return;
        }
        let parts = pattern.split_whitespace().collect::<Vec<_>>();
        let [minute, hour, day, "*", week] = parts.as_slice() else {
            return;
        };
        let Ok(mm) = minute.parse::<u8>() else { return };
        let Ok(hh) = hour
            .parse::<u8>()
            .or_else(|e| if *hour == "*" { Ok(9) } else { Err(e) })
        else {
            return;
        };
        if mm > 59 || hh > 23 {
            return;
        }
        self.time = format!("{hh:02}:{mm:02}");
        self.preset = match (*hour, *day, *week) {
            ("*", "*", "*") => 1,
            ("*", _, _) => 6,
            (_, "*", "*") => 2,
            (_, "*", "1-5") => 3,
            (_, "*", list) => {
                let mut days = [false; 7];
                for day in list.split(',') {
                    let Ok(i @ 0..=6) = day.parse::<usize>() else {
                        return;
                    };
                    days[(i + 6) % 7] = true;
                }
                self.days = days;
                4
            }
            (_, num, "*") if num.parse::<u8>().is_ok_and(|n| (1..=31).contains(&n)) => {
                self.monthday = num.into();
                5
            }
            _ => 6,
        };
    }
    fn pattern(&self) -> String {
        if self.preset == 0 {
            return format!("ONCE {} {}", self.date, self.time);
        }
        let Some((hour, min)) = self.time.split_once(':') else {
            return String::new();
        };
        let (Ok(h), Ok(m)) = (hour.parse::<u8>(), min.parse::<u8>()) else {
            return String::new();
        };
        if h > 23 || m > 59 {
            return String::new();
        }
        match self.preset {
            1 => format!("{m} * * * *"),
            2 => format!("{m} {h} * * *"),
            3 => format!("{m} {h} * * 1-5"),
            4 => {
                let list = self
                    .days
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| **d)
                    .map(|(i, _)| ((i + 1) % 7).to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{m} {h} * * {list}")
            }
            5 if self
                .monthday
                .parse::<u8>()
                .is_ok_and(|n| (1..=31).contains(&n)) =>
            {
                format!("{m} {h} {} * *", self.monthday)
            }
            _ => String::new(),
        }
    }
    fn frequency(&mut self, ui: &mut Ui, r: &Rule) {
        if self.bound.as_ref() != Some(&r.schedule) {
            self.bind(&r.schedule)
        }
        let choices = [
            tr!("work-once"),
            tr!("hourly"),
            tr!("work-daily"),
            tr!("work-weekdays"),
            tr!("work-weekly"),
            tr!("work-monthly"),
            tr!("work-custom"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, l)| (i, l.to_owned()))
        .collect::<Vec<_>>();
        let old = self.preset;
        labeled(ui, tr!("work-repeat"), |ui| {
            select(
                ui,
                tr!("work-repeat"),
                &mut self.preset,
                &choices,
                Some(I::Repeat.into()),
            )
        });
        if self.preset == 0 && old != 0 {
            self.date = format_time(now() + 86400000, &r.zone)[..10].into();
        }
    }
    fn show(&mut self, ui: &mut Ui, r: &mut Rule, m: &Model) {
        if self.preset == 6 {
            input(ui, tr!("work-cron"), &mut r.schedule, tr!("work-time-help"));
            hint(ui, tr!("work-time-help"));
            field(ui, tr!("work-zone"), |ui| zone_picker(ui, &mut r.zone));
        } else {
            if self.preset == 0 {
                input(ui, tr!("work-date"), &mut self.date, "YYYY-MM-DD");
            }
            if self.preset == 4 {
                field(ui, tr!("work-days"), |ui| {
                    ui.row().w_fill().gap(space::XXS).children(|ui| {
                        for (day, label) in self.days.iter_mut().zip([
                            tr!("work-mon"),
                            tr!("work-tue"),
                            tr!("work-wed"),
                            tr!("work-thu"),
                            tr!("work-fri"),
                            tr!("work-sat"),
                            tr!("work-sun"),
                        ]) {
                            let b = ui.button(label).small();
                            if (if *day { b.primary() } else { b.outline() }).clicked() {
                                *day = !*day
                            }
                        }
                    });
                });
            }
            if self.preset == 5 {
                input(ui, tr!("work-monthday"), &mut self.monthday, "1–31")
            }
            ui.row().w_fill().gap(space::MD).children(|ui| {
                if self.preset == 1 {
                    let mut minute = self.time.split_once(':').map_or("", |(_, v)| v).to_owned();
                    labeled(ui, tr!("work-minute"), |ui| {
                        ui.text_input(&mut minute)
                            .w_fill()
                            .aria_label(tr!("work-minute"))
                            .placeholder("00–59");
                    });
                    self.time = format!("09:{minute}");
                } else {
                    labeled(ui, tr!("work-time"), |ui| {
                        ui.text_input(&mut self.time)
                            .icon(I::Clock)
                            .w_fill()
                            .aria_label(tr!("work-time"))
                            .placeholder("HH:MM");
                    });
                }
                labeled(ui, tr!("work-zone"), |ui| zone_picker(ui, &mut r.zone));
            });
            r.schedule = self.pattern();
        }
        self.bound = Some(r.schedule.clone());
        calendar(ui, r, m)
    }
}
