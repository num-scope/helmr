mod branch;
use crate::{
    I, Model, Status, compact_path,
    design::{self as d, Typography, radius, space},
    git::{Action, Loaded, Repo, Tree},
    icon,
};
use cpui::Ui;
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub fn tree_label(tree: &Tree) -> String {
    if !tree.branch.is_empty() {
        tree.branch.clone()
    } else if tree.bare {
        tr!("bare-repository").into()
    } else {
        tr!(
            "detached-head",
            commit = tree.head.chars().take(8).collect::<String>()
        )
    }
}

pub const DIALOG: &str = "git-worktrees";

#[derive(Default)]
enum Page {
    #[default]
    List,
    Create {
        new: bool,
        branch: String,
        path: String,
    },
    Remove(Tree),
}

pub enum MenuAction {
    Create,
    Open,
    Remove(Tree),
}

pub fn menu(ui: &mut Ui, tree: Option<&Tree>, child: bool) -> Option<MenuAction> {
    let mut action = None;
    ui.submenu(tr!("worktree")).icon(I::GitFork).children(|ui| {
        if ui.menu_item(tr!("new-worktree")).icon(I::Plus).clicked() {
            action = Some(MenuAction::Create);
        }
        if ui
            .menu_item(tr!("open-worktree"))
            .icon(I::FolderOpen)
            .clicked()
        {
            action = Some(MenuAction::Open);
        }
        if let Some(tree) = tree.filter(|t| !t.bare && !t.missing) {
            let has_commit = tree.head.bytes().any(|c| c != b'0');
            if !tree.branch.is_empty() || has_commit {
                ui.menu_separator();
            }
            if !tree.branch.is_empty()
                && ui
                    .menu_item(tr!("copy-branch-name"))
                    .icon(I::GitBranch)
                    .clicked()
            {
                ui.copy_text(&tree.branch);
                ui.toast(tr!("branch-name-copied"));
            }
            if has_commit
                && ui
                    .menu_item(tr!("copy-commit-id"))
                    .icon(I::GitCommit)
                    .clicked()
            {
                ui.copy_text(&tree.head);
                ui.toast(tr!("commit-id-copied"));
            }
        }
        if let Some(tree) = tree.filter(|t| child && !t.primary) {
            ui.menu_separator();
            if d::delete_menu_item(
                ui,
                tr!("delete-worktree"),
                tree.locked || tree.bare || tree.missing,
            ) {
                action = Some(MenuAction::Remove(tree.clone()));
            }
        }
    });
    action
}

#[derive(Default)]
pub struct Panel {
    project: String,
    source: String,
    page: Page,
    pub(crate) repo: Option<Repo>,
    error: String,
    branch_search: String,
    branch_open: bool,
    switching: Option<String>,
    pending: Option<String>,
    focused: bool,
    checked: Option<Instant>,
}

impl Panel {
    pub fn checkout(&self, cwd: &str) -> Option<&Tree> {
        self.repo.as_ref()?.trees.iter().find(|t| t.cwd == cwd)
    }

    fn start(&mut self, ui: &mut Ui, m: &Model, action: Action) {
        if self.pending.is_some() || self.project.is_empty() || !m.online {
            return;
        }
        let ticket = uuid::Uuid::new_v4().to_string();
        self.checked = Some(Instant::now());
        if m.client.send(helmr_protocol::Command::Git {
            space: self.project.clone(),
            action,
            ticket: ticket.clone(),
            with_branches: ui.is_dialog_open(DIALOG) || self.branch_open,
        }) {
            self.pending = Some(ticket);
            self.error.clear();
        } else {
            self.error = tr!("core-is-busy-refresh-later").into();
        }
    }

    pub fn update(&mut self, ui: &mut Ui, m: &mut Model) {
        m.git_results
            .retain(|ticket, _| self.pending.as_ref() == Some(ticket));
        if !m.online {
            self.pending = None;
            self.switching = None;
            self.checked = None;
            return;
        }
        let project = m.prefs.workspace.root(&m.prefs.folder);
        let focused = ui.window_focused();
        let entered = focused && !self.focused;
        self.focused = focused;
        if project != self.project && !ui.is_dialog_open(DIALOG) {
            *self = Self {
                project: project.into(),
                focused,
                ..Self::default()
            };
            m.available_trees.clear();
            self.start(ui, m, Action::Scan);
            return;
        }
        if let Some(ticket) = &self.pending {
            let Some(result) = m.git_results.remove(ticket) else {
                return;
            };
            self.pending = None;
            let switching = self.switching.take();
            match result {
                Ok(loaded) => {
                    let need_branches =
                        !loaded.with_branches && (ui.is_dialog_open(DIALOG) || self.branch_open);
                    self.apply(ui, m, loaded);
                    if let Some(cwd) = switching {
                        m.catalogs.values_mut().for_each(|c| {
                            c.remove(&cwd);
                        });
                        if let Some(t) = self.checkout(&cwd) {
                            ui.toast(tr!("switched-to-branch", branch = tree_label(t)));
                        }
                    }
                    if need_branches {
                        self.start(ui, m, Action::Scan);
                    }
                }
                Err(err) => {
                    if switching.is_some() {
                        m.error = err;
                        self.start(ui, m, Action::Scan);
                        return;
                    }
                    if matches!(self.page, Page::List) {
                        self.repo = None;
                        m.available_trees.clear();
                    }
                    self.error = err;
                }
            }
        }
        if focused && !ui.is_dialog_open(DIALOG) && !self.project.is_empty() {
            let interval = Duration::from_secs(30);
            if self.checked.is_none()
                || entered
                || self.checked.is_some_and(|t| t.elapsed() >= interval)
            {
                self.start(ui, m, Action::Scan);
            }
            ui.request_repaint_after(interval);
        }
    }

    fn apply(&mut self, ui: &mut Ui, m: &mut Model, loaded: Loaded) {
        self.repo = loaded.repo;
        m.available_trees = self
            .repo
            .iter()
            .flat_map(|r| &r.trees)
            .filter(|t| !t.bare && !t.missing)
            .map(|t| (t.cwd.clone(), tree_label(t)))
            .collect();
        let w = &mut m.prefs.workspace;
        let trees = self
            .repo
            .as_ref()
            .map_or(&[][..], |repo| repo.trees.as_slice());
        let mut changed = w.sync_worktrees(&self.project, trees);
        if let Some(link) = w.worktrees.get(&self.project) {
            self.project.clone_from(&link.project);
            if w.root(&m.prefs.folder) == self.project {
                w.last_tree
                    .insert(self.project.clone(), m.prefs.folder.clone());
            }
        }
        if let Some(path) = loaded.removed {
            w.worktrees.remove(&path);
            w.last_tree.retain(|_, v| *v != path);
            w.last.remove(&path);
            w.last_project.retain(|_, v| *v != path);
            if let Some(tabs) = m.draft_tabs.remove(&path) {
                for tab in tabs.entries {
                    m.options.remove(&tab.id);
                    m.choices.remove(&tab.id);
                    m.home_drafts.remove(&tab.id);
                    m.drafts.remove(&tab.id);
                    m.files.remove(&tab.id);
                }
            }
            self.page = Page::List;
            changed = true;
            if m.prefs.folder == path {
                m.open_checkout(self.project.clone());
            }
            ui.close_dialog(DIALOG);
        }
        if changed {
            m.prefs.save();
        }
        let Some(repo) = &self.repo else { return };
        if let Some(path) = loaded.created {
            self.page = Page::List;
            if let Some(tree) = repo.trees.iter().find(|t| t.path == path && !t.missing) {
                if ui.is_dialog_open(DIALOG) {
                    self.select(ui, m, tree);
                }
            } else {
                self.error = tr!("created-worktree-unavailable").into();
            }
        }
    }

    pub fn select(&self, ui: &mut Ui, m: &mut Model, tree: &Tree) {
        if !m.online || tree.missing || tree.bare || m.pending.contains("") {
            return;
        }
        m.open_checkout(tree.cwd.clone());
        ui.close_dialog(DIALOG);
    }

    pub fn perform(
        &mut self,
        ui: &mut Ui,
        m: &Model,
        project: String,
        source: String,
        action: MenuAction,
    ) {
        if !m.online || m.pending.contains("") {
            ui.toast(tr!("core-unavailable"));
            return;
        }
        if self.project != project {
            *self = Self {
                project,
                ..Self::default()
            };
        }
        self.source = source;
        self.page = match action {
            MenuAction::Open => Page::List,
            MenuAction::Create => Page::Create {
                new: true,
                branch: String::new(),
                path: String::new(),
            },
            MenuAction::Remove(tree) => Page::Remove(tree),
        };
        ui.open_dialog(DIALOG);
        self.start(ui, m, Action::Scan);
    }

    pub fn open(&mut self, ui: &mut Ui, m: &Model) {
        if !m.prefs.folder.is_empty() {
            self.perform(
                ui,
                m,
                m.prefs.workspace.root(&m.prefs.folder).to_owned(),
                m.prefs.folder.clone(),
                MenuAction::Open,
            );
        }
    }

    pub fn dialog(&mut self, ui: &mut Ui, m: &mut Model) {
        let title = match self.page {
            Page::List => tr!("open-worktree"),
            Page::Create { .. } => tr!("new-worktree"),
            Page::Remove(_) => tr!("bot-delete-worktree"),
        };
        let busy = self.pending.is_some();
        let mut task = None;
        let mut next = None;
        let mut selected = None;
        let mut menu_action = None;
        let current = self
            .repo
            .as_ref()
            .and_then(|r| r.trees.iter().find(|t| t.cwd == self.source && !t.missing));
        ui.dialog(DIALOG).title(title).children(|ui| {
            if !self.error.is_empty() {
                let danger = ui.theme().danger;
                ui.text(&self.error)
                    .w_fill()
                    .type_style(d::LABEL)
                    .text_color(danger)
                    .selectable();
            }
            match &mut self.page {
                Page::List => {
                    ui.row()
                        .w_fill()
                        .items_center()
                        .gap(space::SM)
                        .children(|ui| {
                            ui.text(m.prefs.workspace.name(&self.project))
                                .w_fill()
                                .truncate()
                                .muted()
                                .type_style(d::LABEL);
                            if busy {
                                ui.spinner()
                                    .size(d::ICON)
                                    .aria_label(tr!("loading-worktrees"));
                            } else if icon(ui, I::Refresh, tr!("refresh-worktrees")) {
                                task = Some(Action::Scan);
                            }
                            if ui
                                .button(tr!("new-worktree"))
                                .icon(I::Plus)
                                .small()
                                .outline()
                                .disabled(busy || current.is_none() || m.pending.contains(""))
                                .clicked()
                            {
                                next = Some(Page::Create {
                                    new: true,
                                    branch: String::new(),
                                    path: String::new(),
                                });
                            }
                        });
                    if let Some(repo) = &self.repo {
                        ui.column().w_fill().gap(space::XXS).children(|ui| {
                            for tree in &repo.trees {
                                let active = tree.cwd == m.prefs.folder;
                                ui.key(&tree.path, |ui| {
                                    let (open, action) = tree_row(
                                        ui,
                                        tree,
                                        active,
                                        busy || m.pending.contains(""),
                                        &m.prefs,
                                        tree.cwd == self.project,
                                    );
                                    if open {
                                        selected = Some(tree.clone());
                                    }
                                    if let Some(action) = action {
                                        menu_action = Some((tree.cwd.clone(), action));
                                    }
                                });
                            }
                        });
                    } else if !busy && self.error.is_empty() {
                        ui.text(tr!("not-git-repository")).muted();
                    }
                }
                Page::Create { new, branch, path } => {
                    let (Some(repo), Some(current)) = (&self.repo, current) else {
                        if busy {
                            ui.spinner()
                                .size(d::ICON)
                                .aria_label(tr!("loading-worktrees"));
                        } else if self.error.is_empty() {
                            ui.text(tr!("worktrees-empty")).muted();
                        }
                        return;
                    };
                    if ui.segmented(new).small().children(|s| {
                        s.item(true, tr!("new-branch"));
                        s.item(false, tr!("existing-branch"));
                    }) {
                        branch.clear();
                        path.clear();
                    }
                    let unborn = *new && current.head.chars().all(|c| c == '0');
                    if *new {
                        ui.text_input(branch)
                            .w_fill()
                            .placeholder(tr!("branch-placeholder"))
                            .aria_label(tr!("new-branch-name"))
                            .autofocus();
                        let hint = if unborn {
                            tr!("branch-needs-commit").into()
                        } else {
                            tr!("worktree-base-hint", branch = tree_label(current))
                        };
                        ui.text(hint).w_fill().type_style(d::LABEL).muted();
                    } else if repo.branches.is_empty() {
                        ui.text(tr!("no-unused-branches")).w_fill().muted();
                    } else {
                        ui.combobox(branch, &repo.branches)
                            .placeholder(tr!("choose-unused-branch"))
                            .aria_label(tr!("existing-branch"))
                            .w_fill();
                    }
                    let branch = branch.trim();
                    let suggested = destination(repo, branch);
                    ui.column().w_fill().gap(space::XS).children(|ui| {
                        ui.text(tr!("worktree-folder")).type_style(d::LABEL);
                        ui.text_input(path)
                            .w_fill()
                            .placeholder(&suggested)
                            .aria_label(tr!("worktree-folder"))
                            .clearable();
                    });
                    let path = if path.trim().is_empty() {
                        &suggested
                    } else {
                        path.trim()
                    };
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .gap(space::SM)
                        .children(|ui| {
                            if ui.button(tr!("back")).ghost().disabled(busy).clicked() {
                                next = Some(Page::List);
                            }
                            if ui
                                .button(if busy {
                                    tr!("creating")
                                } else {
                                    tr!("create-and-open")
                                })
                                .primary()
                                .disabled(
                                    busy || unborn || branch.is_empty() || m.pending.contains(""),
                                )
                                .clicked()
                            {
                                task = Some(Action::Create {
                                    branch: branch.into(),
                                    new: *new,
                                    path: path.into(),
                                    from: current.head.clone(),
                                });
                            }
                        });
                }
                Page::Remove(tree) => {
                    ui.text(crate::folder(&tree.path))
                        .type_style(d::CONTROL)
                        .font_medium()
                        .w_fill();
                    ui.text(&tree.path)
                        .w_fill()
                        .selectable()
                        .muted()
                        .type_style(d::LABEL);
                    let reason = removal_block(m, tree);
                    ui.text(reason.unwrap_or(tr!("remove-worktree-description")))
                        .w_fill()
                        .type_style(d::LABEL);
                    ui.row()
                        .w_fill()
                        .justify_end()
                        .gap(space::SM)
                        .children(|ui| {
                            if ui.button(tr!("cancel")).ghost().disabled(busy).clicked() {
                                ui.close_dialog(DIALOG);
                            }
                            if d::confirm_removal(
                                ui,
                                tr!("delete-worktree"),
                                busy || reason.is_some(),
                            ) {
                                task = Some(Action::Remove(tree.clone()));
                            }
                        });
                }
            }
        });
        if let Some((cwd, action)) = menu_action {
            self.perform(ui, m, self.project.clone(), cwd, action);
        } else if let Some(next) = next {
            self.page = next;
            self.error.clear();
            ui.request_repaint();
        } else if let Some(task) = task {
            self.start(ui, m, task);
        } else if let Some(tree) = selected {
            self.select(ui, m, &tree);
        }
    }
}

fn tree_row(
    ui: &mut Ui,
    tree: &Tree,
    active: bool,
    busy: bool,
    prefs: &crate::Prefs,
    root: bool,
) -> (bool, Option<MenuAction>) {
    let mut t = ui.theme();
    t.control_height = d::DETAIL_ROW as f32;
    let disabled = tree.bare || tree.missing || busy;
    let name = crate::folder(&tree.path);
    let mut action = None;
    let mut options = |ui: &mut Ui| {
        if let Some(item) = menu(ui, Some(tree), !root) {
            action = Some(item);
        }
        ui.menu_separator();
        crate::actions::project_menu(ui, &tree.cwd, prefs);
    };
    let open = ui
        .row()
        .w_fill()
        .items_center()
        .gap(space::XS)
        .children(|ui| {
            let clicked = ui
                .stack()
                .w_fill()
                .h(d::DETAIL_ROW)
                .rounded(radius::ROW)
                .bg(t.accent.alpha(if active { 0.09 } else { 0. }))
                .children(|ui| {
                    let open = ui.with_theme(t, |ui| {
                        ui.button("")
                            .ghost()
                            .w_fill()
                            .aria_label(name)
                            .disabled(disabled)
                            .response()
                    });
                    ui.context_menu(&open).children(&mut options);
                    ui.row()
                        .fill()
                        .px(space::MD)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            ui.icon(if tree.locked { I::Lock } else { I::GitFork })
                                .size(d::ICON)
                                .text_color(if active { t.accent } else { t.muted_foreground });
                            ui.column().w_fill().gap(space::XS).children(|ui| {
                                ui.text(name)
                                    .w_fill()
                                    .truncate()
                                    .type_style(d::LABEL)
                                    .font_medium();
                                ui.text(format!(
                                    "{} · {}",
                                    tree_label(tree),
                                    compact_path(&tree.cwd)
                                ))
                                .w_fill()
                                .truncate()
                                .type_style(d::CAPTION)
                                .muted();
                            });
                            let note = if tree.missing {
                                tr!("folder-unavailable")
                            } else if tree.locked {
                                tr!("locked")
                            } else if tree.primary {
                                tr!("main-worktree")
                            } else {
                                ""
                            };
                            if !note.is_empty() {
                                ui.text(note).type_style(d::CAPTION).muted();
                            }
                            if active {
                                ui.icon(I::Check).size(d::ICON).text_color(t.accent);
                            }
                        });
                    open.clicked()
                });
            let more = ui
                .button(tr!("worktree-actions"))
                .icon(I::More)
                .icon_only()
                .small()
                .ghost()
                .tooltip(tr!("worktree-actions"))
                .disabled(disabled)
                .response();
            ui.dropdown_menu(&more).children(options);
            clicked
        });
    (open, action)
}

fn destination(repo: &Repo, branch: &str) -> String {
    let main = Path::new(&repo.trees[0].path);
    let name = main.file_name().unwrap_or_default().to_string_lossy();
    let suffix = if branch.is_empty() {
        tr!("branch-name").into()
    } else {
        branch.replace('/', "-")
    };
    main.with_file_name(format!("{name}-{suffix}"))
        .to_string_lossy()
        .into_owned()
}

fn removal_block(m: &Model, tree: &Tree) -> Option<&'static str> {
    let inside = |dir: &str| Path::new(dir).starts_with(&tree.path);
    if m.prefs.workspace.projects.iter().any(|s| inside(&s.folder)) {
        Some(tr!("remove-project-first"))
    } else if !m.online || m.listings_pending != 0 || m.pending.contains("") {
        Some(tr!("agent-status-unavailable"))
    } else if m
        .summaries
        .values()
        .any(|s| inside(&s.cwd) && s.status != Status::Closed)
    {
        Some(tr!("worktree-active-chats"))
    } else if m
        .bots
        .iter()
        .any(|bot| !bot.paused && !bot.folder.is_empty() && inside(&bot.folder))
    {
        Some(tr!("worktree-linked-bot"))
    } else if m
        .draft_tabs
        .iter()
        .any(|(dir, tabs)| inside(dir) && tabs.entries.iter().any(|t| m.has_content(&t.id)))
        || m.summaries
            .values()
            .any(|s| inside(&s.cwd) && m.has_content(&s.id))
    {
        Some(tr!("worktree-drafts"))
    } else {
        None
    }
}
