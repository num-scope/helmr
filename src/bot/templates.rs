//! Local templates create an editable draft and never start a job.
use super::*;

#[derive(Default)]
pub(super) struct Gallery {
    search: ResultSearch,
    group: usize,
}

impl Gallery {
    pub(super) fn show(&mut self, ui: &mut Ui, m: &Model) -> Option<Intent> {
        let catalog: &[(&str, &[(&str, &str)])] = &[
            (
                tr!("development"),
                &[
                    (tr!("code-review"), tr!("code-review-description")),
                    (tr!("debugging"), tr!("debugging-description")),
                    (tr!("refactoring"), tr!("refactoring-description")),
                    (
                        tr!("architecture-tour"),
                        tr!("architecture-tour-description"),
                    ),
                    (tr!("api-review"), tr!("api-review-description")),
                    (
                        tr!("performance-analysis"),
                        tr!("performance-analysis-description"),
                    ),
                ],
            ),
            (
                tr!("quality-and-delivery"),
                &[
                    (tr!("test-design"), tr!("test-design-description")),
                    (
                        tr!("build-diagnostics"),
                        tr!("build-diagnostics-description"),
                    ),
                    (tr!("regression-check"), tr!("regression-check-description")),
                    (tr!("dependencies"), tr!("dependencies-description")),
                    (
                        tr!("release-checklist"),
                        tr!("release-checklist-description"),
                    ),
                    (tr!("release-notes"), tr!("release-notes-description")),
                ],
            ),
            (
                tr!("collaboration"),
                &[
                    (tr!("project-brief"), tr!("project-brief-description")),
                    (tr!("daily-plan"), tr!("daily-plan-description")),
                    (tr!("requirements"), tr!("requirements-description")),
                    (tr!("issue-triage"), tr!("issue-triage-description")),
                    (tr!("task-breakdown"), tr!("task-breakdown-description")),
                    (tr!("handoff-notes"), tr!("handoff-notes-description")),
                ],
            ),
            (
                tr!("docs-and-ux"),
                &[
                    (tr!("docs-review"), tr!("docs-review-description")),
                    (tr!("getting-started"), tr!("getting-started-description")),
                    (tr!("interface-review"), tr!("interface-review-description")),
                    (tr!("accessibility"), tr!("accessibility-description")),
                    (tr!("translation"), tr!("translation-description")),
                    (tr!("decision-record"), tr!("decision-record-description")),
                ],
            ),
        ];

        let mut action = None;
        let t = ui.theme();
        ui.row()
            .w_fill()
            .items_center()
            .gap(space::SM)
            .children(|ui| {
                self.search.input(
                    ui,
                    tr!("search-bot-templates"),
                    tr!("search-template-purpose"),
                );
                let label = if self.group == 0 {
                    tr!("all-categories")
                } else {
                    catalog[self.group - 1].0
                };
                let trigger = ui
                    .button(label)
                    .icon_end(I::ChevronDown)
                    .outline()
                    .response();
                ui.dropdown_menu(&trigger).children(|ui| {
                    for (i, label) in std::iter::once(tr!("all-categories"))
                        .chain(catalog.iter().map(|v| v.0))
                        .enumerate()
                    {
                        let item = ui.menu_item(label);
                        let item = if self.group == i {
                            item.icon(I::Check)
                        } else {
                            item
                        };
                        if item.clicked() {
                            self.group = i;
                            self.search.cursor = None;
                        }
                    }
                });
                if ui
                    .button(tr!("start-from-scratch"))
                    .ghost()
                    .icon(I::Plus)
                    .small()
                    .clicked()
                {
                    action = Some(Intent::Edit(Preset::default()));
                }
            });
        let height = list_height(ui);
        let terms = self.search.query.trim().to_lowercase();
        ui.key((self.group, &terms), |ui| {
            ui.scroll()
                .w_fill()
                .max_h(height)
                .scrollbar_gutter()
                .children(|ui| {
                    let mut any = false;
                    for (i, &(group, templates)) in catalog.iter().enumerate() {
                        if self.group > 0 && self.group != i + 1 {
                            continue;
                        }
                        let mut first = true;
                        for &(name, purpose) in templates {
                            let content = format!("{group} {name} {purpose}").to_lowercase();
                            if !terms.split_whitespace().all(|term| content.contains(term)) {
                                continue;
                            }
                            if first && self.group == 0 {
                                ui.text(group).type_style(d::CAPTION).muted();
                            }
                            first = false;
                            any = true;
                            let active = self.search.next();
                            let (_, row) = ui
                                .row()
                                .w_fill()
                                .gap(space::MD)
                                .items_center()
                                .p(space::SM)
                                .rounded(d::radius::ROW)
                                .bg(t.accent.alpha(if active { 0.10 } else { 0. }))
                                .hover(|s| s.bg(t.accent.alpha(0.08)))
                                .children_with_response(|ui| {
                                    ui.icon([I::Code, I::Checklist, I::Users, I::FileText][i])
                                        .size(d::ICON)
                                        .text_color(t.muted_foreground);
                                    ui.column().w_fill().gap(space::XXS).children(|ui| {
                                        ui.text(name).type_style(d::CONTROL).font_medium();
                                        ui.text(purpose).w_fill().type_style(d::CAPTION).muted();
                                    });
                                    ui.icon(I::ChevronRight)
                                        .size(d::STATUS_ICON)
                                        .text_color(t.muted_foreground);
                                });
                            if self.search.picked(ui, &row, active) {
                                action = Some(Intent::Edit(Preset {
                                    name: name.into(),
                                    instructions: purpose.into(),
                                    ..Preset::default()
                                }));
                            }
                        }
                    }
                    if !any {
                        ui.text(tr!("no-matching-templates"))
                            .muted()
                            .type_style(d::LABEL);
                    }
                    if terms.is_empty() && self.group == 0 && !m.prefs.bots.is_empty() {
                        ui.text(tr!("import-old-presets"))
                            .type_style(d::CAPTION)
                            .muted();
                        for old in &m.prefs.bots {
                            if ui.button(&old.name).outline().w_fill().clicked() {
                                action = Some(Intent::Edit(Preset {
                                    id: String::new(),
                                    revision: 0,
                                    ..old.clone()
                                }));
                            }
                        }
                    }
                })
        });
        action
    }
}
