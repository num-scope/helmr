use crate::design::{self as d, Typography, radius, space};
use crate::{
    I, Model, Status, Summary, agent, brand, click,
    drafts::TabOrder,
    group, icon, session_title,
    settings::Panel,
    workspace::{AgentOrder, Project, Scope, View, all_spaces},
};
use cpui::{Color, FileDialog, LineCap, LineJoin, Path, StrokeStyle, Ui};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod activity;
pub(crate) mod close;
mod manager;

use activity::{SpaceActivity, agent_menu, toggle_agent_pin};

#[derive(Eq, Hash, PartialEq)]
enum AgentSection {
    Status(usize),
    Space(String, Option<String>),
}

#[derive(Default)]
pub struct Navigation {
    pub(crate) close_agent: close::CloseAgent,
    pub quick: crate::quick::Palette,
    folded: HashSet<(Option<usize>, AgentSection)>,
    folded_projects: HashSet<String>,
    filter: Option<usize>,
    all_pending: bool,
    shown_project: String,
    project_scroll: SidebarScroll,
    agent_scroll: SidebarScroll,
    expanded_space: Option<String>,
    hovered_project: Option<String>,
    bots: crate::bot::Rail,
    shown_chat: String,
    before_bots: View,
    before_agents: View,
    pub open_bots: bool,
    pub machines: crate::machines::Panel,
    adding_remote: bool,
    pub git: crate::worktree::Panel,
    pub editing: Project,
    pub space_name: String,
    pub original: String,
}

enum ProjectAction {
    Pin,
    Move(String),
    Remove,
    Edit,
    New,
    Trees(crate::worktree::MenuAction),
}

pub(crate) fn row_actions(ui: &mut Ui, label: &str, reveal: bool) -> cpui::Response {
    let alpha = crate::motion::state(ui, "row-actions", reveal);
    ui.row()
        .w(d::SMALL_CONTROL)
        .opacity(alpha)
        .hover(|s| s.opacity(1.))
        // The ellipsis and plus have wider side bearings than the toolbar glyphs.
        .children(|ui| crate::sized_icon_button(ui, I::More, label, space::XL, None))
}

pub(crate) fn chevron(ui: &mut Ui, expanded: bool) {
    let turn = crate::motion::state(ui, "chevron", expanded);
    ui.canvas(d::ICON, d::ICON)
        .pointer_events_none()
        .paint(|p| {
            let center = d::ICON as f32 / 2.;
            let (sin, cos) = (turn * std::f32::consts::FRAC_PI_2).sin_cos();
            let tip = (center + 2. * cos, center + 2. * sin);
            for end in [-4., 4.] {
                let tail = (center - 2. * cos - end * sin, center - 2. * sin + end * cos);
                p.line(tail, tip, 1.5, p.theme().muted_foreground);
            }
        });
}

pub(crate) fn fold_button(ui: &mut Ui, expanded: bool, label: Option<&str>) -> bool {
    ui.stack()
        .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
        .mr(-d::SIDEBAR_ICON_INSET)
        .items_center()
        .justify_center()
        .children(|ui| {
            let Some(label) = label else {
                return false;
            };
            let clicked = ui
                .button("")
                .w_fill()
                .small()
                .ghost()
                .aria_label(label)
                .tooltip(label)
                .clicked();
            chevron(ui, expanded);
            clicked
        })
}

fn project_toggle(ui: &mut Ui, expandable: bool, folded: bool) -> bool {
    let label = if folded {
        tr!("expand")
    } else {
        tr!("collapse")
    };
    fold_button(ui, !folded, expandable.then_some(label))
}

fn copy_project_name_item(ui: &mut Ui, name: &str) {
    if ui
        .menu_item(tr!("copy-project-name"))
        .icon(I::Tag)
        .disabled(name.is_empty())
        .clicked()
    {
        ui.copy_text(name);
        ui.toast(tr!("project-name-copied"));
    }
}

fn project_menu(
    ui: &mut Ui,
    m: &Model,
    project: &Project,
    tree: Option<&str>,
    git: &crate::worktree::Panel,
) -> Option<ProjectAction> {
    let path = tree.unwrap_or(&project.folder);
    let w = &m.prefs.workspace;
    let busy = m.pending.contains("");
    let new_chat_key = crate::actions::hint(ui, &m.prefs, path, 0);
    if ui
        .menu_item(tr!("new-chat"))
        .icon(I::MessageSquare)
        .when_some(new_chat_key, |item, key| item.shortcut(key))
        .disabled(busy)
        .clicked()
    {
        return Some(ProjectAction::New);
    }
    let checkout = git
        .checkout(path)
        .or_else(|| w.worktrees.get(path)?.tree.as_ref());
    if let Some(action) = crate::worktree::menu(ui, checkout, tree.is_some()) {
        return Some(ProjectAction::Trees(action));
    }
    ui.menu_separator();
    crate::actions::project_menu(ui, path, &m.prefs);
    if tree.is_none() {
        copy_project_name_item(ui, project.name());
    } else if ui
        .menu_item(tr!("copy-worktree-name"))
        .icon(I::Tag)
        .clicked()
    {
        ui.copy_text(crate::folder(checkout.map_or(path, |t| &t.path)));
        ui.toast(tr!("worktree-name-copied"));
    }
    ui.menu_separator();
    let pinned = w.pinned_projects.contains(&project.folder);
    if ui
        .menu_item(if pinned {
            tr!("unpin")
        } else {
            tr!("pin-project")
        })
        .icon(if pinned { I::PinOff } else { I::Pin })
        .clicked()
    {
        return Some(ProjectAction::Pin);
    }
    if tree.is_none() && w.spaces.len() > 1 {
        let mut destination = None;
        ui.submenu(tr!("move-to-space"))
            .icon(I::Layers)
            .disabled(busy)
            .children(|ui| {
                let mut items = |ui: &mut Ui| {
                    for space in &w.spaces {
                        let current = space == &project.space;
                        if ui
                            .menu_item(space)
                            .icon(if current { I::Check } else { I::Layers })
                            .clicked()
                            && !current
                        {
                            destination = Some(space.clone());
                        }
                    }
                };
                if w.spaces.len() > 8 {
                    ui.scroll()
                        .w(d::VIEW_MENU_WIDTH)
                        .max_h(d::ROW * 8)
                        .scrollbar_gutter()
                        .children(&mut items);
                } else {
                    ui.column().w(d::VIEW_MENU_WIDTH).gap(0).children(items);
                }
            });
        if let Some(space) = destination {
            return Some(ProjectAction::Move(space));
        }
    }
    if ui
        .menu_item(tr!("edit-project"))
        .icon(I::Settings)
        .clicked()
    {
        return Some(ProjectAction::Edit);
    }
    if tree.is_none() {
        ui.menu_separator();
        if d::delete_menu_item(ui, tr!("remove-project"), busy) {
            return Some(ProjectAction::Remove);
        }
    }
    None
}

pub(crate) enum Selector {
    View(View),
    Space,
    Host(I),
    Filter,
}

impl Selector {
    pub(crate) fn label(self, ui: &mut Ui, label: &str) {
        let compact = d::narrow_sidebar(ui);
        let heading = matches!(self, Self::View(_));
        let ink = ui.theme().foreground;
        let style = if compact || matches!(self, Self::Filter) {
            d::CAPTION
        } else if heading {
            d::CONTROL
        } else {
            d::LABEL
        };
        let caret = if compact {
            d::CAPTION.size
        } else {
            d::STATUS_ICON
        };
        ui.row()
            .pl(d::SIDEBAR_ICON_INSET)
            .pr(if compact { 0 } else { space::XS })
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                match self {
                    Self::View(view) => view_icon(ui, view),
                    Self::Space => d::overlay_icon(ui, I::Layers, d::ICON, ink),
                    Self::Host(icon) => d::overlay_icon(ui, icon, d::ICON, ink),
                    Self::Filter => (),
                }
                ui.row()
                    .gap(if compact { space::XXS } else { space::SM })
                    .items_center()
                    .children(|ui| {
                        if !label.is_empty() {
                            ui.text(label)
                                .type_style(style)
                                .when(heading, |text| text.font_medium())
                                .truncate();
                        }
                        d::overlay_icon(ui, I::ChevronDown, caret, ink);
                    });
            });
    }

    pub(crate) fn button(self, ui: &mut Ui, label: &str, aria: Option<&str>) -> cpui::Response {
        ui.stack()
            .h(d::SMALL_CONTROL)
            .items_center()
            .children(|ui| {
                let button = ui
                    .button("")
                    .small()
                    .w_fill()
                    .ghost()
                    .aria_label(aria.unwrap_or(label))
                    .response();
                self.label(ui, label);
                button
            })
    }
}

// Native strokes share a 16 px grid with the other sidebar controls.
fn view_icon(ui: &mut Ui, view: View) {
    ui.canvas(d::ICON, d::ICON)
        .pointer_events_none()
        .paint(move |p| {
            let mut path = Path::new();
            match view {
                View::Spaces => {
                    for (x, y) in [(1.5, 1.5), (9.25, 1.5), (1.5, 9.25), (9.25, 9.25)] {
                        path.rounded_rect(cpui::Rect::new(x, y, 5.25, 5.25), 1.25);
                    }
                }
                View::Agents => {
                    for (y, half) in [(3.5, 6.5), (8., 4.5), (12.5, 2.5)] {
                        path.move_to(8. - half, y).line_to(8. + half, y);
                    }
                }
                View::Bots => {
                    path.rounded_rect(cpui::Rect::new(2.5, 4.5, 11., 9.), 2.5);
                    path.move_to(8., 4.5).line_to(8., 1.5).line_to(6., 1.5);
                    for x in [5.75, 10.25] {
                        path.move_to(x, 8.).line_to(x, 10.);
                    }
                    for x in [1., 15.] {
                        path.move_to(x, 8.).line_to(x, 10.);
                    }
                }
            }
            p.stroke_path(
                &path,
                StrokeStyle::new(1.35)
                    .cap(LineCap::Round)
                    .join(LineJoin::Round),
                p.theme().foreground,
            );
        });
}

pub(crate) fn empty_view_icon(ui: &mut Ui, view: View) {
    let mut theme = ui.theme();
    theme.foreground = theme.muted_foreground;
    ui.row()
        .w(space::XXL)
        .h(space::XXL)
        .scale(space::XXL as f32 / d::ICON as f32)
        .children(|ui| ui.with_theme(theme, |ui| view_icon(ui, view)));
}

fn agents_button(ui: &mut Ui, back: Option<View>) -> bool {
    let mut theme = ui.theme();
    let hint = back.map(|view| tr!("back-to-view", view = view.name()));
    let label = hint.as_deref().unwrap_or(tr!("view-agents"));
    ui.stack()
        .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
        .justify_center()
        .items_center()
        .when(back.is_some(), |stack| {
            stack.rounded(radius::ROW).bg(theme.accent.alpha(0.12))
        })
        .children(|ui| {
            let clicked = ui
                .button("")
                .small()
                .w(d::SMALL_CONTROL)
                .ghost()
                .aria_label(label)
                .tooltip(label)
                .clicked();
            if back.is_some() {
                theme.foreground = theme.accent;
            }
            ui.with_theme(theme, |ui| view_icon(ui, View::Agents));
            clicked
        })
}

fn new_chat_button(ui: &mut Ui, m: &mut Model) {
    let hint = tr!(
        "new-chat-shortcut",
        key = crate::actions::key(&m.prefs.settings, 0)
    );
    let empty = m.prefs.folder.is_empty();
    let label = if empty {
        tr!("select-a-project-first")
    } else {
        hint.as_str()
    };
    ui.stack().justify_center().items_center().children(|ui| {
        if ui
            .button("")
            .small()
            .w(d::SMALL_CONTROL)
            .ghost()
            .disabled(empty)
            .aria_label(label)
            .tooltip(label)
            .clicked()
        {
            m.new_chat();
        }
        ui.canvas(d::ICON, d::ICON)
            .pointer_events_none()
            .paint(|p| {
                let mut path = Path::new();
                path.move_to(8., 3.)
                    .line_to(4., 3.)
                    .quad_to(2., 3., 2., 5.)
                    .line_to(2., 12.)
                    .quad_to(2., 14., 4., 14.)
                    .line_to(11., 14.)
                    .quad_to(13., 14., 13., 12.)
                    .line_to(13., 8.);
                path.move_to(6.25, 9.75)
                    .line_to(6.75, 7.25)
                    .line_to(12., 2.)
                    .quad_to(13., 1., 14., 2.)
                    .quad_to(15., 3., 14., 4.)
                    .line_to(8.75, 9.25)
                    .close();
                let stroke = StrokeStyle::new(1.3)
                    .cap(LineCap::Round)
                    .join(LineJoin::Round);
                let t = p.theme();
                p.stroke_path(
                    &path,
                    stroke,
                    if empty {
                        t.muted_foreground.alpha(0.5)
                    } else {
                        t.foreground
                    },
                );
            });
    });
}

pub(crate) fn groups() -> [&'static str; 5] {
    [
        tr!("waiting"),
        tr!("in-progress"),
        tr!("failed"),
        tr!("completed"),
        tr!("idle"),
    ]
}
pub fn color(index: usize) -> Color {
    Color::hex(
        [
            0x959ba8, 0xe28c97, 0xa5bb8e, 0xe0bc82, 0x82ace1, 0xb4a1d6, 0x87bbc1, 0xc4c9d3,
        ][index % 8],
    )
}
fn ink(ui: &Ui, index: usize) -> Color {
    let t = ui.theme();
    let c = match index {
        0 => t.warning,
        1 => {
            if t.is_dark() {
                Color::hex(0x79b8ff)
            } else {
                Color::hex(0x2574dc)
            }
        }
        2 => t.danger,
        3 => t.success,
        _ => t.muted_foreground,
    };
    if t.is_dark() {
        c
    } else {
        c.mix(t.foreground, 0.24)
    }
}
pub(crate) fn age(ms: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let min = now.saturating_sub(ms) / 60000;
    match min {
        0 => tr!("now").into(),
        1..60 => tr!("minutes-ago", min = min),
        60..1440 => tr!("hours-ago", hours = min / 60),
        _ => tr!("days-ago", days = min / 1440),
    }
}
pub(crate) fn compact_status(ui: &mut Ui, level: usize) {
    if level == 0 {
        let c = ink(ui, level);
        ui.icon(I::Bell).size(d::STATUS_ICON).text_color(c);
    } else if level >= 3 {
        ui.row()
            .w(d::STATUS_ICON)
            .items_center()
            .justify_center()
            .children(|ui| status(ui, level));
    } else {
        status(ui, level);
    }
}

pub(crate) fn trailing_icon(ui: &mut Ui, glyph: I, color: Color) {
    // The bell, alert and check have an extra pixel of whitespace on the right.
    ui.row().mr(-1).children(|ui| {
        ui.icon(glyph).size(d::ICON).text_color(color);
    });
}

// Preserve space for changing states, but align the visible dot to the trailing edge.
pub(crate) fn trailing_status(ui: &mut Ui, level: usize) {
    if matches!(level, 0 | 2) {
        let color = ink(ui, level);
        trailing_icon(ui, if level == 0 { I::Bell } else { I::Alert }, color);
    } else {
        ui.row()
            .w(d::ICON)
            .pr((d::ICON - d::STATUS_ICON) / 2)
            .items_center()
            .justify_end()
            .children(|ui| status(ui, level));
    }
}

pub(crate) fn status(ui: &mut Ui, g: usize) {
    let c = ink(ui, g);
    if g == 1 {
        let mut t = ui.theme();
        t.muted_foreground = c;
        ui.with_theme(t, |ui| {
            d::spinner(ui, d::STATUS_ICON, tr!("in-progress"));
        });
    } else if g == 0 {
        ui.row()
            .px(space::XS)
            .py(space::XXS)
            .bg(c.alpha(0.15))
            .rounded(radius::SMALL)
            .children(|ui| {
                ui.text(tr!("needs-attention"))
                    .text_color(c)
                    .type_style(d::CAPTION);
            });
    } else if g == 2 {
        ui.icon(I::Alert).size(d::STATUS_ICON).text_color(c);
    } else {
        ui.column()
            .size(8, 8)
            .rounded_full()
            .border(1.5, c)
            .bg(c.alpha(if g == 3 { 1. } else { 0. }))
            .children(|_| {});
    }
}
pub fn dot(ui: &mut Ui, index: usize) {
    ui.column()
        .size(10, 10)
        .rounded(3)
        .bg(color(index))
        .children(|_| {});
}

#[derive(Default, Copy, Clone)]
struct SpaceStats {
    count: usize,
    level: Option<usize>,
}

impl SpaceStats {
    fn add(&mut self, level: Option<usize>) {
        self.count += 1;
        if let Some(level) = level {
            self.level = Some(self.level.map_or(level, |old| old.min(level)));
        }
    }
}

pub fn space_items(ui: &mut Ui, m: &Model, levels: &HashMap<&str, usize>) -> Option<Scope> {
    let w = &m.prefs.workspace;
    let mut all = SpaceStats::default();
    let mut spaces = HashMap::<&str, SpaceStats>::new();
    for project in w.root_projects() {
        let level = levels.get(project.folder.as_str()).copied();
        all.add(level);
        spaces.entry(&project.space).or_default().add(level);
    }
    let mut choice = space_item(ui, all_spaces(), w.all_spaces, all).then_some(Scope::All);
    ui.menu_separator();
    for name in &w.spaces {
        let stats = spaces.get(name.as_str()).copied().unwrap_or_default();
        if space_item(ui, name, !w.all_spaces && *name == w.active_space, stats) {
            choice = Some(Scope::Space(name.clone()));
        }
    }
    choice
}

pub(crate) fn filter_item(
    ui: &mut Ui,
    label: &str,
    count: usize,
    noun: &str,
    selected: bool,
) -> bool {
    ui.stack().w(d::VIEW_MENU_WIDTH).h(d::ROW).children(|ui| {
        let item = ui
            .menu_item("")
            .aria_label(label)
            .aria_description(tr!("filter-count", count = count, noun = noun))
            .response();
        ui.row()
            .fill()
            .px(space::MD)
            .gap(space::SM)
            .items_center()
            .children(|ui| {
                ui.row().w(d::STATUS_ICON).children(|ui| {
                    if selected {
                        let accent = ui.theme().accent;
                        ui.icon(I::Check).size(d::STATUS_ICON).text_color(accent);
                    }
                });
                ui.text(label).type_style(d::LABEL).w_fill();
                ui.text(count).type_style(d::CAPTION).muted();
            });
        item.clicked()
    })
}

fn space_item(ui: &mut Ui, name: &str, selected: bool, stats: SpaceStats) -> bool {
    let mut detail = tr!("project-count", count = stats.count);
    if let Some(level) = stats.level {
        detail.push_str(" · ");
        detail.push_str(groups()[level]);
    }
    // The native menu item handles focus, arrow keys and clicks across the entire row.
    ui.stack().w(d::GROUP_MENU_WIDTH).h(d::ROW).children(|ui| {
        let item = ui
            .menu_item("")
            .icon(if selected { I::Check } else { I::Layers })
            .aria_label(name)
            .aria_description(&detail)
            .response();
        ui.row()
            .fill()
            .pl(space::SM + d::ICON + space::SM)
            .pr(space::MD)
            .gap(space::MD)
            .items_center()
            .children(|ui| {
                ui.text(name).type_style(d::LABEL).w_fill().truncate();
                if let Some(level) = stats.level {
                    compact_status(ui, level);
                }
                ui.row()
                    .w(space::XXL)
                    .justify_end()
                    .items_center()
                    .children(|ui| {
                        ui.text(stats.count).type_style(d::CAPTION).muted();
                    });
            });
        item.clicked()
    })
}

fn scrolling_list<'u, 'a>(ui: &'u mut Ui<'a>) -> cpui::Container<'u, 'a> {
    ui.scroll()
        .fill()
        .scrollbar(cpui::Scrollbar::Scroll)
        .mr(-space::SM)
        .pl(d::SIDEBAR_LIST_INSET - space::SM)
        .scrollbar_gutter()
}

// The native thumb widens beyond the 8 px margin. Keep scrolling in CPUI and
// paint the thumb in a separate hit area so it never covers a sidebar row.
#[derive(Default)]
pub(crate) struct SidebarScroll {
    offset: f32,
    hide_at: Duration,
    grab: Option<f32>,
}

impl SidebarScroll {
    pub(crate) fn show(&mut self, ui: &mut Ui, rows: impl FnOnce(&mut Ui)) {
        ui.column().fill().mr(-space::SM).children(|ui| {
            let (_, list) = ui
                .scroll()
                .fill()
                .pr(space::SM)
                .scrollbar(cpui::Scrollbar::Never)
                .children_with_response(rows);
            let Some(metrics) = ui.scroll_metrics(&list).filter(|m| m.max_offset() > 0.) else {
                *self = Self::default();
                return;
            };
            let (_, track) = ui
                .column()
                .absolute()
                .right(0)
                .inset_y(space::XXS)
                .w(space::SM)
                .children_with_response(|_| {});
            ui.grab(&track);
            let height = metrics.viewport - 2. * space::XXS as f32;
            if height <= space::XXL as f32 {
                return;
            }
            let length = (height * metrics.viewport / metrics.extent).max(space::XXL as f32);
            let travel = height - length;
            let mut top = travel * metrics.progress();
            if let Some((_, y)) = ui.pointer() {
                let y = y - track.rect().y;
                if track.pressed() && ui.input().pressed && (top..top + length).contains(&y) {
                    self.grab = Some(y - top);
                }
                if let Some(grab) = self.grab
                    && (track.pressed() || (track.released() && ui.input().released))
                {
                    top = (y - grab).clamp(0., travel);
                    ui.set_scroll_offset(&list, metrics.max_offset() * top / travel);
                }
            }
            if !track.pressed() {
                self.grab = None;
            }
            let now = ui.elapsed();
            let active = track.hovered() || self.grab.is_some();
            if active || metrics.offset != self.offset {
                self.offset = metrics.offset;
                self.hide_at = now + Duration::from_millis(600);
            }
            if now < self.hide_at {
                ui.request_repaint_after(self.hide_at - now);
            }
            let alpha = ui.animate(
                "sidebar-scroll",
                if active {
                    0.5
                } else if now < self.hide_at {
                    0.3
                } else {
                    0.
                },
            );
            if alpha > 0. {
                let color = ui.theme().foreground.alpha(alpha);
                ui.column()
                    .absolute()
                    .top(space::XXS as f32 + top)
                    .right(space::XXS)
                    .w(space::XS)
                    .h(length)
                    .rounded(space::XXS)
                    .bg(color)
                    .children(|_| {});
            }
        });
    }
}

pub(crate) fn sidebar_count(ui: &mut Ui, count: usize, label: Option<&str>) {
    ui.row()
        .min_w(d::SMALL_CONTROL)
        .pr(d::SIDEBAR_ICON_INSET)
        .justify_end()
        .items_center()
        .children(|ui| {
            ui.text(count)
                .type_style(d::CAPTION)
                .muted()
                .when_some(label, |text, label| text.aria_label(label));
        });
}

fn project_count(ui: &mut Ui, count: usize) {
    sidebar_count(ui, count, Some(&tr!("project-count", count = count)));
}

pub fn space_heading(ui: &mut Ui, name: &str, count: usize) {
    ui.row()
        .w_fill()
        .h(d::SMALL_CONTROL)
        .pl(d::SIDEBAR_ICON_INSET)
        .gap(space::SM)
        .items_center()
        .children(|ui| {
            ui.text(name)
                .type_style(d::CAPTION)
                .font_medium()
                .muted()
                .w_fill()
                .truncate();
            project_count(ui, count);
        });
}

impl Navigation {
    pub fn project_folder(&self, ui: &mut Ui) -> Option<String> {
        match ui.file_dialog_outcome("new-project")? {
            cpui::FileDialogOutcome::Chosen([path]) => Some(path.to_string_lossy().into_owned()),
            cpui::FileDialogOutcome::Unavailable => {
                ui.toast(tr!("project-picker-unavailable"));
                None
            }
            _ => None,
        }
    }

    pub fn add_project(&mut self, ui: &mut Ui, m: &Model) {
        if !m.prefs.host.is_empty() {
            self.edit(
                ui,
                Project {
                    space: m.prefs.workspace.active_space.clone(),
                    color: 1,
                    ..Default::default()
                },
            );
            self.adding_remote = true;
            return;
        }
        let dir = if m.prefs.folder.is_empty() {
            std::env::home_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            m.prefs.folder.clone()
        };
        ui.show_file_dialog(
            "new-project",
            FileDialog::open_folder()
                .title(tr!("select-project-folder"))
                .directory(dir),
        );
    }
    pub fn edit(&mut self, ui: &mut Ui, project: Project) {
        self.adding_remote = false;
        self.editing = project;
        ui.open_dialog("project");
    }
    pub fn space_dialog(&mut self, ui: &mut Ui, original: String) {
        self.original = original.clone();
        self.space_name = original;
        ui.open_dialog("space");
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        width: f32,
        settings: &mut Panel,
        peers: &mut HashMap<String, Model>,
    ) {
        let t = ui.theme();
        if m.prefs.settings.view != View::Bots {
            self.before_bots = m.prefs.settings.view;
        }
        if m.prefs.settings.view != View::Agents {
            self.before_agents = m.prefs.settings.view;
        }
        let follow = std::mem::take(&mut m.reveal_tab);
        if follow {
            self.follow_tab(m);
        }
        let (blocked, has_agents) = std::iter::once(&*m)
            .chain(peers.values().filter(|p| p.online))
            .flat_map(|p| p.summaries.values())
            .fold((0, false), |(blocked, any), s| {
                (
                    blocked + usize::from(s.status == Status::Blocked),
                    any || s.status != Status::Closed,
                )
            });
        let collapsed = m.prefs.collapsed;
        let mut switch = None;
        ui.column().w(width).h_fill().px(space::SM).children(|ui| {
            ui.row()
                .w_fill()
                .h(d::TITLE_BAR)
                .drag_window()
                .justify_end()
                .items_center()
                .children(|ui| {
                    if !collapsed
                        && icon(
                            ui,
                            I::Sidebar,
                            &tr!(
                                "collapse-sidebar-shortcut",
                                key = crate::actions::key(&m.prefs.settings, 2)
                            ),
                        )
                    {
                        m.prefs.collapsed = true;
                        m.prefs.save();
                    }
                });
            if collapsed {
                ui.column()
                    .fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        if icon(ui, I::SidebarCollapsed, tr!("expand-sidebar")) {
                            m.prefs.collapsed = false;
                            m.prefs.save();
                        }
                        if m.prefs.settings.view != View::Agents || has_agents {
                            new_chat_button(ui, m);
                        }
                        let open_agents = if blocked > 0 {
                            ui.button(blocked)
                                .icon(I::Bell)
                                .aria_label(tr!("waiting-blocked", blocked = blocked))
                                .tooltip(tr!("view-chats-needing-attention"))
                                .small()
                                .ghost()
                                .clicked()
                        } else {
                            agents_button(ui, None)
                        };
                        if open_agents {
                            m.prefs.collapsed = false;
                            m.prefs.settings.view = View::Agents;
                            self.set_agent_filter((blocked > 0).then_some(0), blocked > 0);
                            m.prefs.save();
                        }
                        scrolling_list(ui).children(|ui| {
                            for s in m.prefs.workspace.root_projects() {
                                if !m.prefs.workspace.includes(s) {
                                    continue;
                                }
                                let selected = s.folder == m.prefs.workspace.root(&m.prefs.folder);
                                let focus = crate::motion::state(ui, &s.folder, selected);
                                let (_, r) = ui
                                    .row()
                                    .h(d::ROW)
                                    .w_fill()
                                    .justify_center()
                                    .items_center()
                                    .rounded(radius::ROW)
                                    .bg(t.foreground.alpha(0.1 * focus))
                                    .hover(|s| s.bg(t.foreground.alpha(0.05 + 0.05 * focus)))
                                    .children_with_response(|ui| dot(ui, s.color));
                                ui.tooltip(&r, s.name());
                                if selected && follow {
                                    ui.scroll_into_view(&r);
                                }
                                if click(ui, &r) {
                                    switch = Some(s.folder.clone());
                                }
                            }
                        });
                        self.machines.selector(ui, m, peers);
                        settings.sidebar_button(ui);
                    });
                return;
            }
            self.toolbar(ui, m, blocked, has_agents);
            let view = m.prefs.settings.view;
            crate::motion::page(ui, ("sidebar", &m.prefs.host, view))
                .fill()
                .gap(0)
                .children(|ui| self.content(ui, m, peers, view));
            ui.separator();
            ui.row()
                .w_fill()
                .h(d::TITLE_BAR)
                .gap(space::XS)
                .items_center()
                .children(|ui| {
                    self.machines.selector(ui, m, peers);
                    ui.spacer();
                    settings.sidebar_button(ui);
                });
        });
        if let Some(folder) = switch {
            m.prefs.settings.view = View::Spaces;
            m.open_project(folder);
        }
    }

    fn search_control(&mut self, ui: &mut Ui, m: &Model) {
        let tooltip = crate::actions::search_shortcut(&m.prefs.settings)
            .map(|key| tr!("search-shortcut", hint = key.to_string()));
        if crate::sized_icon_button(
            ui,
            I::Search,
            tr!("search"),
            d::SEND_ICON,
            tooltip.as_deref(),
        )
        .clicked()
        {
            self.quick.open(ui);
        }
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        m: &mut Model,
        peers: &mut HashMap<String, Model>,
        view: View,
    ) {
        ui.key(view, |ui| match view {
            View::Spaces => {
                if let Some(folder) = self.spaces(ui, m) {
                    m.open_checkout(folder);
                }
            }
            View::Agents => self.agents(ui, m, peers),
            View::Bots => {
                let follow = self.shown_chat != m.compose_key();
                if follow {
                    m.compose_key().clone_into(&mut self.shown_chat);
                }
                self.bots
                    .show(ui, m, &mut self.open_bots, &mut self.close_agent, follow);
            }
        });
    }

    fn follow_tab(&mut self, m: &mut Model) {
        self.shown_project.clear();
        self.shown_chat.clear();
        let mut expanded = false;
        let target = if m.online
            && m.bots_enabled
            && m.prefs.settings.show_bots
            && let Some(bot) = crate::bot::active_bot(m)
        {
            let group = bot.group.clone();
            expanded = m.prefs.workspace.collapsed_bot_groups.remove(&group);
            View::Bots
        } else if m.prefs.selected.is_empty() {
            View::Spaces
        } else if self.before_bots == View::Agents
            || m.prefs.workspace.get(&m.prefs.folder).is_none()
        {
            View::Agents
        } else {
            View::Spaces
        };
        if target == View::Agents
            && let Some(filter) = self.filter
            && let Some(s) = m.summaries.get(&m.prefs.selected)
            && group(s, &m.prefs) != filter
        {
            self.set_agent_filter(None, false);
        }
        if expanded || target != m.prefs.settings.view {
            m.prefs.settings.view = target;
            m.prefs.save();
        }
    }

    pub fn reveal_selection(&mut self) {
        self.shown_project.clear();
        self.set_agent_filter(None, false);
    }

    fn set_agent_filter(&mut self, filter: Option<usize>, all_pending: bool) {
        self.filter = filter;
        self.all_pending = all_pending;
        self.shown_chat.clear();
        // Filtering should expose every match without losing the full list's folded sections.
        self.folded.retain(|(filter, _)| filter.is_none());
    }

    fn select_view(&mut self, m: &mut Model, view: View) {
        m.prefs.settings.view = view;
        self.reveal_selection();
        m.prefs.collapsed = false;
        m.prefs.save();
    }

    fn primary_view(&self, view: View) -> View {
        if view == View::Agents {
            self.before_agents
        } else {
            view
        }
    }

    pub fn cycle_view(&mut self, m: &mut Model) {
        let next = if self.primary_view(m.prefs.settings.view) == View::Spaces {
            View::Bots
        } else {
            View::Spaces
        };
        self.select_view(m, next);
    }

    fn view_menu(&mut self, ui: &mut Ui, m: &mut Model, icon_only: bool) {
        let view = m.prefs.settings.view;
        let primary = self.primary_view(view);
        let label = if icon_only { "" } else { primary.name() };
        let trigger = Selector::View(primary).button(ui, label, Some(primary.name()));
        if icon_only {
            ui.tooltip(&trigger, primary.name());
        }
        ui.dropdown_menu(&trigger).children(|ui| {
            for item in [View::Spaces, View::Bots] {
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
                        .pl(space::SM)
                        .pr(space::MD)
                        .gap(space::SM)
                        .items_center()
                        .children(|ui| {
                            view_icon(ui, item);
                            ui.text(item.name()).type_style(d::LABEL).w_fill();
                            if current {
                                let color = ui.theme().accent;
                                ui.icon(I::Check).size(d::STATUS_ICON).text_color(color);
                            }
                        });
                    response.clicked()
                });
                if hit && !current {
                    self.select_view(m, item);
                    ui.request_repaint();
                }
            }
        });
    }

    fn toolbar(&mut self, ui: &mut Ui, m: &mut Model, blocked: usize, has_agents: bool) {
        let t = ui.theme();
        let width = ui.available_width();
        let show_alert = blocked > 0 && width >= 240.;
        let room = width
            - if show_alert {
                d::ROW as f32 + space::SM as f32
            } else {
                0.
            };
        ui.row()
            .w_fill()
            .h(d::SIDEBAR_HEADER)
            .items_center()
            .gap(if room < 240. { 0 } else { space::XS })
            .children(|ui| {
                self.view_menu(ui, m, room < 216.);
                if show_alert {
                    let mut warn = t;
                    warn.foreground = ink(ui, 0);
                    warn.spacing = space::XS as f32;
                    if ui.with_theme(warn, |ui| {
                        ui.button(blocked)
                            .icon(I::Bell)
                            .small()
                            .ghost()
                            .aria_label(tr!("waiting-blocked", blocked = blocked))
                            .tooltip(tr!("view-chats-needing-attention"))
                            .clicked()
                    }) {
                        self.select_view(m, View::Agents);
                        self.set_agent_filter(Some(0), true);
                    }
                }
                ui.spacer();
                let back = (m.prefs.settings.view == View::Agents).then_some(self.before_agents);
                if agents_button(ui, back) {
                    self.select_view(m, back.unwrap_or(View::Agents));
                }
                self.search_control(ui, m);
                if m.prefs.settings.view == View::Bots {
                    if m.online
                        && m.bots_enabled
                        && m.prefs.settings.show_bots
                        && !m.bots.is_empty()
                    {
                        if icon(ui, I::Layers, tr!("browse-bot-templates")) {
                            m.bot_pick = Some(crate::bot::Intent::Templates);
                        }
                        if crate::sized_icon_button(ui, I::Plus, tr!("new-bot"), space::XL, None)
                            .clicked()
                        {
                            m.bot_pick = Some(crate::bot::Intent::Edit(Default::default()));
                        }
                    }
                    return;
                }
                if icon(ui, I::FolderPlus, tr!("add-project")) {
                    self.add_project(ui, m);
                }
                if m.prefs.settings.view != View::Agents || has_agents {
                    new_chat_button(ui, m);
                }
            });
    }

    fn spaces(&mut self, ui: &mut Ui, m: &mut Model) -> Option<String> {
        let t = ui.theme();
        let mut activity = SpaceActivity::new(m);
        let current_agent = m
            .summaries
            .get(&m.prefs.selected)
            .filter(|s| s.status != Status::Closed && s.cwd == m.prefs.folder);
        let current_id = current_agent.map_or("", |s| s.id.as_str());
        let follow = self.shown_project != m.prefs.folder || self.shown_chat != current_id;
        if follow {
            self.shown_project.clone_from(&m.prefs.folder);
            current_id.clone_into(&mut self.shown_chat);
        }
        let mut scope = None;
        let mut switch = None;
        let mut command = None;
        let mut hovered_project = None;
        let mut toggle = None;
        let mut checkout = None;
        let w = &m.prefs.workspace;
        let projects = w.visible_projects();
        let active_root = w.root(&m.prefs.folder);
        if follow {
            self.folded_projects.remove(active_root);
            self.folded_projects.remove(&m.prefs.folder);
        }
        // A restored checkout may already have sessions before its first full Git scan.
        let mut children = HashMap::<&str, Vec<_>>::new();
        for (cwd, link) in &w.worktrees {
            children
                .entry(&link.project)
                .or_default()
                .push((cwd, link.tree.as_ref()));
        }
        let nested: HashMap<_, _> = w
            .projects
            .iter()
            .filter(|p| w.worktrees.contains_key(&p.folder))
            .map(|p| (p.folder.as_str(), p))
            .collect();
        ui.row()
            .w_fill()
            .h(d::SIDEBAR_HEADER)
            .items_center()
            .gap(space::XXS)
            .children(|ui| {
                let trigger = Selector::Space.button(ui, w.scope_name(), None);
                ui.dropdown_menu(&trigger).children(|ui| {
                    scope = space_items(ui, m, &activity.levels);
                    ui.menu_separator();
                    if ui.menu_item(tr!("new-space")).icon(I::Plus).clicked() {
                        self.space_dialog(ui, String::new());
                    }
                    if ui.menu_item(tr!("manage-spaces")).icon(I::Layers).clicked() {
                        self.expanded_space = (w.spaces.len() == 1).then(|| w.active_space.clone());
                        ui.open_dialog("space-manager");
                    }
                });

                ui.spacer();
                project_count(ui, projects.len());
            });
        self.project_scroll.show(ui, |ui| {
            if projects.is_empty() {
                let label = w.empty_label();
                ui.column()
                    .w_fill()
                    .pt(space::XL)
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        empty_view_icon(ui, View::Spaces);
                        ui.text(label).type_style(d::LABEL).muted();
                    });
            }
            for section in projects.chunk_by(|a, b| a.space == b.space) {
                if w.all_spaces {
                    space_heading(ui, &section[0].space, section.len());
                }
                let mut was_pinned = false;
                for &project in section {
                    let pinned = w.pinned_projects.contains(&project.folder);
                    if was_pinned && !pinned {
                        ui.row()
                            .w_fill()
                            .py(space::XS)
                            .px(space::SM)
                            .children(|ui| ui.separator());
                    }
                    was_pinned = pinned;
                    let active = project.folder == active_root;
                    let target = &project.folder;
                    let expandable =
                        activity.has_sessions(target) || children.contains_key(target.as_str());
                    let folded = self.folded_projects.contains(target);
                    let selected = target == &m.prefs.folder;
                    let highlight = (active && folded) || (selected && current_agent.is_none());
                    let mut options = |ui: &mut Ui| {
                        if let Some(action) = project_menu(ui, m, project, None, &self.git) {
                            command = Some((action, project.clone(), target.clone()));
                        }
                    };
                    let reveal = selected || self.hovered_project.as_ref() == Some(target);
                    let focus = crate::motion::state(ui, ("project", target), highlight);
                    let (menu_open, r) = ui
                        .row()
                        .w_fill()
                        .h(d::ROW)
                        .gap(space::SM)
                        .items_center()
                        .rounded(radius::ROW)
                        .bg(t.accent.alpha(0.11 * focus))
                        .hover(|s| s.bg(t.accent.alpha(0.06 + 0.07 * focus)))
                        .children_with_response(|ui| {
                            if project_toggle(ui, expandable, folded) {
                                toggle = Some(target);
                            }
                            if m.prefs.settings.colors {
                                ui.icon(if active { I::FolderOpen } else { I::Folder })
                                    .size(d::ICON)
                                    .text_color(color(project.color));
                            } else {
                                ui.icon(I::Folder)
                                    .size(d::ICON)
                                    .text_color(t.muted_foreground);
                            }
                            ui.text(project.name())
                                .type_style(d::LABEL)
                                .w_fill()
                                .truncate()
                                .text_color(if active {
                                    t.foreground
                                } else {
                                    t.foreground.mix(t.background, 0.23)
                                });
                            if pinned {
                                ui.icon(I::Pin)
                                    .size(d::STATUS_ICON)
                                    .text_color(t.muted_foreground);
                            }
                            let menu = row_actions(ui, tr!("project-actions"), reveal);
                            if folded {
                                activity.summary(ui, target);
                            }
                            ui.dropdown_menu(&menu)
                                .side(cpui::Side::Right)
                                .children(&mut options)
                                .is_some()
                        });
                    if r.hovered() || menu_open {
                        hovered_project = Some(target);
                    }
                    ui.context_menu(&r).children(options);
                    if highlight && follow {
                        ui.scroll_into_view(&r);
                    }
                    if click(ui, &r) && toggle.is_none() && !selected {
                        switch = Some(project.folder.clone());
                    }
                    if folded {
                        continue;
                    }
                    activity.rows(ui, m, target, 1, follow, &mut self.close_agent);
                    if let Some(trees) = children.get_mut(project.folder.as_str()) {
                        trees.sort_unstable_by_key(|(cwd, tree)| tree.map_or(*cwd, |t| &t.path));
                        for &(cwd, tree) in trees.iter() {
                            let current = *cwd == m.prefs.folder;
                            let folded = self.folded_projects.contains(cwd);
                            let highlight = current && (folded || current_agent.is_none());
                            let entry = nested.get(cwd.as_str()).copied();
                            let owner = entry.unwrap_or(project);
                            ui.key(cwd, |ui| {
                                let mut menu = |ui: &mut Ui| {
                                    if let Some(action) =
                                        project_menu(ui, m, owner, Some(cwd), &self.git)
                                    {
                                        let target = match action {
                                            ProjectAction::Pin => owner,
                                            _ => project,
                                        };
                                        command = Some((action, target.clone(), cwd.clone()));
                                    }
                                };
                                let reveal = current || self.hovered_project.as_ref() == Some(cwd);
                                let focus = crate::motion::state(ui, "worktree", highlight);
                                let (menu_open, row) = ui
                                    .row()
                                    .w_fill()
                                    .h(d::ROW)
                                    .pl(d::PROJECT_INDENT)
                                    .gap(space::SM)
                                    .items_center()
                                    .rounded(radius::ROW)
                                    .bg(t.accent.alpha(0.11 * focus))
                                    .hover(|s| s.bg(t.accent.alpha(0.06 + 0.07 * focus)))
                                    .children_with_response(|ui| {
                                        activity::draw_guides(ui, 1);
                                        if project_toggle(ui, activity.has_sessions(cwd), folded) {
                                            toggle = Some(cwd);
                                        }
                                        ui.icon(if tree.is_some_and(|t| t.locked) {
                                            I::Lock
                                        } else {
                                            I::GitFork
                                        })
                                        .size(d::ICON)
                                        .text_color(
                                            if current {
                                                t.accent
                                            } else {
                                                t.muted_foreground
                                            },
                                        );
                                        ui.text(crate::folder(tree.map_or(cwd, |t| &t.path)))
                                            .w_fill()
                                            .truncate()
                                            .type_style(d::LABEL)
                                            .text_color(if active {
                                                t.foreground
                                            } else {
                                                t.foreground.mix(t.background, 0.23)
                                            });
                                        if entry.is_some()
                                            && w.pinned_projects.contains(&owner.folder)
                                        {
                                            ui.icon(I::Pin)
                                                .size(d::STATUS_ICON)
                                                .text_color(t.muted_foreground);
                                        }
                                        let more = row_actions(ui, tr!("worktree-actions"), reveal);
                                        if folded {
                                            activity.summary(ui, cwd);
                                        }
                                        ui.dropdown_menu(&more)
                                            .side(cpui::Side::Right)
                                            .children(&mut menu)
                                            .is_some()
                                    });
                                if row.hovered() || menu_open {
                                    hovered_project = Some(cwd);
                                }
                                ui.context_menu(&row).children(menu);
                                if highlight && follow {
                                    ui.scroll_into_view(&row);
                                }
                                if click(ui, &row) && toggle.is_none() && !current {
                                    if let Some(tree) = tree {
                                        checkout = Some(tree.clone());
                                    } else if m.online {
                                        switch = Some(cwd.clone());
                                    }
                                }
                            });
                            if !folded {
                                activity.rows(ui, m, cwd, 2, follow, &mut self.close_agent);
                            }
                        }
                    }
                }
            }
        });
        if let Some(folder) = toggle {
            if !self.folded_projects.remove(folder) {
                self.folded_projects.insert(folder.clone());
            }
            ui.request_repaint();
        }
        if self.hovered_project.as_ref() != hovered_project {
            self.hovered_project = hovered_project.cloned();
            ui.request_repaint();
        }
        let SpaceActivity {
            expand,
            pin,
            select,
            ..
        } = activity;
        if let Some((folder, expanded)) = expand {
            if expanded {
                m.expanded_history.insert(folder);
            } else {
                m.expanded_history.remove(&folder);
            }
        }
        if let Some(id) = pin {
            toggle_agent_pin(&mut m.prefs, id);
        } else if let Some(id) = select {
            if id == m.prefs.selected {
                m.focus = true;
            } else {
                m.select(id);
            }
        }
        if let Some(tree) = checkout {
            self.git.select(ui, m, &tree);
        }
        if let Some((action, project, target)) = command {
            match action {
                ProjectAction::Trees(action) => {
                    self.git.perform(ui, m, project.folder, target, action)
                }
                ProjectAction::Edit => self.edit(ui, project),
                ProjectAction::Move(space) => {
                    m.prefs
                        .update_project(&project.folder, &space, project.color);
                    self.shown_project.clear();
                    m.prefs.save();
                }
                ProjectAction::Remove => {
                    self.editing = project;
                    ui.open_dialog("remove");
                }
                ProjectAction::Pin => {
                    let pins = &mut m.prefs.workspace.pinned_projects;
                    if !pins.remove(&project.folder) {
                        pins.insert(project.folder);
                    }
                    m.prefs.save();
                }
                ProjectAction::New if !m.pending.contains("") => {
                    m.remember_folder(target);
                    m.new_chat();
                }
                ProjectAction::New => {
                    ui.toast(tr!("chat-creation-busy"));
                }
            }
        }
        if let Some(scope) = scope {
            self.shown_project.clear();
            m.switch_space(scope);
        }
        switch
    }

    fn agents(&mut self, ui: &mut Ui, m: &mut Model, peers: &mut HashMap<String, Model>) {
        let t = ui.theme();
        let s = &m.prefs.settings;
        let before = (s.agent_order, s.show_idle, s.show_time);
        let (mut order, mut show_idle, mut show_time) = before;
        let mut rows = m.agents(peers);
        let mut selected = None;
        let mut pin = None;
        let mut counts = [0usize; 5];
        for row in &rows {
            counts[row.level] += 1;
        }
        let total = rows.len();
        if self.all_pending && counts[0] == 0 && m.listings_pending == 0 {
            self.set_agent_filter(None, false);
        }
        let filter = self.filter;
        if let Some(g) = filter {
            rows.retain(|row| row.level == g);
        }
        let mut clear = false;
        ui.row()
            .w_fill()
            .h(d::SIDEBAR_HEADER)
            .items_center()
            .gap(space::XXS)
            .children(|ui| {
                let scope = self.filter.map_or(tr!("all-chats"), |g| groups()[g]);
                let trigger = Selector::Filter.button(ui, scope, None);
                ui.dropdown_menu(&trigger).children(|ui| {
                    if filter_item(
                        ui,
                        tr!("all-chats"),
                        total,
                        tr!("chats"),
                        self.filter.is_none(),
                    ) {
                        self.set_agent_filter(None, false);
                    }
                    ui.menu_separator();
                    for (g, label) in groups().iter().enumerate() {
                        if filter_item(ui, label, counts[g], tr!("chats"), self.filter == Some(g)) {
                            self.set_agent_filter(Some(g), false);
                        }
                    }
                });
                ui.spacer();
                if self.filter.is_some() && icon(ui, I::Close, tr!("clear-status-filter")) {
                    clear = true;
                }
                let options = crate::icon_button(ui, I::Settings, tr!("sort-and-display"));
                ui.dropdown_menu(&options)
                    .side(cpui::Side::Bottom)
                    .align(cpui::Align::Start)
                    .children(|ui| {
                        for (label, icon, mode) in [
                            (tr!("group-by-status"), I::ListTree, AgentOrder::Status),
                            (tr!("group-by-space"), I::Layers, AgentOrder::Space),
                            (tr!("sort-by-recent-activity"), I::Sort, AgentOrder::Recent),
                        ] {
                            if ui
                                .menu_item(label)
                                .icon(icon)
                                .checked(order == mode)
                                .clicked()
                            {
                                order = mode;
                            }
                        }
                        ui.menu_separator();
                        for (label, icon, flag) in [
                            (tr!("show-idle-agents"), I::Circle, &mut show_idle),
                            (tr!("show-last-activity-time"), I::Clock, &mut show_time),
                        ] {
                            if ui.menu_item(label).icon(icon).checked(*flag).clicked() {
                                *flag = !*flag;
                            }
                        }
                    });
            });
        if rows.is_empty() {
            ui.column()
                .fill()
                .justify_center()
                .items_center()
                .gap(space::SM)
                .children(|ui| {
                    empty_view_icon(ui, View::Agents);
                    let text = if !m.online {
                        tr!("host-disconnected")
                    } else if m.listings_pending > 0 {
                        tr!("syncing-chats")
                    } else if filter.is_some() {
                        tr!("no-chats-with-this-status")
                    } else if !s.show_idle {
                        tr!("no-active-chats")
                    } else {
                        tr!("no-open-chats-yet")
                    };
                    ui.text(text).muted().type_style(d::LABEL);
                });
        } else {
            self.agent_scroll.show(ui, |ui| {
                let by_space = s.agent_order == AgentOrder::Space;
                let by_status = s.agent_order == AgentOrder::Status && filter.is_none();
                for section in rows.chunk_by(|a, b| {
                    if by_space {
                        a.space == b.space && a.machine.prefs.host == b.machine.prefs.host
                    } else {
                        !by_status || a.level == b.level
                    }
                }) {
                    if by_space || by_status {
                        let first = &section[0];
                        let group = if by_space {
                            AgentSection::Space(
                                first.machine.prefs.host.clone(),
                                first.space.map(str::to_owned),
                            )
                        } else {
                            AgentSection::Status(first.level)
                        };
                        let key = (filter, group);
                        if self.shown_chat != m.prefs.selected
                            && section.iter().any(|row| {
                                row.machine.prefs.host == m.prefs.host
                                    && row.session.id == m.prefs.selected
                            })
                        {
                            self.folded.remove(&key);
                        }
                        let folded = self.folded.contains(&key);
                        let (_, header) = ui
                            .row()
                            .w_fill()
                            .h(d::ROW)
                            .pl(d::SIDEBAR_ICON_INSET)
                            .gap(space::SM)
                            .items_center()
                            .children_with_response(|ui| {
                                chevron(ui, !folded);
                                let label = match &key.1 {
                                    AgentSection::Status(g) => {
                                        ui.row()
                                            .w(d::ICON)
                                            .justify_center()
                                            .children(|ui| compact_status(ui, *g));
                                        groups()[*g].to_owned()
                                    }
                                    AgentSection::Space(host, name) => {
                                        ui.icon(I::Layers)
                                            .size(d::ICON)
                                            .text_color(t.muted_foreground);
                                        let name = name.as_deref().unwrap_or(tr!("no-space"));
                                        if peers.is_empty() && host.is_empty() {
                                            name.to_owned()
                                        } else {
                                            let host = if host.is_empty() {
                                                tr!("this-computer")
                                            } else {
                                                host
                                            };
                                            format!("{name} · {host}")
                                        }
                                    }
                                };
                                ui.text(label)
                                    .w_fill()
                                    .truncate()
                                    .font_medium()
                                    .type_style(d::CAPTION)
                                    .muted();
                                sidebar_count(ui, section.len(), None);
                            });
                        if click(ui, &header) && !self.folded.remove(&key) {
                            self.folded.insert(key);
                        }
                        if folded {
                            continue;
                        }
                    }
                    for agent in section {
                        let s = agent.session;
                        let p = &agent.machine.prefs;
                        let w = &p.workspace;
                        let active = p.host == m.prefs.host && m.prefs.selected == s.id;
                        let focus = crate::motion::state(ui, ("agent", &p.host, &s.id), active);
                        let pinned = w.pinned.contains(&s.id);
                        let level = agent.level;
                        let host = if p.host.is_empty() {
                            tr!("this-computer")
                        } else {
                            p.host.as_str()
                        };
                        let label = if by_space || (peers.is_empty() && p.host.is_empty()) {
                            w.agent_label(&s.cwd)
                        } else {
                            format!("{host} · {}", w.agent_label(&s.cwd))
                        };
                        let (_, row) = ui
                            .row()
                            .w_fill()
                            .h(d::DETAIL_ROW)
                            .pl(if by_space || by_status {
                                d::SIDEBAR_LABEL_INSET
                            } else {
                                d::SIDEBAR_ICON_INSET
                            })
                            .pr(d::SIDEBAR_ICON_INSET)
                            .items_center()
                            .gap(space::SM)
                            .rounded(radius::ROW)
                            .bg(t.accent.alpha(0.11 * focus))
                            .hover(|x| x.bg(t.accent.alpha(0.06 + 0.05 * focus)))
                            .children_with_response(|ui| {
                                agent::mark(ui, &s.provider);
                                ui.column().w_fill().gap(space::XS).children(|ui| {
                                    {
                                        let title = ui
                                            .text(session_title(s))
                                            .w_fill()
                                            .type_style(d::LABEL)
                                            .truncate();
                                        if active || matches!(level, 0 | 3) {
                                            title.font_medium();
                                        }
                                    }
                                    ui.row().w_fill().items_center().gap(space::XS).children(
                                        |ui| {
                                            if m.prefs.settings.colors
                                                && let Some(project) = w.get(&s.cwd)
                                            {
                                                dot(ui, project.color);
                                            }
                                            ui.text(format!("{} · {}", label, p.agent_name(s)))
                                                .w_fill()
                                                .truncate()
                                                .muted()
                                                .type_style(d::CAPTION);
                                        },
                                    );
                                });
                                if pinned && icon(ui, I::Pin, tr!("unpin")) {
                                    pin = Some((p.host.clone(), s.id.clone()));
                                }
                                ui.column().gap(space::XS).items_end().children(|ui| {
                                    if !by_status {
                                        trailing_status(ui, level);
                                    } else if active {
                                        trailing_icon(ui, I::Check, t.accent);
                                    }
                                    if m.prefs.settings.show_time {
                                        ui.text(age(s.updated_at)).type_style(d::CAPTION).muted();
                                    }
                                });
                            });
                        if agent_menu(ui, &row, agent.machine, s, &mut self.close_agent) {
                            pin = Some((p.host.clone(), s.id.clone()));
                        }
                        if active && self.shown_chat != s.id {
                            self.shown_chat.clone_from(&s.id);
                            ui.scroll_into_view(&row);
                        }
                        if click(ui, &row) {
                            selected = Some((p.host.clone(), s.id.clone()));
                        }
                    }
                }
            });
        }
        if !rows.is_empty() && m.prefs.settings.show_time {
            ui.request_repaint_after(Duration::from_secs(30));
        }
        let display = (order, show_idle, show_time);
        if display != before {
            let s = &mut m.prefs.settings;
            (s.agent_order, s.show_idle, s.show_time) = display;
            self.shown_chat.clear();
            m.prefs.save();
            ui.request_repaint();
        }
        if clear {
            self.set_agent_filter(None, false);
            m.focus = true;
            ui.request_repaint();
        }
        if let Some((host, id)) = pin {
            let prefs = if host == m.prefs.host {
                &mut m.prefs
            } else {
                &mut peers.get_mut(&host).expect("visible peer").prefs
            };
            toggle_agent_pin(prefs, id);
        }
        if let Some((host, id)) = selected {
            if host == m.prefs.host {
                m.select(id);
            } else if !m.pending.contains("")
                && let Some(peer) = peers.get_mut(&host)
            {
                peer.select(id);
                m.next_host = Some(host);
                ui.request_repaint();
            }
        }
    }

    pub fn dialogs(&mut self, ui: &mut Ui, m: &mut Model) {
        ui.dialog("space-manager")
            .title(tr!("manage-spaces"))
            .children(|ui| self.space_manager(ui, m));
        if let Some(folder) = self.project_folder(ui) {
            if let Some(project) = m.prefs.workspace.get(&folder) {
                self.edit(ui, project.clone());
            } else {
                self.edit(
                    ui,
                    Project {
                        folder,
                        space: m.prefs.workspace.active_space.clone(),
                        color: 1 + m.prefs.workspace.projects.len() % 6,
                    },
                );
            }
        }
        let title = if !self.adding_remote && m.prefs.workspace.get(&self.editing.folder).is_some()
        {
            tr!("edit-project")
        } else {
            tr!("add-project")
        };
        ui.dialog("project").title(title).children(|ui| {
            let editor = &mut self.editing;
            let t = ui.theme();
            if self.adding_remote {
                ui.text(format!("SSH · {}", m.prefs.host)).muted();
                ui.text_input(&mut editor.folder)
                    .placeholder(tr!("remote-path-placeholder"))
                    .aria_label(tr!("absolute-remote-path"))
                    .autofocus()
                    .w_fill();
            }
            let remote_path = editor.folder.trim_end_matches('/');
            let folder =
                if self.adding_remote && editor.folder.starts_with('/') && remote_path.is_empty() {
                    "/"
                } else if self.adding_remote {
                    remote_path
                } else {
                    editor.folder.as_str()
                };
            let existing = m.prefs.workspace.get(folder).is_some();
            if !folder.is_empty() {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::MD)
                    .children(|ui| {
                        ui.icon(I::Folder)
                            .size(space::XL)
                            .text_color(color(editor.color));
                        ui.column().w_fill().gap(space::XXS).children(|ui| {
                            ui.text(crate::folder(folder))
                                .type_style(d::CONTROL)
                                .font_medium()
                                .w_fill()
                                .truncate();
                            if !self.adding_remote {
                                ui.text(folder)
                                    .muted()
                                    .selectable()
                                    .w_fill()
                                    .truncate()
                                    .type_style(d::CAPTION);
                            }
                        });
                    });
                if self.adding_remote && existing {
                    ui.text(tr!("project-already-added"))
                        .type_style(d::CAPTION)
                        .text_color(t.warning);
                }
            }
            ui.separator();
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::MD)
                .children(|ui| {
                    ui.text(tr!("space")).type_style(d::LABEL).w_fill();
                    let trigger = ui
                        .button(&editor.space)
                        .icon(I::Layers)
                        .icon_end(I::ChevronDown)
                        .outline()
                        .response();
                    ui.dropdown_menu(&trigger).children(|ui| {
                        for set in &m.prefs.workspace.spaces {
                            if ui
                                .menu_item(set)
                                .icon(if set == &editor.space {
                                    I::Check
                                } else {
                                    I::Layers
                                })
                                .clicked()
                            {
                                editor.space = set.clone();
                            }
                        }
                    });
                });
            ui.row()
                .w_fill()
                .items_center()
                .gap(space::XS)
                .children(|ui| {
                    ui.text(tr!("color")).type_style(d::LABEL).w_fill();
                    for (i, name) in [
                        tr!("slate"),
                        tr!("coral"),
                        tr!("grass"),
                        tr!("apricot"),
                        tr!("sky"),
                        tr!("lavender"),
                        tr!("teal"),
                        tr!("light-gray"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let choose = ui
                            .stack()
                            .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
                            .children(|ui| {
                                let hit = ui
                                    .button("")
                                    .aria_label(tr!("color-swatch", name = *name))
                                    .tooltip(*name)
                                    .small()
                                    .ghost()
                                    .w_fill()
                                    .response();
                                ui.column()
                                    .fill()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .border(
                                        1,
                                        if i == editor.color {
                                            t.foreground
                                        } else if hit.hovered() {
                                            t.border_strong
                                        } else {
                                            t.border.alpha(0.)
                                        },
                                    )
                                    .children(|ui| {
                                        ui.column()
                                            .size(space::XL, space::XL)
                                            .rounded_full()
                                            .bg(color(i))
                                            .children(|_| {});
                                    });
                                hit.clicked()
                            });
                        if choose {
                            editor.color = i;
                        }
                    }
                });
            ui.row()
                .w_fill()
                .gap(space::SM)
                .items_center()
                .children(|ui| {
                    if !self.adding_remote
                        && existing
                        && d::removal(ui, |ui| ui.button(tr!("remove")).outline().clicked())
                    {
                        ui.close_dialog("project");
                        ui.open_dialog("remove");
                    }
                    ui.spacer();
                    if ui.button(tr!("cancel")).ghost().clicked() {
                        ui.close_dialog("project");
                    }
                    if ui
                        .button(tr!("save"))
                        .primary()
                        .disabled(
                            m.pending.contains("")
                                || (self.adding_remote
                                    && (!folder.starts_with('/')
                                        || folder.chars().any(char::is_control)
                                        || existing)),
                        )
                        .clicked()
                    {
                        let w = &mut m.prefs.workspace;
                        let folder = folder.to_owned();
                        if existing {
                            m.prefs.update_project(&folder, &editor.space, editor.color);
                            self.shown_project.clear();
                            m.prefs.save();
                        } else {
                            w.projects.push(Project {
                                folder: folder.clone(),
                                space: editor.space.clone(),
                                color: editor.color,
                            });
                            w.hidden.remove(&folder);
                            m.prefs.settings.view = View::Spaces;
                            m.open_project(folder);
                        }
                        ui.close_dialog("project");
                    }
                });
        });
        ui.dialog("remove")
            .title(tr!("remove-project-confirm", project = self.editing.name()))
            .children(|ui| {
                ui.text(tr!("remove-project-description")).w_fill();
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button(tr!("cancel")).ghost().clicked() {
                            ui.close_dialog("remove");
                        }
                        if d::confirm_removal(ui, tr!("remove-project"), m.pending.contains("")) {
                            let path = &self.editing.folder;
                            let w = &mut m.prefs.workspace;
                            let selected = w.root(&m.prefs.folder) == path;
                            w.last_tree.remove(path);
                            w.worktrees.retain(|_, tree| tree.project != *path);
                            w.projects.retain(|s| s.folder != *path);
                            w.pinned_projects.remove(path);
                            w.hidden.insert(path.clone());
                            w.last_project.retain(|_, folder| folder != path);
                            w.last.remove(path);
                            if selected {
                                let active = if w.all_spaces {
                                    Scope::All
                                } else {
                                    Scope::Space(w.active_space.clone())
                                };
                                m.switch_space(active);
                            }
                            m.prefs.save();
                            ui.close_dialog("remove");
                        }
                    });
            });
        ui.dialog("space")
            .title(if self.original.is_empty() {
                tr!("new-space")
            } else {
                tr!("rename-space")
            })
            .children(|ui| {
                ui.text_input(&mut self.space_name)
                    .aria_label(tr!("space-name"))
                    .autofocus()
                    .w_fill()
                    .placeholder(tr!("space-name"));
                let name = self.space_name.trim().to_string();
                let duplicate = name == all_spaces() || m.prefs.workspace.spaces.contains(&name);
                if duplicate && name != self.original {
                    ui.text(tr!("name-already-in-use")).muted();
                }
                ui.row()
                    .w_fill()
                    .justify_end()
                    .gap(space::SM)
                    .children(|ui| {
                        if ui.button(tr!("cancel")).ghost().clicked() {
                            ui.close_dialog("space");
                        }
                        if ui
                            .button(tr!("save"))
                            .primary()
                            .disabled(name.is_empty() || name.chars().count() > 20 || duplicate)
                            .clicked()
                        {
                            if self.original.is_empty() {
                                m.prefs.workspace.spaces.push(name.clone());
                                m.switch_space(Scope::Space(name));
                            } else {
                                m.prefs.workspace.rename_space(&self.original, &name);
                                m.prefs.save();
                            }
                            ui.close_dialog("space");
                        }
                    });
            });
    }
}

#[derive(Clone, Copy)]
enum TabStatus {
    Live(usize),
    Finished,
    Offline,
    Closed,
    Starting,
}

impl TabStatus {
    fn session(ui: &mut Ui, m: &Model, s: &Summary) -> Self {
        if s.status == Status::Closed {
            return Self::Closed;
        }
        if !m.online {
            return Self::Offline;
        }
        let level = group(s, &m.prefs);
        // The focused chat may mark a reply read in the same frame that it arrives.
        let completed = ui.local_mut(
            ("tab-completed", &s.id),
            || (s.last_completed_seq, None::<Instant>),
            |(seq, at)| {
                if *seq != s.last_completed_seq {
                    *seq = s.last_completed_seq;
                    *at = Some(Instant::now());
                }
                if s.status != Status::Idle {
                    *at = None;
                }
                *at
            },
        );
        if level == 4
            && let Some(left) =
                completed.and_then(|at| Duration::from_secs(2).checked_sub(at.elapsed()))
        {
            ui.request_repaint_after(left);
            return Self::Finished;
        }
        Self::Live(level)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Live(3) => tr!("completed-unread"),
            Self::Live(level) => groups()[level],
            Self::Finished => tr!("completed"),
            Self::Closed => tr!("closed"),
            Self::Offline => tr!("connection-lost"),
            Self::Starting => tr!("creating-chat"),
        }
    }

    fn glyph(self, ui: &mut Ui) {
        let color = ui.theme().muted_foreground;
        match self {
            Self::Live(level) => compact_status(ui, level),
            Self::Starting => compact_status(ui, 1),
            Self::Finished => {
                let green = ink(ui, 3);
                ui.icon(I::Check).size(d::STATUS_ICON).text_color(green);
            }
            Self::Closed | Self::Offline => {
                ui.icon(if matches!(self, Self::Closed) {
                    I::Archive
                } else {
                    I::Unlink
                })
                .size(d::STATUS_ICON)
                .text_color(color);
            }
        }
    }

    fn show(self, ui: &mut Ui) {
        let (_, mark) = ui
            .row()
            .size(d::STATUS_ICON, d::STATUS_ICON)
            .items_center()
            .justify_center()
            .children_with_response(|ui| self.glyph(ui));
        ui.tooltip(&mark, self.label());
    }

    fn close_button(self, ui: &mut Ui, title: &str) -> bool {
        // Keep the glyph centered on the status mark without moving the tab title.
        let inset = (d::SMALL_CONTROL - d::STATUS_ICON) / 2;
        ui.stack()
            .size(d::SMALL_CONTROL, d::SMALL_CONTROL)
            .ml(-inset)
            .mr(-inset)
            .items_center()
            .justify_center()
            .children(|ui| {
                // Keep the button above every status widget, including the spinner.
                let hot = ui.local_mut("hot", || false, |hot| *hot);
                if !hot {
                    self.glyph(ui);
                }
                let hit = ui.key("close", |ui| {
                    ui.button("")
                        .small()
                        .ghost()
                        .w_fill()
                        .aria_label(tr!("close-agent-named", title = title))
                        .aria_description(self.label())
                        .tooltip(tr!("close-agent"))
                        .response()
                });
                let reveal = hit.hovered();
                if reveal {
                    d::overlay_icon(ui, I::Close, d::ICON, ui.theme().foreground);
                }
                if reveal != hot {
                    ui.local_mut("hot", || false, |hot| *hot = reveal);
                    ui.request_repaint();
                }
                hit.clicked()
            })
    }
}

pub fn tabs(ui: &mut Ui, m: &mut Model, closing: &mut close::CloseAgent) -> bool {
    struct Tab<'a> {
        id: &'a str,
        order: TabOrder,
        title: String,
        session: Option<&'a Summary>,
        provider: Option<&'a str>,
    }
    m.ensure_draft();
    let mut close = false;
    let t = ui.theme();
    let mut select = None;
    let mut start = false;
    let first_active = ui
        .row()
        .w_fill()
        .h(d::TITLE_BAR)
        .pt(space::MD)
        .items_center()
        .gap(space::XS)
        .drag_window()
        .children(|ui| {
            if m.prefs.folder.is_empty() && m.prefs.selected.is_empty() {
                return false;
            }
            let sessions = m.summaries.values().filter(|s| {
                s.cwd == m.prefs.folder && (s.status != Status::Closed || s.id == m.prefs.selected)
            });
            let mut tabs = Vec::new();
            if let Some(drafts) = m.draft_tabs.get(&m.prefs.folder) {
                for draft in &drafts.entries {
                    let title = match m
                        .drafts
                        .get(&draft.id)
                        .and_then(|s| s.trim().lines().next())
                    {
                        Some(line) => line.chars().take(60).collect(),
                        None if m.choices.get(&draft.id).is_some_and(|b| !b.id.is_empty()) => {
                            let bot = &m.choices[&draft.id];
                            let kind = if m.home_drafts.contains_key(&draft.id) {
                                tr!("main-chat")
                            } else {
                                tr!("new-task")
                            };
                            format!("{} · {kind}", bot.name)
                        }
                        None if draft.number == 1 => tr!("untitled-chat").into(),
                        None => tr!("draft-number", number = draft.number),
                    };
                    tabs.push(Tab {
                        id: &draft.id,
                        order: draft.order,
                        title,
                        session: None,
                        provider: draft
                            .choice(m)
                            .map(|choice| choice.provider.as_str())
                            .filter(|id| !id.is_empty()),
                    });
                }
            }
            tabs.extend(sessions.map(|s| Tab {
                id: &s.id,
                order: m.session_order(s),
                title: session_title(s).to_owned(),
                session: Some(s),
                provider: Some(&s.provider),
            }));
            tabs.sort_unstable_by_key(|tab| (tab.order, tab.id));
            // Leave space for the new tab button and overflow menu.
            let mut controls = d::SMALL_CONTROL + space::XXL + space::XS;
            if tabs.len() > 1 {
                controls += 2 * d::SMALL_CONTROL + space::SM;
            }
            let available = ui.available_width() - controls as f32;
            let width = available.max(124.);
            let max = (width / 148.).clamp(1., 5.) as usize;
            let slots = tabs.len().clamp(1, max);
            let tab_width = (width / slots as f32).min(216.);
            let active_index = tabs
                .iter()
                .position(|t| t.id == m.compose_key())
                .unwrap_or(0);
            let first = ui.local_mut(
                ("tab-offset", &m.prefs.host, &m.prefs.folder),
                || 0usize,
                |first| {
                    let min = (active_index + 1).saturating_sub(slots);
                    let max = active_index.min(tabs.len().saturating_sub(slots));
                    *first = (*first).clamp(min, max);
                    *first
                },
            );
            for tab in tabs.iter().skip(first).take(slots) {
                let active = m.compose_key() == tab.id;
                ui.key(tab.id, |ui| {
                    let state = tab
                        .session
                        .map(|s| TabStatus::session(ui, m, s))
                        .or_else(|| {
                            (active && m.pending.contains("")).then_some(TabStatus::Starting)
                        });
                    let mut closing_tab = false;
                    let focus = crate::motion::state(ui, "active-tab", active);
                    let (_, r) = ui
                        .row()
                        .w(tab_width)
                        .h(d::NAV_ROW)
                        .rounded_t(radius::ROW)
                        .pl(space::MD)
                        .pr(if tab.session.is_some() {
                            space::SM
                        } else {
                            space::XS
                        })
                        .gap(space::SM)
                        .items_center()
                        .bg(t.background.alpha(focus))
                        .hover(|x| x.bg(t.background.alpha(0.45 + 0.55 * focus)))
                        .children_with_response(|ui| {
                            if let Some(provider) = tab.provider {
                                agent::mark(ui, provider);
                            } else {
                                brand(ui, d::ICON);
                            }
                            ui.text(&tab.title).type_style(d::LABEL).w_fill().truncate();
                            if tab.session.is_some()
                                && m.has_content(tab.id)
                                && !m.pending.contains(tab.id)
                            {
                                ui.icon(I::Edit).size(d::STATUS_ICON).text_color(t.accent);
                            }
                            if let Some(state) = state {
                                if let Some(s) = tab.session
                                    && m.online
                                    && !m.pending.contains(tab.id)
                                    && s.status != Status::Closed
                                {
                                    if state.close_button(ui, &tab.title) {
                                        closing.request(ui, m, s);
                                        closing_tab = true;
                                    }
                                } else {
                                    state.show(ui);
                                }
                            } else if active
                                && (tabs.len() > 1 || m.has_content(tab.id))
                                && icon(ui, I::Close, tr!("close-draft"))
                            {
                                close = true;
                            }
                        });
                    if let Some(s) = tab.session {
                        ui.context_menu(&r).children(|ui| {
                            crate::actions::project_menu(ui, &s.cwd, &m.prefs);
                            ui.menu_separator();
                            closing.menu_item(ui, m, s);
                        });
                    }
                    if !closing_tab && click(ui, &r) && !active {
                        select = Some((tab.id.to_owned(), tab.session.is_none()));
                    }
                });
            }
            if tabs.len() > slots {
                let trigger = ui
                    .button((tabs.len() - slots).to_string())
                    .icon_end(I::ChevronDown)
                    .small()
                    .ghost()
                    .aria_label(tr!("more-tabs"))
                    .tooltip(tr!("more-tabs"))
                    .response();
                ui.dropdown_menu(&trigger).children(|ui| {
                    for (index, tab) in tabs.iter().enumerate() {
                        if (first..first + slots).contains(&index) {
                            continue;
                        }
                        let mark = tab.provider.map_or_else(
                            || I::Edit.into(),
                            |provider| agent::icon(provider, t.is_dark()),
                        );
                        let state = tab.session.map(|s| TabStatus::session(ui, m, s));
                        let hit = ui.stack().w(d::GROUP_MENU_WIDTH).h(d::ROW).children(|ui| {
                            let item = ui
                                .menu_item("")
                                .icon(mark)
                                .aria_label(&tab.title)
                                .aria_description(state.map_or(tr!("draft"), TabStatus::label))
                                .response();
                            ui.row()
                                .fill()
                                .pl(space::SM + d::ICON + space::SM)
                                .pr(space::MD)
                                .gap(space::SM)
                                .items_center()
                                .children(|ui| {
                                    ui.text(&tab.title).type_style(d::LABEL).w_fill().truncate();
                                    if let Some(state) = state {
                                        state.show(ui);
                                    }
                                });
                            item.clicked()
                        });
                        if hit {
                            select = Some((tab.id.to_owned(), tab.session.is_none()));
                        }
                    }
                });
            }
            if icon(
                ui,
                I::Plus,
                &tr!(
                    "new-project-chat-shortcut",
                    key = crate::actions::key(&m.prefs.settings, 0)
                ),
            ) {
                start = true;
            }
            active_index == first
        });
    if (start || close) && m.pending.contains("") {
        ui.toast(tr!("chat-creation-busy"));
    } else if start {
        m.new_chat();
    } else if close {
        if m.has_content(m.compose_key()) {
            ui.open_dialog("discard-draft");
        } else {
            m.discard_draft();
        }
    } else if let Some((id, draft)) = select
        && !m.pending.contains("")
    {
        if draft {
            m.select_draft(&id);
        } else {
            m.select(id);
        }
        m.reveal_tab = true;
        ui.request_repaint();
    }
    first_active
}
