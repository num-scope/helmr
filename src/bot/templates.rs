//! Local templates create an editable draft and never start a job.
use super::*;

struct Template {
    name: &'static str,
    group: &'static str,
    avatar: &'static str,
    summary: &'static str,
    keywords: &'static str,
    instructions: [&'static str; 4],
    example: &'static str,
    weekly_task: Option<&'static str>,
}

impl Template {
    fn draft(&self) -> Preset {
        Preset {
            name: self.name.into(),
            group: self.group.into(),
            avatar: self.avatar.into(),
            instructions: self.instructions.join("\n\n"),
            task: self.weekly_task.unwrap_or_default().into(),
            ..Preset::default()
        }
    }

    fn matches(&self, terms: &str) -> bool {
        if terms.is_empty() {
            return true;
        }
        let content = [self.group, self.name, self.summary, self.keywords]
            .join(" ")
            .to_lowercase();
        terms.split_whitespace().all(|term| content.contains(term))
    }

    fn portrait(&self, ui: &mut Ui, size: i32) {
        if let Some(portrait) = crew::find(self.avatar) {
            portrait.draw(ui, size);
        }
    }
}

// Each template's translated fields share a prefix. Resolve them in the current UI language.
macro_rules! template {
    ($id:literal, $group:expr, $avatar:literal, $task:expr) => {
        Template {
            name: tr!($id),
            group: $group,
            avatar: concat!("helmr:", $avatar),
            summary: tr!(concat!($id, "-summary")),
            keywords: tr!(concat!($id, "-keywords")),
            instructions: [
                tr!(concat!($id, "-scope")),
                tr!(concat!($id, "-method")),
                tr!(concat!($id, "-output")),
                tr!(concat!($id, "-limits")),
            ],
            example: tr!(concat!($id, "-example")),
            weekly_task: $task,
        }
    };
}

fn catalog() -> [Template; 8] {
    let development = tr!("template-group-development");
    let testing = tr!("template-group-testing");
    let delivery = tr!("template-group-delivery");
    [
        template!("template-review", development, "owl", None),
        template!("template-debug", development, "fox", None),
        template!("template-perf", development, "racer", None),
        template!("template-regression", testing, "frog", None),
        template!("template-ux", testing, "bunny", None),
        template!(
            "template-docs",
            delivery,
            "bee",
            Some(tr!("template-docs-task"))
        ),
        template!("template-release", delivery, "pilot", None),
        template!(
            "template-brief",
            delivery,
            "nova",
            Some(tr!("template-brief-task"))
        ),
    ]
}

pub(crate) fn welcome(ui: &mut Ui, m: &mut Model) {
    let templates = catalog();
    ui.column()
        .fill()
        .items_center()
        .justify_center()
        .p(space::XL)
        .children(|ui| {
            panel_scroll(ui)
                .w_fill()
                .h_fill()
                .max_w(620)
                .children(|ui| {
                    ui.column().w_fill().gap(space::LG).children(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .gap(space::SM)
                            .children(|ui| {
                                ui.text(tr!("work-first-bot"))
                                    .w_fill()
                                    .type_style(d::TITLE)
                                    .font_semibold();
                                if ui.button(tr!("work-to-chat")).small().outline().clicked() {
                                    m.work.welcome_closed = true;
                                }
                            });
                        ui.text(tr!("work-first-help"))
                            .w_fill()
                            .type_style(d::BODY)
                            .muted();
                        for (index, example) in [
                            (0, tr!("work-output-review")),
                            (5, tr!("work-output-docs")),
                            (7, tr!("work-output-brief")),
                        ] {
                            let template = &templates[index];
                            ui.column()
                                .w_fill()
                                .bordered()
                                .p(space::LG)
                                .rounded(d::radius::PANEL)
                                .gap(space::SM)
                                .children(|ui| {
                                    ui.row().w_fill().items_center().gap(space::MD).children(
                                        |ui| {
                                            template.portrait(ui, d::ROW);
                                            ui.text(template.name)
                                                .w_fill()
                                                .type_style(d::CONTROL)
                                                .font_semibold();
                                            if ui
                                                .button(tr!("work-view-template"))
                                                .icon_end(I::ChevronRight)
                                                .outline()
                                                .small()
                                                .clicked()
                                            {
                                                m.bot_pick = Some(Intent::Template(index));
                                            }
                                        },
                                    );
                                    ui.text(template.summary)
                                        .w_fill()
                                        .type_style(d::LABEL)
                                        .muted();
                                    ui.text(example).w_fill().type_style(d::LABEL);
                                });
                        }
                        ui.row().w_fill().gap(space::SM).children(|ui| {
                            if ui
                                .button(tr!("all-templates"))
                                .outline()
                                .icon(I::Layers)
                                .clicked()
                            {
                                m.bot_pick = Some(Intent::Templates);
                            }
                            if ui
                                .button(tr!("work-blank"))
                                .icon(I::Plus)
                                .primary()
                                .clicked()
                            {
                                m.bot_pick = Some(Intent::Edit(Preset::default()));
                            }
                        });
                    });
                });
        });
}

fn height(ui: &Ui) -> i32 {
    (ui.window_size().1 as i32 - 4 * d::DETAIL_ROW).clamp(3 * d::DETAIL_ROW, 10 * d::DETAIL_ROW)
}

pub(super) fn gallery(ui: &mut Ui, m: &Model, search: &mut ResultSearch) -> Option<Intent> {
    let mut action = None;
    let t = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            search.input(
                ui,
                tr!("search-bot-templates"),
                tr!("search-template-purpose"),
            );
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

    let terms = search.query.trim().to_lowercase();
    let height = height(ui);
    ui.key(&terms, |ui| {
        panel_scroll(ui).max_h(height).children(|ui| {
            let mut group = None;
            for (i, template) in catalog().iter().enumerate() {
                if !template.matches(&terms) {
                    continue;
                }
                if group != Some(template.group) {
                    if group.is_some() {
                        ui.column().h(space::SM).children(|_| {});
                    }
                    group = Some(template.group);
                    ui.text(template.group).type_style(d::LABEL).muted();
                }
                let active = search.next();
                let focus = crate::motion::state(ui, ("template", i), active);
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .gap(space::MD)
                    .items_center()
                    .p(space::SM)
                    .rounded(d::radius::ROW)
                    .bg(t.accent.alpha(0.10 * focus))
                    .hover(|s| s.bg(t.accent.alpha(0.08)))
                    .children_with_response(|ui| {
                        template.portrait(ui, 30);
                        ui.column().w_fill().gap(space::XXS).children(|ui| {
                            ui.text(template.name).type_style(d::CONTROL).font_medium();
                            ui.text(template.summary)
                                .w_fill()
                                .type_style(d::CAPTION)
                                .muted();
                        });
                        if template.weekly_task.is_some() {
                            ui.row().items_center().gap(space::XS).children(|ui| {
                                ui.icon(I::Clock)
                                    .size(d::LABEL.size)
                                    .text_color(t.muted_foreground);
                                ui.text(tr!("template-weekly"))
                                    .type_style(d::CAPTION)
                                    .muted();
                            });
                        }
                        ui.icon(I::ChevronRight)
                            .size(d::STATUS_ICON)
                            .text_color(t.muted_foreground);
                    });
                if search.picked(ui, &row, active) {
                    action = Some(Intent::Template(i));
                }
            }
            if group.is_none() {
                ui.text(tr!("no-matching-templates"))
                    .muted()
                    .type_style(d::LABEL);
            }
            if terms.is_empty() && !m.prefs.bots.is_empty() {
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

pub(super) fn detail(ui: &mut Ui, index: usize) -> (bool, Option<Intent>) {
    let template = &catalog()[index];
    let t = ui.theme();
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::MD)
        .children(|ui| {
            template.portrait(ui, 40);
            ui.column().w_fill().gap(space::XXS).children(|ui| {
                ui.text(template.name).type_style(d::SECTION).font_bold();
                ui.text(template.summary)
                    .type_style(d::LABEL)
                    .muted()
                    .w_fill();
            });
        });
    let height = height(ui) - 2 * space::XXL;
    panel_scroll(ui).max_h(height).children(|ui| {
        ui.column().w_fill().gap(space::LG).children(|ui| {
            let headings = [
                tr!("template-scope"),
                tr!("template-method"),
                tr!("template-output"),
                tr!("template-limits"),
            ];
            for (title, body) in headings.into_iter().zip(template.instructions) {
                ui.column().w_fill().gap(space::XS).children(|ui| {
                    ui.text(title).type_style(d::LABEL).font_bold();
                    ui.text(body).type_style(d::BODY).w_fill().selectable();
                });
            }
            ui.column()
                .w_fill()
                .p(space::MD)
                .rounded(d::radius::ROW)
                .bg(t.muted)
                .gap(space::XS)
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(tr!("template-example"))
                            .w_fill()
                            .type_style(d::CAPTION)
                            .muted();
                        if ui
                            .button(tr!("work-copy-example"))
                            .small()
                            .outline()
                            .icon(I::Copy)
                            .clicked()
                        {
                            ui.copy_text(template.example);
                            ui.toast(tr!("copied"));
                        }
                    });
                    ui.text(template.example)
                        .w_fill()
                        .type_style(d::CONTROL)
                        .selectable();
                });
        });
    });
    ui.row()
        .w_fill()
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            let back = ui
                .button(tr!("all-templates"))
                .icon(I::ChevronLeft)
                .ghost()
                .clicked();
            if template.weekly_task.is_some() {
                ui.text(tr!("template-weekly-hint"))
                    .type_style(d::CAPTION)
                    .muted()
                    .w_fill();
            } else {
                ui.spacer();
            }
            let use_template = ui.button(tr!("use-template")).primary().clicked();
            (back, use_template.then(|| Intent::Edit(template.draft())))
        })
}

#[test]
fn templates_create_manual_drafts_with_the_previewed_instructions() {
    let templates = catalog();
    assert_eq!(
        templates.iter().filter(|t| t.matches("api review")).count(),
        1
    );
    let mut tasks = 0;
    for template in templates {
        let draft = template.draft();
        assert!(crew::find(&draft.avatar).is_some());
        assert!(draft.instructions.split("\n\n").eq(template.instructions));
        assert!(!draft.instructions.contains(template.example));
        assert!(draft.id.is_empty() && draft.folder.is_empty());
        assert_eq!(draft.every_minutes, 0);
        tasks += usize::from(!draft.task.is_empty());
    }
    assert_eq!(tasks, 2);
}
