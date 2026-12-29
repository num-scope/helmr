use super::Media;
use crate::{
    I,
    design::{self as d, Typography, space},
    icon,
};
use cpui::{Bitmap, Ui};
pub(crate) const VIEWER: &str = "message-preview";

pub(super) struct Viewer {
    name: String,
    bitmap: Bitmap,
    zoom: f32,
}

impl Media {
    pub fn enlarge(&mut self, ui: &mut Ui, name: &str, bitmap: &Bitmap) {
        self.viewer = Some(Viewer {
            name: name.to_owned(),
            bitmap: bitmap.clone(),
            zoom: 1.,
        });
        ui.open_dialog(VIEWER);
    }

    pub fn viewer(&mut self, ui: &mut Ui) {
        let Some(Viewer { name, bitmap, zoom }) = &mut self.viewer else {
            return;
        };
        let (width, height) = ui.window_size();
        let shown = ui
            .sheet(VIEWER)
            .side(cpui::Side::Bottom)
            .size((height - 32.).max(1.))
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(space::SM)
                    .children(|ui| {
                        ui.text(&*name)
                            .type_style(d::SECTION)
                            .font_semibold()
                            .w_fill()
                            .truncate();
                        if icon(ui, I::ZoomOut, tr!("zoom-out")) {
                            *zoom = (*zoom / 1.25).max(0.25);
                        }
                        if ui
                            .button(format!("{:.0}%", *zoom * 100.))
                            .small()
                            .ghost()
                            .tooltip(tr!("fit-to-window"))
                            .clicked()
                        {
                            *zoom = 1.;
                        }
                        if icon(ui, I::ZoomIn, tr!("zoom-in")) {
                            *zoom = (*zoom * 1.25).min(8.);
                        }
                        if icon(ui, I::Close, tr!("close-preview")) {
                            ui.close_dialog(VIEWER);
                        }
                    });
                ui.separator();
                let (w, h) = bitmap.size();
                let (w, h) = (w as f32, h as f32);
                let fit = (ui.available_width().max(1.) / w).min((height - 152.).max(1.) / h);
                let scale = fit * *zoom;
                ui.scroll().fill().children(|ui| {
                    ui.scroll().flex_row().w_fill().children(|ui| {
                        let canvas_width = (w * scale).max(ui.available_width().min(width));
                        ui.row()
                            .w(canvas_width)
                            .min_h((height - 128.).max(1.))
                            .items_center()
                            .justify_center()
                            .children(|ui| {
                                ui.image(bitmap).size(w * scale, h * scale).alt(&*name);
                            });
                    });
                });
            });
        if shown.is_none() {
            self.viewer = None;
        }
    }
}
