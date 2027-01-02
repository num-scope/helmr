use super::{Navigation, Selector, View, d, ink, new_chat_button, radius, space, view_icon};
use crate::{I, Model, design::Typography, icon};
use cpui::Ui;

fn page(ui: &mut Ui, view: View, selected: bool, label: &str) -> bool {
    let mut theme = ui.theme();
    let focus = crate::motion::state(ui, ("page", view), selected);
    let header = view == View::Agents;
    ui.stack()
        .w_fill()
        .h(d::ROW)
        .when(header, |s| s.size(d::SMALL_CONTROL, d::SMALL_CONTROL))
        .rounded(radius::ROW)
        .bg(theme.accent.alpha(0.12 * focus))
        .children(|ui| {
            let hit = ui
                .button("")
                .ghost()
                .when(header, |b| b.small())
                .w_fill()
                .aria_label(label)
                .aria_description(if selected {
                    tr!("current-view")
                } else {
                    tr!("switch-view")
                })
                .response();
            ui.tooltip(&hit, label);
            theme.foreground = theme.foreground.mix(theme.accent, focus);
            ui.row()
                .fill()
                .items_center()
                .justify_center()
                .children(|ui| {
                    ui.with_theme(theme, |ui| view_icon(ui, view));
                });
            hit.clicked()
        })
}

impl Navigation {
    pub(crate) fn sidebar_controls(&mut self, ui: &mut Ui, m: &mut Model) {
        let collapsed = m.prefs.collapsed;
        let active = !collapsed && m.prefs.settings.view == View::Agents;
        ui.row().gap(space::XS).items_center().children(|ui| {
            let toggle = if collapsed {
                icon(ui, I::SidebarCollapsed, tr!("expand-sidebar"))
            } else {
                icon(
                    ui,
                    I::Sidebar,
                    &tr!(
                        "collapse-sidebar-shortcut",
                        key = crate::actions::key(&m.prefs.settings, 2)
                    ),
                )
            };
            if toggle {
                m.prefs.collapsed = !collapsed;
                m.prefs.save();
            }
            let back = active.then(|| tr!("back-to-view", view = self.before_agents.name()));
            let label = back.as_deref().unwrap_or(tr!("view-agents"));
            if page(ui, View::Agents, active, label) {
                self.select_view(
                    m,
                    if active {
                        self.before_agents
                    } else {
                        View::Agents
                    },
                );
            }
        });
    }

    fn view_menu(&mut self, ui: &mut Ui, m: &mut Model, compact: bool) {
        let view = m.prefs.settings.view;
        let label = if compact { "" } else { view.name() };
        let trigger = Selector::View(view).button(ui, label, Some(view.name()));
        ui.tooltip(
            &trigger,
            if compact {
                view.name()
            } else {
                tr!("switch-sidebar-view")
            },
        );
        ui.dropdown_menu(&trigger).children(|ui| {
            for item in [View::Spaces, View::Chats, View::Bots] {
                let current = item == view;
                let hit = ui.stack().w(d::VIEW_MENU_WIDTH).h(d::ROW).children(|ui| {
                    let response = ui
                        .menu_item("")
                        .aria_label(item.name())
                        .aria_description(if current {
                            tr!("current-view")
                        } else {
                            tr!("switch-view")
                        })
                        .response();
                    ui.row()
                        .fill()
                        .px(space::SM)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            view_icon(ui, item);
                            ui.text(item.name()).type_style(d::LABEL).w_fill();
                            if current {
                                let accent = ui.theme().accent;
                                ui.icon(I::Check).size(d::STATUS_ICON).text_color(accent);
                            }
                        });
                    response.clicked()
                });
                if hit && !current {
                    self.select_view(m, item);
                }
            }
        });
    }

    pub(super) fn compose_actions(&mut self, ui: &mut Ui, m: &Model) -> bool {
        if m.prefs.settings.view == View::Spaces && icon(ui, I::FolderPlus, tr!("add-project")) {
            self.add_project(ui, m);
        }
        new_chat_button(ui, m)
    }

    pub(super) fn pages(&mut self, ui: &mut Ui, m: &mut Model, blocked: usize, has_agents: bool) {
        let rail = m.prefs.settings.activity_bar;
        let view = m.prefs.settings.view;
        let narrow = ui.available_width() < 230.;
        let compact = rail || narrow;
        let actions = if rail {
            ui.column().fill().gap(space::XS)
        } else {
            ui.row()
                .w_fill()
                .h(d::SIDEBAR_HEADER)
                .gap(if narrow { 0 } else { space::XS })
        };
        actions.items_center().children(|ui| {
            let can_start = view != View::Agents || has_agents;
            if rail {
                self.search_control(ui, m);
                for item in [View::Spaces, View::Chats, View::Bots] {
                    let current = view == item;
                    if page(ui, item, current, item.name()) && !current {
                        self.select_view(m, item);
                    }
                }
                if view != View::Spaces && can_start && new_chat_button(ui, m) {
                    m.new_sidebar_chat();
                }
            } else {
                self.view_menu(ui, m, narrow);
            }
            ui.spacer();
            if blocked != 0 {
                let mut warn = ui.theme();
                warn.foreground = ink(ui, 0);
                let label = tr!("waiting-blocked", blocked = blocked);
                let hit = ui.with_theme(warn, |ui| {
                    ui.stack()
                        .h(d::ROW)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            let hit = ui
                                .button(blocked)
                                .icon(I::Bell)
                                .when(compact, |b| b.icon_only())
                                .small()
                                .ghost()
                                .aria_label(&label)
                                .tooltip(tr!("view-chats-needing-attention"))
                                .clicked();
                            if compact {
                                ui.column()
                                    .absolute()
                                    .right(1)
                                    .top(3)
                                    .size(6, 6)
                                    .rounded_full()
                                    .bg(warn.foreground)
                                    .children(|_| {});
                            }
                            hit
                        })
                });
                if hit {
                    self.select_view(m, View::Agents);
                    self.set_agent_filter(Some(0));
                }
            }

            if !rail {
                self.search_control(ui, m);
                if can_start && self.compose_actions(ui, m) {
                    m.new_sidebar_chat();
                }
            }
        });
    }
}

#[test]
fn activity_buttons_accept_clicks_on_the_icon_and_padding() {
    struct Button(View, bool);
    impl cpui::App for Button {
        fn ui(&mut self, ui: &mut Ui) {
            self.1 |= page(ui, self.0, false, self.0.name());
        }
    }

    let size = d::ROW as f32;
    let center = size / 2.;
    let edge = size - 2.;
    let mut screen = cpui::Offscreen::new(size, size, 1.).unwrap();
    for view in [View::Spaces, View::Chats, View::Bots] {
        let mut app = Button(view, false);
        let mut ctx = cpui::Context::new(crate::theme(false, 0));
        ctx.frame(&mut screen, &mut app);
        for point in [
            (center, center),
            (2., center),
            (edge, center),
            (center, 2.),
            (center, edge),
        ] {
            ctx.input.pointer = Some(point);
            (ctx.input.pressed, ctx.input.down) = (true, true);
            ctx.frame(&mut screen, &mut app);
            (ctx.input.released, ctx.input.down) = (true, false);
            ctx.frame(&mut screen, &mut app);
            assert!(std::mem::take(&mut app.1), "{view:?} at {point:?}");
        }
    }
}
