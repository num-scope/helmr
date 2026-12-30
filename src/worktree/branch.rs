use super::*;

impl Panel {
    pub fn branch_picker(&mut self, ui: &mut Ui, m: &Model) {
        let cwd = &m.prefs.folder;
        if m.prefs.in_chat {
            if cwd.is_empty() && m.prefs.host.is_empty() {
                return;
            }
            let muted = ui.theme().muted_foreground;
            ui.row()
                .w_fill()
                .px(space::MD)
                .gap(space::XS)
                .items_center()
                .children(|ui| {
                    if !cwd.is_empty() {
                        ui.icon(I::Folder).size(d::STATUS_ICON).text_color(muted);
                        let label = ui
                            .text(crate::folder(cwd))
                            .type_style(d::CAPTION)
                            .muted()
                            .truncate()
                            .response();
                        ui.tooltip(&label, cwd);
                    }
                    if !m.prefs.host.is_empty() {
                        ui.text(&m.prefs.host)
                            .type_style(d::CAPTION)
                            .muted()
                            .truncate();
                    }
                });
            return;
        }
        let Some(name) = (!cwd.is_empty()).then(|| m.prefs.workspace.name(cwd)) else {
            return;
        };
        let tree = self
            .checkout(cwd)
            .filter(|t| !t.bare && !t.missing)
            .cloned();
        let remote = !m.prefs.host.is_empty();
        let branch = tree.as_ref().map_or_else(
            || {
                if self.pending.is_some() {
                    tr!("loading").into()
                } else {
                    tr!("no-branch").into()
                }
            },
            Tree::label,
        );
        let muted = ui.theme().muted_foreground;
        let mut open = false;
        let mut switch = None;
        ui.row()
            .w_fill()
            .px(space::MD)
            .gap(space::XXS)
            .items_center()
            .children(|ui| {
                let w = ui.available_width().max(250.);
                for (glyph, title) in [
                    (I::Folder, name),
                    (
                        if remote { I::Server } else { I::Monitor },
                        if remote { tr!("remote") } else { tr!("local") },
                    ),
                ] {
                    ui.row()
                        .items_center()
                        .px(d::COMPOSER_INSET)
                        .gap(space::XS)
                        .max_w(w * 0.40)
                        .children(|ui| {
                            ui.icon(glyph).size(d::STATUS_ICON).text_color(muted);
                            ui.text(title).type_style(d::CAPTION).muted().truncate();
                        });
                }
                let disabled = tree.is_none() || !m.online || self.switching.is_some();
                let limit = ((w * 0.4 - 36.) / 8.).max(6.) as usize;
                let text = if branch.chars().count() > limit {
                    format!("{branch:.limit$}…")
                } else {
                    branch.clone()
                };
                let trigger = d::composer_button(ui, text, I::GitBranch, |btn| {
                    btn.disabled(disabled)
                        .aria_label(tr!("switch-branch", branch = &branch))
                        .response()
                });
                let Some(tree) = tree else { return };
                if trigger.clicked() {
                    self.branch_search.clear();
                    self.branch_open = true;
                    self.start(ui, m, Action::Scan);
                }
                let busy = m.summaries.values().any(|s| {
                    matches!(s.status, Status::Working | Status::Blocked)
                        && Path::new(&s.cwd).starts_with(&tree.path)
                });
                open = ui
                    .popover(&trigger)
                    .side(cpui::Side::Top)
                    .w(d::BRANCH_PICKER_WIDTH)
                    .children(|ui| {
                        let input = ui
                            .text_input(&mut self.branch_search)
                            .icon(I::Search)
                            .clearable()
                            .placeholder(tr!("branch-picker-placeholder"))
                            .w_fill()
                            .response();
                        if trigger.clicked() {
                            ui.focus(&input);
                        }
                        if self.pending.is_some() {
                            d::spinner(ui, d::ICON, tr!("loading-branches"));
                            return;
                        }
                        let Some(repo) = &self.repo else { return };
                        let name = self.branch_search.trim();
                        let query = name.to_lowercase();
                        let mut branches = vec![(branch.as_str(), true, false)];
                        branches.extend(
                            repo.branches
                                .iter()
                                .map(|(b, _)| (b.as_str(), false, false)),
                        );
                        branches.extend(
                            repo.trees
                                .iter()
                                .filter(|t| t.cwd != tree.cwd && !t.branch.is_empty())
                                .map(|t| (t.branch.as_str(), false, true)),
                        );
                        let create =
                            !name.is_empty() && !branches.iter().any(|(v, _, _)| *v == name);
                        if busy {
                            ui.text(tr!("branch-in-use")).type_style(d::CAPTION).muted();
                        }
                        let height = (ui.window_size().1 * 0.5 - 124.)
                            .clamp((d::ROW * 2) as f32, (d::ROW * 7) as f32);
                        let height = (height / d::ROW as f32).floor() * d::ROW as f32;
                        ui.scroll().w_fill().max_h(height).children(|ui| {
                            for (value, current, occupied) in branches {
                                if !value.to_lowercase().contains(&query) {
                                    continue;
                                }
                                let title = if occupied {
                                    tr!("value-in-use", value = value)
                                } else {
                                    value.to_owned()
                                };
                                if ui
                                    .menu_item(&title)
                                    .icon(I::GitBranch)
                                    .checked(current)
                                    .disabled(occupied || busy)
                                    .clicked()
                                {
                                    if !current {
                                        switch = Some(Action::Switch {
                                            tree: tree.clone(),
                                            branch: value.into(),
                                            new: false,
                                        });
                                    }
                                    ui.close_popover();
                                }
                            }
                        });
                        if create
                            && ui
                                .menu_item(tr!("create-and-switch-to-name", name = name))
                                .icon(I::Plus)
                                .disabled(busy)
                                .clicked()
                        {
                            switch = Some(Action::Switch {
                                tree: tree.clone(),
                                branch: name.into(),
                                new: true,
                            });
                            ui.close_popover();
                        }
                    })
                    .is_some();
            });
        self.branch_open = open;
        if let Some(action) = switch {
            self.start(ui, m, action);
            if self.pending.is_some() {
                self.switching = Some(cwd.clone());
            } else {
                ui.toast(&self.error);
            }
        }
    }
}
