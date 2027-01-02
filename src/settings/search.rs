use super::{Section, Ui, radius, space};
use cpui::Sizing;
use std::time::Duration;

// Use the same labels and aliases for filtering the sidebar and finding the control.
pub(super) fn appearance_target(query: &str) -> Option<&'static str> {
    let options = [
        (tr!("theme-and-colors"), ""),
        (tr!("system-default"), ""),
        (tr!("light"), ""),
        (tr!("dark"), ""),
        (tr!("accent-color"), ""),
        (tr!("show-project-colors"), ""),
        (tr!("reduce-motion"), tr!("motion-search-terms")),
        (tr!("sidebar-title"), tr!("sidebar-search-terms")),
        (tr!("sidebar-classic"), ""),
        (tr!("sidebar-activity"), ""),
        (tr!("sidebar-hosts"), tr!("sidebar-hosts-search-terms")),
        (tr!("sidebar-flat"), ""),
        (tr!("sidebar-grouped"), ""),
        (tr!("layout-and-text"), ""),
        (tr!("full-width"), tr!("width-search-terms")),
        (tr!("interface-font"), tr!("interface-font-search-terms")),
        (tr!("chat-font"), tr!("chat-font-search-terms")),
        (tr!("chat-font-size"), ""),
        (tr!("interface-zoom"), tr!("zoom-search-terms")),
    ];
    options
        .into_iter()
        .find(|(title, terms)| title.to_lowercase().contains(query) || terms.contains(query))
        .map(|(title, _)| title)
}

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    reveal: bool,
}

impl Search {
    pub(super) fn new(ui: &mut Ui, section: Section, input: &str) -> Self {
        let mut query = input.trim().to_lowercase();
        if query.is_empty() {
            return Self::default();
        }
        let now = ui.elapsed();
        let start = ui.local(("settings-match", section, &query), || now);
        let remaining = Duration::from_millis(1500).saturating_sub(now - start);
        if remaining.is_zero() {
            return Self::default();
        }
        ui.request_repaint_after(remaining);
        if section == Section::Appearance
            && let Some(title) = appearance_target(&query)
        {
            query = title.to_lowercase();
        }
        Self {
            query,
            reveal: now == start,
        }
    }

    // Only the first visible match in the selected section should request a scroll.
    pub(crate) fn mark(&mut self, ui: &mut Ui, labels: &[&str]) {
        if self.query.is_empty()
            || !labels
                .iter()
                .any(|label| label.to_lowercase().contains(&self.query))
        {
            return;
        }
        self.query.clear();
        let color = ui.theme().accent.alpha(0.14);
        let target = ui.key("settings-highlight", |ui| {
            ui.column()
                .absolute()
                .inset(0)
                .left(-space::XS)
                .right(-space::XS)
                .rounded(radius::ROW)
                .bg(color)
                .children(|ui| {
                    ui.canvas(Sizing::FILL, Sizing::FILL)
                        .pointer_events_none()
                        .paint(|_| {})
                })
        });
        if self.reveal {
            ui.scroll_into_view(&target);
        }
    }
}
