use super::{I, Ui, d, icon};
use cpui_render::{FontFamily, Renderer};
use std::sync::mpsc;

#[derive(Default)]
pub(super) struct Picker {
    loading: Option<mpsc::Receiver<&'static [FontFamily]>>,
    options: Vec<(&'static str, &'static str)>,
}

impl Picker {
    pub(super) fn show(&mut self, ui: &mut Ui, saved: &mut String) {
        if self.options.is_empty() {
            let loading = self.loading.get_or_insert_with(|| {
                let (send, recv) = mpsc::channel();
                let wake = ui.waker();
                std::thread::spawn(move || {
                    let _ = send.send(cpui_render::installed_fonts());
                    wake.wake();
                });
                recv
            });
            let families = match loading.try_recv() {
                Ok(families) => families,
                Err(mpsc::TryRecvError::Empty) => {
                    d::spinner(ui, d::ICON, tr!("loading"));
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => &[],
            };
            self.loading = None;
            self.options.push(("", ""));
            self.options.extend(families.iter().map(|f| {
                let name = f.name.as_str();
                (name, name)
            }));
        }
        self.options[0].1 = tr!("system-font");
        let mut choice = saved.as_str();
        let mut width = (ui.available_width() * 0.52).min(300.);
        if !saved.is_empty() {
            width -= (d::SMALL_CONTROL + d::space::SM) as f32;
        }
        ui.combobox(&mut choice, &self.options)
            .aria_label(tr!("interface-font"))
            .placeholder(tr!("font-unavailable"))
            .w(width);
        if !saved.is_empty() && icon(ui, I::Refresh, tr!("reset-interface-font")) {
            choice = "";
        }
        if choice != saved {
            let fonts = d::fonts(choice);
            if fonts.ui.iter().all(|font| font.check().is_ok()) && apply(ui, &fonts).is_ok() {
                *saved = choice.to_owned();
            } else {
                ui.toast(tr!("font-load-failed"));
            }
        }
    }
}

fn apply(ui: &Ui, fonts: &cpui::FontSet) -> Result<(), cpui_render::Error> {
    // CPUI exposes font replacement on Renderer. Share the windows' font system
    // with a temporary renderer so the new family takes effect without restarting.
    let mut renderer = Renderer::offscreen(1., 1., 1., cpui::Color::hex(0))?;
    renderer.set_font_system(ui.font_system().clone());
    renderer.set_fonts(fonts)
}
