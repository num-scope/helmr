use super::{I, Model, Ui, block, d, hint, space, switch};
use crate::design::Typography;
use crate::{agent, machines, provider_name};
use helmr_protocol::Command;
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) const GUIDES: [(&str, &str); 5] = [
    ("codex", "https://developers.openai.com/codex/cli/"),
    ("claude", "https://code.claude.com/docs/en/quickstart"),
    (
        "antigravity",
        "https://antigravity.google/docs/ide/extensions/acp/",
    ),
    ("pi", "https://pi.dev/"),
    ("grok", "https://docs.grok.com/build/overview"),
];

#[derive(Default, Deserialize, Clone)]
struct Details {
    path: Option<String>,
    custom: Option<String>,
    version: Option<String>,
}

#[derive(Default)]
pub struct Detection {
    pub supported: Option<bool>,
    details: HashMap<String, Details>,
    checked: bool,
    busy: bool,
    error: Option<&'static str>,
    editing: Option<(&'static str, String)>,
}

impl Model {
    fn check_agents(&mut self) {
        self.agents.error = None;
        self.agents.checked = true;
        if self.submit(Command::Providers {}) && self.agents.supported == Some(true) {
            self.agents.busy = self.submit(Command::InspectProviders {});
        }
    }

    pub fn agent_reply(
        &mut self,
        command: Command,
        value: serde_json::Value,
        error: Option<helmr_protocol::Error>,
    ) {
        self.agents.busy = false;
        if let Some(e) = error {
            self.agents.error = Some(match e.code.as_str() {
                "invalid_agent_path" => tr!("agent-invalid-path"),
                "storage" => tr!("agent-save-failed"),
                _ => tr!("agent-detection-failed"),
            });
        } else if let Command::SetProviderPath { provider, .. } = command {
            self.agents.editing = None;
            self.catalogs.remove(&provider);
            self.completions = Default::default();
            self.check_agents();
        } else if let Ok(details) = serde_json::from_value(value) {
            self.agents.details = details;
        } else {
            self.agents.error = Some(tr!("agent-detection-failed"));
        }
    }
}

pub(super) fn show(ui: &mut Ui, m: &mut Model, entering: bool, search: &mut super::Search) {
    if entering {
        m.agents.checked = false;
        m.agents.editing = None;
    }
    if m.online && !m.agents.checked && !m.agents.busy && m.agents.supported.is_some() {
        m.check_agents();
    }
    ui.row()
        .w_fill()
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            let trigger = ui
                .button(machines::name(&m.prefs.host))
                .icon_end(I::ChevronDown)
                .ghost()
                .disabled(m.agents.busy || m.pending.contains(""))
                .response();
            ui.dropdown_menu(&trigger).children(|ui| {
                let host = &m.prefs.host;
                let mut next = None;
                for h in machines::hosts(m) {
                    if ui.menu_item(machines::name(h)).checked(h == host).clicked()
                        && (h != host || !m.online)
                    {
                        next = Some(h.to_owned());
                    }
                }
                if next.is_some() {
                    m.next_host = next;
                    ui.waker().wake();
                }
            });
            ui.spacer();
            if m.agents.busy {
                d::spinner(ui, d::ICON, tr!("checking-agents"));
            }
            if ui
                .button(tr!("check-again"))
                .icon(I::Refresh)
                .small()
                .outline()
                .disabled(!m.online || m.agents.busy)
                .clicked()
            {
                m.check_agents();
            }
        });
    if !m.online || m.agents.supported.is_none() {
        hint(
            ui,
            if m.online {
                tr!("checking-agents")
            } else {
                tr!("host-disconnected")
            },
        );
        return;
    }
    block(ui, |ui| {
        for (index, (id, url)) in GUIDES.into_iter().enumerate() {
            if index != 0 {
                ui.separator();
            }
            ui.key(id, |ui| agent_row(ui, m, id, url, search));
        }
    });
    if let Some(error) = m.agents.error {
        hint(ui, error);
    }
    if m.agents.supported == Some(false) {
        hint(ui, tr!("agent-upgrade-hint"));
    }
    hint(ui, tr!("agent-settings-hint"));
}

fn agent_row(
    ui: &mut Ui,
    m: &mut Model,
    id: &'static str,
    guide: &str,
    search: &mut super::Search,
) {
    let label = provider_name(id);
    let info = m.agents.details.get(id).cloned().unwrap_or_default();
    let installed = m.providers.iter().any(|agent| agent == id);
    // A compatible Core includes every supported driver, even if the CLI is missing.
    let needs_core =
        !installed && !m.agents.details.is_empty() && !m.agents.details.contains_key(id);
    let expanded = m.agents.editing.as_ref().is_some_and(|edit| edit.0 == id);
    ui.row()
        .w_fill()
        .py(space::MD)
        .items_center()
        .gap(space::SM)
        .children(|ui| {
            search.mark(ui, &[id, label]);
            agent::mark(ui, id);
            ui.column().w_fill().gap(space::XXS).children(|ui| {
                ui.row().items_center().gap(space::SM).children(|ui| {
                    ui.text(label).font_medium().type_style(d::CONTROL);
                    if let Some(version) = &info.version {
                        ui.text(format!("v{version}"))
                            .muted()
                            .type_style(d::CAPTION);
                    }
                });
                let subtitle = if needs_core {
                    tr!("agent-needs-core")
                } else if installed {
                    info.path.as_deref().unwrap_or(tr!("agent-detected"))
                } else if info.custom.is_some() {
                    tr!("agent-missing-override")
                } else {
                    tr!("agent-not-detected")
                };
                ui.text(subtitle)
                    .w_fill()
                    .truncate()
                    .tooltip(subtitle)
                    .muted()
                    .type_style(d::CAPTION);
            });
            if installed {
                let previous = !m.prefs.hidden_agents.contains(id);
                let mut visible = previous;
                switch(ui, &mut visible, label);
                if visible != previous {
                    m.show_agent(id, visible);
                }
            } else if ui
                .button(tr!("agent-install-guide"))
                .outline()
                .small()
                .clicked()
            {
                crate::media::Media::default().follow(ui, guide);
            }
            if !needs_core
                && m.agents.supported == Some(true)
                && ui
                    .button(tr!("agent-path-for", agent = label))
                    .small()
                    .ghost()
                    .icon(if expanded {
                        I::ChevronUp
                    } else {
                        I::ChevronDown
                    })
                    .icon_only()
                    .tooltip(tr!("agent-path"))
                    .disabled(m.agents.busy)
                    .clicked()
            {
                m.agents.error = None;
                m.agents.editing =
                    (!expanded).then(|| (id, info.custom.clone().unwrap_or_default()));
            }
        });
    if let Some((owner, path)) = &mut m.agents.editing
        && *owner == id
    {
        let custom = info.custom.as_deref().unwrap_or_default();
        let mut save = false;
        ui.column()
            .w_fill()
            .pb(space::MD)
            .gap(space::SM)
            .children(|ui| {
                ui.text(tr!("agent-path")).type_style(d::LABEL);
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        ui.text_input(path)
                            .w_fill()
                            .placeholder(tr!("agent-auto-detect"))
                            .aria_label(tr!("agent-path"))
                            .disabled(m.agents.busy);
                        if ui
                            .button(tr!("reset-agent-path"))
                            .small()
                            .ghost()
                            .disabled(m.agents.busy || path.is_empty() && custom.is_empty())
                            .clicked()
                        {
                            path.clear();
                            save = !custom.is_empty();
                        }
                        if ui
                            .button(tr!("save"))
                            .primary()
                            .small()
                            .disabled(m.agents.busy || path.trim() == custom)
                            .clicked()
                        {
                            save = true;
                        }
                    });
            });
        if save {
            let path = (!path.trim().is_empty()).then(|| path.trim().to_owned());
            m.agents.error = None;
            m.agents.busy = m.submit(Command::SetProviderPath {
                provider: id.into(),
                path,
            });
        }
    }
}
