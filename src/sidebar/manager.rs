use super::*;

fn reorder<K: std::hash::Hash>(
    ui: &mut Ui,
    count: usize,
    gap: i32,
    key: impl Fn(usize) -> K,
    mut row: impl FnMut(&mut Ui, usize, &cpui::Response),
) -> Option<(usize, usize)> {
    let mut order = (0..count).collect::<Vec<_>>();
    // A quick flick can arrive as press and release with no drag frame in between.
    let input = ui.input();
    let quick = input.released && !input.cancel && !input.touch && !ui.is_dragging();
    let (mut source, mut target) = (None, None);
    let moved = ui
        .reorderable(&mut order, |i| key(*i))
        .w_fill()
        .gap(gap)
        .show(|ui, i, item| {
            if quick {
                if item.released() {
                    source = Some(*i);
                }
                let r = item.rect();
                if let Some((x, y)) = ui.pointer()
                    && r.contains(x, y)
                    && (y - r.y).min(r.y + r.h - y) >= space::XS as f32
                {
                    target = Some(*i);
                }
            }
            row(ui, *i, item);
        });
    moved.or_else(|| source.zip(target).filter(|(from, to)| from != to))
}

// A space may contain imported worktrees and interleaved records from other spaces.
// Sort only the visible roots in the same pin section.
fn project_rows(
    ui: &mut Ui,
    projects: &[Project],
    slots: &[usize],
    pinned: bool,
    colors: bool,
) -> Option<(usize, usize)> {
    let t = ui.theme();
    reorder(
        ui,
        slots.len(),
        space::XXS,
        |i| projects[slots[i]].folder.as_str(),
        |ui, index, item| {
            let project = &projects[slots[index]];
            let highlight = item.hovered() || item.pressed();
            ui.row()
                .w_fill()
                .h(d::ROW)
                .px(space::SM)
                .gap(space::SM)
                .items_center()
                .rounded(radius::ROW)
                .bg(t.foreground.alpha(if highlight { 0.06 } else { 0. }))
                .children(|ui| {
                    grip(ui, slots.len() > 1, highlight);
                    ui.icon(I::Folder).size(d::ICON).text_color(if colors {
                        color(project.color)
                    } else {
                        t.muted_foreground
                    });
                    ui.text(project.name())
                        .type_style(d::LABEL)
                        .truncate()
                        .w_fill();
                    if pinned {
                        ui.icon(I::Pin)
                            .size(d::STATUS_ICON)
                            .text_color(t.muted_foreground);
                    }
                });
        },
    )
    .map(|(from, to)| (slots[from], slots[to]))
}

fn grip(ui: &mut Ui, movable: bool, highlight: bool) {
    let t = ui.theme();
    let ink = if !movable {
        t.muted_foreground.alpha(0.4)
    } else if highlight {
        t.foreground
    } else {
        t.muted_foreground
    };
    ui.icon(I::GripVertical).size(d::ICON).text_color(ink);
}

impl Navigation {
    pub(super) fn space_manager(&mut self, ui: &mut Ui, m: &mut Model) {
        let t = ui.theme();
        let w = &mut m.prefs.workspace;
        let mut groups = HashMap::<&str, [Vec<usize>; 2]>::new();
        for (i, p) in w.projects.iter().enumerate() {
            if !w.worktrees.contains_key(&p.folder) {
                let ordinary = usize::from(!w.pinned_projects.contains(&p.folder));
                groups.entry(&p.space).or_default()[ordinary].push(i);
            }
        }
        let many = w.spaces.len() > 1;
        let mut remove = None;
        let mut rename = None;
        let mut moved = None;
        let height = (ui.window_size().1 as i32 - 3 * d::DETAIL_ROW)
            .clamp(3 * d::NAV_ROW, 10 * (d::NAV_ROW + space::XS));
        let space_move = ui
            .scroll()
            .w_fill()
            .max_h(height)
            .scrollbar(cpui::Scrollbar::Scroll)
            .scrollbar_gutter()
            .children(|ui| {
                reorder(
                    ui,
                    w.spaces.len(),
                    space::XS,
                    |i| w.spaces[i].as_str(),
                    |ui, index, item| {
                        let name = &w.spaces[index];
                        let lists = groups.get(name.as_str());
                        let count = lists.map_or(0, |[pins, rest]| pins.len() + rest.len());
                        let expanded = count > 0 && self.expanded_space.as_ref() == Some(name);
                        let highlight = item.hovered()
                            && ui
                                .pointer()
                                .is_some_and(|(_, y)| y < item.rect().y + d::NAV_ROW as f32);
                        ui.row()
                            .w_fill()
                            .h(d::NAV_ROW)
                            .gap(space::SM)
                            .items_center()
                            .pl(space::SM)
                            .rounded(radius::ROW)
                            .bg(t.foreground.alpha(if highlight { 0.055 } else { 0. }))
                            .children(|ui| {
                                grip(ui, many, highlight);
                                let arrow = if expanded {
                                    I::ChevronDown
                                } else {
                                    I::ChevronRight
                                };
                                ui.icon(if count == 0 { I::Layers } else { arrow })
                                    .size(d::STATUS_ICON)
                                    .text_color(t.muted_foreground);
                                ui.text(name.as_str())
                                    .type_style(d::CONTROL)
                                    .font_medium()
                                    .w_fill()
                                    .truncate();
                                if count == 0
                                    && many
                                    && d::remove_icon(ui, I::Trash, tr!("remove-empty-space"))
                                {
                                    remove = Some(name.clone());
                                }
                                ui.text(tr!("project-count", count = count))
                                    .type_style(d::CAPTION)
                                    .muted();
                                if icon(ui, I::Edit, tr!("rename-space")) {
                                    rename = Some(name.clone());
                                }
                            });
                        if count > 0 && item.clicked() {
                            self.expanded_space = (!expanded).then(|| name.clone());
                            ui.request_repaint();
                        }
                        if expanded && let Some(lists) = lists {
                            ui.column()
                                .w_fill()
                                .pl(space::XXL)
                                .pr(space::XS)
                                .py(space::XS)
                                .gap(space::XS)
                                .children(|ui| {
                                    for (index, slots) in lists.iter().enumerate() {
                                        if slots.is_empty() {
                                            continue;
                                        }
                                        if index == 1 && !lists[0].is_empty() {
                                            ui.separator();
                                        }
                                        if let Some(change) = ui.key(index, |ui| {
                                            project_rows(
                                                ui,
                                                &w.projects,
                                                slots,
                                                index == 0,
                                                m.prefs.settings.colors,
                                            )
                                        }) {
                                            moved = Some(change);
                                        }
                                    }
                                });
                        }
                    },
                )
            });
        if let Some((from, to)) = space_move {
            let name = w.spaces.remove(from);
            w.spaces.insert(to, name);
        }
        if let Some((from, to)) = moved {
            let project = w.projects.remove(from);
            w.projects.insert(to, project);
        }
        if moved.is_some() || space_move.is_some() {
            self.shown_project.clear();
            m.prefs.save();
            ui.request_repaint();
        }
        if let Some(name) = remove {
            m.remove_empty_space(&name);
        }
        ui.separator();
        ui.row().w_fill().justify_end().children(|ui| {
            if ui
                .button(tr!("new-space"))
                .small()
                .outline()
                .icon(I::Plus)
                .clicked()
            {
                rename = Some(String::new());
            }
        });
        if let Some(name) = rename {
            ui.close_dialog("space-manager");
            self.space_dialog(ui, name);
        }
    }
}
