use super::*;
use helmr_protocol::RunSettings;

pub(super) fn argument<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(name)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

impl Model {
    pub(crate) fn is_codex(&self) -> bool {
        self.summaries
            .get(&self.prefs.selected)
            .map(|s| s.provider.as_str())
            .or_else(|| self.choice().map(|c| c.provider.as_str()))
            == Some("codex")
    }

    pub(super) fn fast_mode(&self) -> Option<bool> {
        if !self.is_codex() {
            return None;
        }
        let model = self.composer_model()?;
        let controls = &model.controls;
        if !["standard", "fast"]
            .iter()
            .all(|id| controls.service_tiers.iter().any(|t| t == id))
        {
            return None;
        }
        let settings = self.composer_settings(Some(model));
        let tier = settings
            .as_ref()
            .and_then(|s| s.service_tier.as_deref())
            .or(controls.default_service_tier.as_deref());
        Some(tier == Some("fast"))
    }

    fn toggle_fast(&mut self, ui: &mut Ui) -> bool {
        let Some(fast) = self.fast_mode() else {
            ui.toast(tr!("fast-mode-unsupported"));
            return false;
        };
        let key = self.compose_key().to_owned();
        let session = self.summaries.get(&key);
        if session.is_some_and(|s| {
            s.status != Status::Idle
                || !self
                    .capabilities
                    .get("codex")
                    .is_some_and(|c| c.turn_options)
        }) {
            ui.toast(tr!("speed-requires-idle-chat"));
            return false;
        }
        let Some(model) = self.composer_model().cloned() else {
            return false;
        };
        self.change_settings(
            "codex",
            &model,
            RunSettings {
                service_tier: Some(if fast { "standard" } else { "fast" }.into()),
                ..Default::default()
            },
        );
        ui.toast(if fast {
            tr!("switched-to-standard-speed")
        } else {
            tr!("fast-mode-enabled")
        });
        true
    }
}

impl Chat {
    pub(super) fn local_command(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        picked: Option<String>,
    ) -> bool {
        let key = m.compose_key().to_owned();
        let Some(text) = picked
            .as_deref()
            .or_else(|| m.drafts.get(&key).map(String::as_str))
        else {
            return false;
        };
        if let Some(rest) = argument(text, "/automation") {
            if !m.work.available || !m.bots_enabled || m.bots.is_empty() {
                ui.toast(tr!("work-require"));
                return true;
            }
            m.bot_pick = Some(crate::bot::Intent::Work(
                crate::bot::work::Tab::New,
                rest.to_owned(),
            ));
            m.drafts.remove(&key);
            m.skill_aliases.remove(&key);
            self.menu = Default::default();
            ui.request_repaint();
            return true;
        }
        if let Some(rest) = argument(text, "/bot") {
            if !m.bots_enabled || !m.prefs.settings.show_bots {
                ui.toast(if m.bots_enabled {
                    tr!("bots-are-hidden")
                } else {
                    tr!("host-bots-disabled")
                });
                return true;
            }
            let rest = rest.to_owned();
            self.bots.picker(ui, m, None);
            m.drafts.insert(key.clone(), rest);
            m.skill_aliases.remove(&key);
            self.menu = Default::default();
            return true;
        } else if m.delegate_target().is_some() {
            return false;
        } else if let Some(query) = argument(text, "/resume") {
            if query.contains('\n') || !m.can_browse_history() {
                ui.toast(if query.contains('\n') {
                    tr!("use-resume-on-its-own")
                } else {
                    tr!("chat-history-unavailable")
                });
                return true;
            }
            m.open_history(ui, query.to_owned());
        } else if text.trim_end() == "/fast" && m.is_codex() {
            if !m.toggle_fast(ui) {
                return true;
            }
            m.focus = true;
        } else {
            return false;
        }
        m.drafts.remove(&key);
        m.skill_aliases.remove(&key);
        self.menu = Default::default();
        true
    }
}
