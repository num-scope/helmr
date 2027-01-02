use crate::{Model, Prefs, Status, Summary, group};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub fn all_spaces() -> &'static str {
    tr!("all-spaces")
}

pub enum Scope {
    All,
    Space(String),
}

pub use helmr_protocol::workspace::{Checkout, Project};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    // Keep the original desktop.json keys so existing installations can read and write the same file.
    #[serde(rename = "sets")]
    pub spaces: Vec<String>,
    #[serde(rename = "active_set")]
    pub active_space: String,
    pub all_spaces: bool,
    #[serde(rename = "spaces")]
    pub projects: Vec<Project>,
    pub last: HashMap<String, String>,
    #[serde(rename = "last_space")]
    pub last_project: HashMap<String, String>,
    pub worktrees: HashMap<String, Checkout>,
    pub last_tree: HashMap<String, String>,
    pub hidden: HashSet<String>,
    pub collapsed_bot_groups: HashSet<String>,
    #[serde(rename = "pinned_spaces")]
    pub pinned_projects: HashSet<String>,
    pub pinned: HashSet<String>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Clone, Copy, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Spaces,
    Chats,
    Agents,
    Bots,
}

impl View {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spaces => tr!("spaces"),
            Self::Chats => tr!("personal-chats"),
            Self::Agents => tr!("agent-settings"),
            Self::Bots => tr!("bots"),
        }
    }

    fn from_saved<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Current(View),
            AgentsView(bool),
        }
        Ok(match Saved::deserialize(de)? {
            Saved::Current(view) => view,
            Saved::AgentsView(true) => Self::Agents,
            Saved::AgentsView(false) => Self::Spaces,
        })
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Default, Debug)]
#[serde(rename_all = "snake_case")]
pub enum AgentOrder {
    #[default]
    Status,
    Space,
    Recent,
}

impl AgentOrder {
    fn from_saved<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Current(AgentOrder),
            Recent(bool),
        }
        Ok(match Saved::deserialize(de)? {
            Saved::Current(order) => order,
            Saved::Recent(true) => Self::Recent,
            Saved::Recent(false) => Self::Status,
        })
    }
}

pub struct AgentRow<'a> {
    pub machine: &'a Model,
    pub session: &'a Summary,
    pub level: usize,
    pub space: Option<&'a str>,
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(default)]
pub struct Settings {
    pub language: crate::i18n::Language,
    pub chat: crate::models::ChatDefaults,
    pub proxy: crate::proxy::Settings,
    pub editor: crate::editor::Editor,
    pub zoom: u16,
    pub show_idle: bool,
    pub show_time: bool,
    pub keys: HashMap<usize, String>,
    #[serde(alias = "agents_view", deserialize_with = "View::from_saved")]
    pub view: View,
    #[serde(alias = "recent", deserialize_with = "AgentOrder::from_saved")]
    pub agent_order: AgentOrder,
    pub colors: bool,
    pub command_enter: bool,
    pub steer_followups: bool,
    pub hosts: Vec<String>,
    pub activity_bar: bool,
    pub group_by_host: bool,
    pub accent: usize,
    pub reduce_motion: Option<bool>,
    pub full_width: bool,
    pub ui_font: String,
    pub chat_font: String,
    pub body_size: i32,
    pub notify_blocked: bool,
    pub notify_done: bool,
    pub notify_failed: bool,
    pub attention: bool,
    pub show_bots: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Default::default(),
            chat: Default::default(),
            proxy: Default::default(),
            editor: Default::default(),
            zoom: 100,
            show_idle: true,
            show_time: true,
            keys: HashMap::new(),
            view: View::Spaces,
            agent_order: AgentOrder::Status,
            colors: true,
            command_enter: false,
            steer_followups: false,
            hosts: Vec::new(),
            activity_bar: true,
            group_by_host: true,
            accent: 0,
            reduce_motion: None,
            full_width: false,
            ui_font: String::new(),
            chat_font: String::new(),
            body_size: crate::d::BODY.size,
            notify_blocked: true,
            notify_done: true,
            notify_failed: true,
            attention: true,
            show_bots: true,
        }
    }
}

impl Workspace {
    pub fn scope_name(&self) -> &str {
        if self.all_spaces {
            all_spaces()
        } else {
            &self.active_space
        }
    }

    pub fn includes(&self, project: &Project) -> bool {
        self.all_spaces || project.space == self.active_space
    }

    fn preferred_checkout(&self) -> Option<&str> {
        let project = self
            .last_project
            .get(&self.active_space)
            .and_then(|path| self.get(path))
            .filter(|p| p.space == self.active_space)
            .or_else(|| self.root_projects().find(|p| self.includes(p)))?;
        let root = &project.folder;
        Some(self.last_tree.get(root).unwrap_or(root))
    }

    // Keep the original project records so a Git scan can undo the grouping
    // without losing an imported folder's color, pin or space.
    pub fn root_projects(&self) -> impl Iterator<Item = &Project> {
        self.projects
            .iter()
            .filter(|p| !self.worktrees.contains_key(&p.folder))
    }

    pub fn sync_worktrees(&mut self, source: &str, trees: &[crate::git::Tree]) -> bool {
        let changed = helmr_protocol::workspace::reconcile(
            &self.projects,
            &mut self.worktrees,
            source,
            trees,
        );
        if changed {
            self.last_tree.retain(|root, cwd| {
                self.worktrees
                    .get(cwd)
                    .is_some_and(|link| &link.project == root)
            });
        }
        changed
    }

    pub fn visible_projects(&self) -> Vec<&Project> {
        let mut projects: Vec<_> = self.root_projects().filter(|p| self.includes(p)).collect();
        let pinned = |p: &&Project| !self.pinned_projects.contains(&p.folder);
        if self.all_spaces {
            let order: HashMap<_, _> = self
                .spaces
                .iter()
                .enumerate()
                .map(|(i, s)| (s.as_str(), i))
                .collect();
            projects.sort_by_key(|p| {
                (
                    order.get(p.space.as_str()).copied().unwrap_or(usize::MAX),
                    pinned(p),
                )
            });
        } else {
            projects.sort_by_key(pinned);
        }
        projects
    }

    pub fn empty_label(&self) -> &'static str {
        if self.all_spaces {
            tr!("no-projects-yet")
        } else {
            tr!("no-projects-in-this-space")
        }
    }

    pub fn root<'a>(&'a self, folder: &'a str) -> &'a str {
        self.worktrees
            .get(folder)
            .map_or(folder, |tree| &tree.project)
    }
    pub fn get(&self, folder: &str) -> Option<&Project> {
        let root = self.root(folder);
        self.projects.iter().find(|s| s.folder == root)
    }
    pub fn agent_label(&self, folder: &str) -> String {
        let name = self.name(folder);
        if let Some(tree) = self.worktrees.get(folder) {
            format!("{name} · {}", tree.branch)
        } else {
            name.to_owned()
        }
    }
    pub fn name<'a>(&'a self, folder: &'a str) -> &'a str {
        crate::folder(self.root(folder))
    }
    pub fn ensure(&mut self, folder: &str) -> bool {
        if folder.is_empty()
            || self.get(folder).is_some()
            || self.hidden.contains(self.root(folder))
        {
            return false;
        }
        self.projects.push(Project {
            folder: folder.to_owned(),
            space: self.active_space.clone(),
            color: 1 + self.projects.len() % 6,
        });
        true
    }
    pub fn rename_space(&mut self, old: &str, new: &str) {
        for project in &mut self.projects {
            if project.space == old {
                project.space = new.to_owned();
            }
        }
        if self.active_space == old {
            self.active_space = new.to_owned();
        }
        if let Some(folder) = self.last_project.remove(old) {
            self.last_project.insert(new.to_owned(), folder);
        }
        if let Some(group) = self.spaces.iter_mut().find(|s| *s == old) {
            *group = new.to_owned();
        }
    }
}

impl Prefs {
    pub fn update_project(&mut self, folder: &str, space: &str, color: usize) {
        let w = &mut self.workspace;
        // Imported checkouts have their own records but must follow their parent across spaces.
        let belongs = |path: &str| {
            path == folder || w.worktrees.get(path).is_some_and(|t| t.project == folder)
        };
        for project in &mut w.projects {
            if belongs(&project.folder) {
                space.clone_into(&mut project.space);
            }
            if project.folder == folder {
                project.color = color;
            }
        }
        w.last_project
            .retain(|name, path| name == space || !belongs(path));
        if belongs(&self.folder) {
            space.clone_into(&mut w.active_space);
            w.last_project.insert(space.to_owned(), self.folder.clone());
        }
    }

    // Empty is reserved for the shared chat tab group. Project paths are absolute.
    pub fn tab_group(&self) -> &str {
        if self.in_chat { "" } else { &self.folder }
    }

    pub fn can_compose(&self) -> bool {
        self.in_chat || !self.folder.is_empty()
    }

    // The sidebar can show a different group from the open tabs.
    pub(crate) fn sidebar_chat_group(&self) -> Option<&str> {
        match (self.collapsed, self.settings.view) {
            (false, View::Chats) => Some(""),
            (false, View::Spaces) if self.in_chat => self.workspace.preferred_checkout(),
            _ => self.can_compose().then(|| self.tab_group()),
        }
    }

    pub fn includes_tab(&self, s: &Summary) -> bool {
        if self.in_chat {
            s.chat
        } else {
            !s.chat && s.cwd == self.folder
        }
    }

    pub fn init_workspace(&mut self) {
        if self.workspace.spaces.is_empty() {
            self.workspace.spaces.push(tr!("default-space").into());
        }
        if !self.workspace.spaces.contains(&self.workspace.active_space) {
            self.workspace.active_space = self.workspace.spaces[0].clone();
        }
        if !self.in_chat && self.workspace.projects.is_empty() {
            self.workspace.ensure(&self.folder);
        }
        if !self.in_chat
            && let Some(s) = self.workspace.get(&self.folder)
        {
            self.workspace.active_space = s.space.clone();
            self.workspace
                .last_project
                .insert(self.workspace.active_space.clone(), self.folder.clone());
            self.workspace
                .last
                .insert(self.folder.clone(), self.selected.clone());
        }
        self.settings.body_size = self.settings.body_size.clamp(13, 21);
        self.settings.hosts.retain(|h| helmr_client::valid_host(h));
        self.settings.zoom = self.settings.zoom.clamp(85, 125);
    }
}

impl Model {
    pub fn remember_folder(&mut self, folder: String) {
        self.prefs.in_chat = false;
        self.prefs.folder = folder;
        let w = &mut self.prefs.workspace;
        if let Some(project) = w.get(&self.prefs.folder) {
            let root = project.folder.clone();
            w.active_space = project.space.clone();
            if root == self.prefs.folder {
                w.last_tree.remove(&root);
            } else {
                w.last_tree.insert(root, self.prefs.folder.clone());
            }
            w.last_project
                .insert(w.active_space.clone(), self.prefs.folder.clone());
        }
    }

    pub(crate) fn new_sidebar_chat(&mut self) {
        if self.pending.contains("") {
            return;
        }
        match self.prefs.sidebar_chat_group() {
            None => return,
            Some("") => self.prefs.in_chat = true,
            Some(folder) if self.prefs.in_chat => self.remember_folder(folder.to_owned()),
            Some(_) => {}
        }
        self.new_chat();
    }

    pub fn open_chats(&mut self) {
        if self.pending.contains("") || self.prefs.in_chat {
            return;
        }
        let key = self
            .prefs
            .workspace
            .last
            .get("")
            .filter(|id| id.is_empty() || self.summaries.get(*id).is_some_and(|s| s.chat))
            .cloned()
            .or_else(|| {
                self.summaries
                    .values()
                    .filter(|s| s.chat && s.status != Status::Closed)
                    .max_by_key(|s| s.updated_at)
                    .map(|s| s.id.clone())
            })
            .unwrap_or_default();
        self.prefs.in_chat = true;
        self.select(key);
    }

    pub fn open_project(&mut self, folder: String) {
        let cwd = self
            .prefs
            .workspace
            .last_tree
            .get(&folder)
            .cloned()
            .unwrap_or(folder);
        self.open_checkout(cwd);
    }
    pub fn open_checkout(&mut self, folder: String) {
        if self.pending.contains("") {
            return;
        }
        let key =
            self.prefs
                .workspace
                .last
                .get(&folder)
                .filter(|k| {
                    k.is_empty()
                        || self.summaries.get(*k).is_some_and(|s| {
                            !s.chat && s.cwd == folder && s.status != Status::Closed
                        })
                })
                .cloned()
                .or_else(|| {
                    self.summaries
                        .values()
                        .filter(|s| !s.chat && s.cwd == folder && s.status != Status::Closed)
                        .max_by_key(|s| s.updated_at)
                        .map(|s| s.id.clone())
                })
                .unwrap_or_default();
        self.remember_folder(folder);
        self.select(key);
    }
    pub fn remove_empty_space(&mut self, name: &str) {
        let w = &mut self.prefs.workspace;
        if self.pending.contains("")
            || w.spaces.len() <= 1
            || w.root_projects().any(|p| p.space == name)
        {
            return;
        }
        w.spaces.retain(|space| space != name);
        w.last_project.remove(name);
        if w.active_space == name {
            w.active_space = w.spaces[0].clone();
            if !w.all_spaces {
                let next = w.active_space.clone();
                self.switch_space(Scope::Space(next));
                return;
            }
        }
        self.prefs.save();
    }

    pub fn switch_space(&mut self, scope: Scope) {
        if self.pending.contains("") {
            return;
        }
        let w = &mut self.prefs.workspace;
        // Keep a default space for new projects while browsing all spaces.
        w.all_spaces = matches!(scope, Scope::All);
        if let Scope::Space(name) = scope {
            w.active_space = name;
        } else if !self.prefs.in_chat && w.get(&self.prefs.folder).is_some() {
            self.prefs.save();
            return;
        }
        if let Some(folder) = w.preferred_checkout().map(str::to_owned) {
            self.open_checkout(folder);
        } else {
            self.remember_folder(String::new());
            self.select(String::new());
        }
    }
    pub fn agents<'a>(&'a self, peers: &'a HashMap<String, Model>) -> Vec<AgentRow<'a>> {
        let settings = &self.prefs.settings;
        let mut rows = Vec::new();
        for machine in std::iter::once(self).chain(peers.values().filter(|peer| peer.online)) {
            let p = &machine.prefs;
            let w = &p.workspace;
            for s in machine.summaries.values() {
                if s.status == Status::Closed {
                    continue;
                }
                let level = group(s, p);
                if !settings.show_idle
                    && level == 4
                    && s.id != p.selected
                    && !w.pinned.contains(&s.id)
                {
                    continue;
                }
                let space = if settings.agent_order == AgentOrder::Space {
                    w.get(&s.cwd).map(|project| project.space.as_str())
                } else {
                    None
                };
                rows.push(AgentRow {
                    machine,
                    session: s,
                    level,
                    space,
                });
            }
        }
        rows.sort_by_cached_key(|row| {
            let p = &row.machine.prefs;
            let s = row.session;
            let section = match settings.agent_order {
                AgentOrder::Status => ("", row.level),
                AgentOrder::Recent => ("", 0),
                AgentOrder::Space => {
                    let rank = row
                        .space
                        .and_then(|name| p.workspace.spaces.iter().position(|n| n == name));
                    (p.host.as_str(), rank.unwrap_or(usize::MAX))
                }
            };
            (
                section,
                row.space,
                !p.workspace.pinned.contains(&s.id),
                std::cmp::Reverse(s.updated_at),
                &p.host,
                &s.id,
            )
        });
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_checkout_stays_nested_when_another_project_is_scanned() {
        let mut w = Workspace {
            active_space: "team".into(),
            ..Default::default()
        };
        for folder in ["/repo", "/repo-dev", "/other"] {
            assert!(w.ensure(folder));
        }
        let tree = |folder: &str, primary| crate::git::Tree {
            cwd: folder.into(),
            path: folder.into(),
            primary,
            branch: "main".into(),
            ..Default::default()
        };
        let trees = [tree("/repo", true), tree("/repo-dev", false)];
        assert!(w.sync_worktrees("/repo-dev", &trees));
        assert!(!w.sync_worktrees("/other", &[tree("/other", true)]));
        let restored: Workspace = serde_json::from_slice(&serde_json::to_vec(&w).unwrap()).unwrap();
        assert_eq!(restored.root("/repo-dev"), "/repo");
        assert_eq!(restored.visible_projects().len(), 2);
        assert_eq!(
            restored.worktrees["/repo-dev"].tree.as_ref(),
            Some(&trees[1])
        );
        let mut prefs = Prefs {
            folder: "/repo-dev".into(),
            workspace: restored,
            ..Default::default()
        };
        prefs.update_project("/repo", "work", 4);
        assert_eq!(prefs.workspace.active_space, "work");
        assert_eq!(prefs.workspace.last_project["work"], "/repo-dev");
        let mut restored = prefs.workspace;
        assert_eq!(restored.projects[1].space, "work");
        assert_eq!(restored.projects[2].space, "team");
        assert!(!restored.sync_worktrees("/repo", &trees));
        assert!(restored.sync_worktrees("/repo", &trees[..1]));
        assert_eq!(restored.visible_projects().len(), 2);
        restored.all_spaces = true;
        assert_eq!(restored.visible_projects().len(), 3);
    }

    #[test]
    fn imported_spaces_remember_selection_and_respect_removal() {
        let mut prefs: Prefs = serde_json::from_str(
            r#"{
            "folder":"/work/api",
            "settings":{"agents_view":true,"recent":true,"show_all":false,"layout":"custom","sidebar":420,"secondary_view":"bots"},
                "workspace":{
                "sets":["work","other"],
                "active_set":"work",
                "spaces":[{"folder":"/work/api","name":"API","group":"work","color":4}]
            }
        }"#,
        )
        .unwrap();
        prefs.init_workspace();
        assert_eq!(prefs.settings.view, View::Agents);
        assert!(prefs.settings.activity_bar && prefs.settings.group_by_host);
        prefs.settings.activity_bar = false;
        prefs.settings.group_by_host = false;
        assert!(!prefs.settings.full_width);
        assert!(prefs.settings.ui_font.is_empty());
        assert_eq!(prefs.settings.agent_order, AgentOrder::Recent);
        prefs.settings.full_width = true;
        prefs.settings.ui_font = "Menlo".into();
        prefs.settings.agent_order = AgentOrder::Space;
        prefs.settings.view = View::Bots;
        let w = &mut prefs.workspace;
        assert!(!w.ensure("/work/api"));
        assert!(!w.all_spaces);
        w.all_spaces = true;
        w.rename_space("work", "team");
        assert!(w.ensure("/work/web"));
        w.hidden.insert("/work/old".into());
        let encoded = serde_json::to_vec(&prefs).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        for key in ["layout", "sidebar", "secondary_view", "show_all"] {
            assert!(saved["settings"].get(key).is_none());
        }
        let mut restored: Prefs = serde_json::from_slice(&encoded).unwrap();
        restored.init_workspace();
        assert_eq!(restored.settings.agent_order, AgentOrder::Space);
        let w = &mut restored.workspace;
        assert_eq!(w.scope_name(), all_spaces());
        assert_eq!(w.active_space, "team");
        assert_eq!(w.last_project["team"], "/work/api");
        assert!(w.last["/work/api"].is_empty());
        assert!(w.projects.iter().all(|s| s.space == "team"));
        assert_eq!(w.name("/work/api"), "api");
        assert!(!w.ensure("/work/old"));
        assert_eq!(w.projects.len(), 2);
        assert_eq!(w.visible_projects().len(), 2);
        w.all_spaces = false;
        w.active_space = "other".into();
        assert!(w.visible_projects().is_empty());
        assert_eq!(restored.settings.body_size, 14);
        assert!(restored.settings.full_width);
        assert!(!restored.settings.activity_bar && !restored.settings.group_by_host);
        assert_eq!(restored.settings.ui_font, "Menlo");
        assert_eq!(restored.settings.view, View::Bots);
    }
}
