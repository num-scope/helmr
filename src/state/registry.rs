//! The desktop keeps an offline cache and device-specific navigation. Only a
//! revision-zero daemon can be seeded from pre-sync desktop preferences.
use super::*;
use helmr_protocol::workspace::{Registry, Workspace};

#[derive(Default)]
pub(super) struct Sync {
    committed: Option<Registry>,
    saving: bool,
    ready: bool,
}

impl Prefs {
    fn matches(&self, snapshot: &Registry) -> bool {
        let w = &self.workspace;
        let data = &snapshot.workspace;
        w.spaces == data.spaces
            && w.projects == data.projects
            && w.hidden == data.hidden
            && w.worktrees == data.worktrees
            && (!self.host.is_empty() || self.settings.hosts == snapshot.hosts)
    }
    fn restore(&mut self, snapshot: &Registry) {
        let data = &snapshot.workspace;
        if self.host.is_empty() {
            self.settings.hosts.clone_from(&snapshot.hosts);
        }
        let w = &mut self.workspace;
        w.spaces.clone_from(&data.spaces);
        w.projects.clone_from(&data.projects);
        w.worktrees.clone_from(&data.worktrees);
        w.hidden.clone_from(&data.hidden);
        w.last_tree
            .retain(|root, cwd| w.worktrees.get(cwd).is_some_and(|t| &t.project == root));
        w.last_project.retain(|name, _| w.spaces.contains(name));
        if let Some(project) = w.get(&self.folder) {
            w.active_space = project.space.clone();
        } else {
            if !w.spaces.contains(&w.active_space) {
                w.active_space = w.spaces.first().cloned().unwrap_or_default();
            }
            if !self.in_chat && self.selected.is_empty() {
                self.folder = w
                    .visible_projects()
                    .first()
                    .map(|p| p.folder.clone())
                    .unwrap_or_default();
            }
        }
    }
}

impl Model {
    pub(super) fn watch_workspace(&mut self) {
        self.registry.saving = false;
        self.registry.ready = false;
        self.submit(Cmd::WorkspaceGet { watch: true });
    }

    pub(super) fn receive_workspace(&mut self, data: serde_json::Value, ack: bool) {
        let Ok(snapshot) = serde_json::from_value::<Registry>(data) else {
            self.error = tr!("workspace-sync-invalid").into();
            self.registry.ready = false;
            return;
        };
        if ack {
            self.registry.saving = false;
        }
        if self.registry.ready
            && self
                .registry
                .committed
                .as_ref()
                .is_some_and(|r| r.revision >= snapshot.revision)
        {
            return;
        }
        let same = self.prefs.cache_revision == Some(snapshot.revision);
        let first = !self.registry.ready;
        self.registry.ready = true;
        if !(ack || snapshot.revision == 0 || (first && same) || self.prefs.matches(&snapshot)) {
            if self.registry.saving
                || (first
                    && self.prefs.cache_revision.is_none()
                    && !self.prefs.workspace.projects.is_empty())
            {
                self.error = tr!("workspace-sync-reloaded").into();
            }
            self.prefs.restore(&snapshot);
        }
        self.prefs.cache_revision = Some(snapshot.revision);
        self.registry.committed = Some(snapshot);
        self.prefs.save();
    }

    pub(super) fn workspace_reply(&mut self, cmd: Cmd, reply: helmr_protocol::Response) {
        let saving = matches!(cmd, Cmd::WorkspaceSave { .. });
        if let Some(error) = reply.error {
            self.registry.saving = false;
            self.registry.ready = false;
            if error.code == "conflict" {
                self.watch_workspace();
            }
            self.error = if error.code == "invalid_request" {
                tr!("workspace-sync-unsupported").into()
            } else {
                error.message
            };
            return;
        }
        self.receive_workspace(reply.result.unwrap_or_default(), saving);
    }

    pub fn flush_workspace(&mut self) {
        if !self.online
            || !self.registry.ready
            || self.registry.saving
            || !self.prefs.changed.take()
        {
            return;
        }
        let Some(remote) = &self.registry.committed else {
            return;
        };
        if self.prefs.matches(remote) {
            return;
        }
        let w = &self.prefs.workspace;
        let cmd = Cmd::WorkspaceSave {
            revision: remote.revision,
            workspace: Box::new(Workspace {
                spaces: w.spaces.clone(),
                projects: w.projects.clone(),
                worktrees: w.worktrees.clone(),
                hidden: w.hidden.clone(),
            }),
            hosts: self
                .prefs
                .host
                .is_empty()
                .then(|| self.prefs.settings.hosts.clone()),
        };
        if self.submit(cmd) {
            self.registry.saving = true;
        } else {
            self.prefs.changed.set(true);
        }
    }
}
