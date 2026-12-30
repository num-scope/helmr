use super::{Media, Picture};
use crate::{
    I,
    design::{self as d, Typography, space},
    icon,
};
use cpui::{Bitmap, Ui};
pub(crate) const VIEWER: &str = "message-preview";

pub(super) struct Viewer {
    name: String,
    content: Content,
    zoom: f32,
    playing: bool,
}

enum Content {
    Loading(String),
    Ready(Picture),
    Failed,
}

pub(super) fn clicked(ui: &mut Ui, map: &Bitmap, name: &str, w: f32, h: f32) -> bool {
    let (w, h) = (w.max(1.), h.max(1.));
    let (_, response) = ui.row().w(w).h(h).children_with_response(|ui| {
        ui.image(map)
            .size(w, h)
            .alt(name)
            .tooltip(tr!("enlarge-preview"));
    });
    if response.hovered() {
        ui.set_cursor(cpui::CursorIcon::ZoomIn);
    }
    response.clicked()
}

impl Media {
    fn show_picture(&mut self, ui: &mut Ui, name: &str, content: Content) {
        self.viewer = Some(Viewer {
            name: name.to_owned(),
            content,
            zoom: 1.,
            playing: true,
        });
        ui.open_dialog(VIEWER);
    }

    pub(super) fn open_picture(&mut self, ui: &mut Ui, src: &str) {
        if self.cache.get(src).is_some_and(Option::is_none) {
            self.cache.remove(src);
        }
        self.show_picture(ui, super::file_name(src), Content::Loading(src.into()));
    }

    pub(super) fn enlarge(&mut self, ui: &mut Ui, name: &str, picture: Picture) {
        self.show_picture(ui, name, Content::Ready(picture));
    }

    pub fn graphic(&mut self, ui: &mut Ui, name: &str, map: &Bitmap, w: f32, h: f32) {
        if clicked(ui, map, name, w, h) {
            self.enlarge(ui, name, map.clone().into());
        }
    }

    pub fn viewer(&mut self, ui: &mut Ui) {
        let Some(mut view) = self.viewer.take() else {
            return;
        };
        let Viewer {
            name,
            content,
            zoom,
            playing,
        } = &mut view;
        if let Content::Loading(src) = content
            && let Some(result) = self.picture(ui, src)
        {
            *content = result.map_or(Content::Failed, Content::Ready);
        }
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
                        if matches!(content, Content::Ready(p) if p.animated()) {
                            let (glyph, title) = if *playing {
                                (I::Pause, tr!("pause-gif"))
                            } else {
                                (I::Play, tr!("play-gif"))
                            };
                            if icon(ui, glyph, title) {
                                *playing = !*playing;
                            }
                        }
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
                let bitmap = match content {
                    Content::Ready(p) => p.frame(ui, *playing),
                    Content::Loading(_) => return d::spinner(ui, d::ICON, tr!("reading-image")),
                    Content::Failed => {
                        ui.text(tr!("image-preview-failed")).muted();
                        return;
                    }
                };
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
                                ui.image(&bitmap).size(w * scale, h * scale).alt(&*name);
                            });
                    });
                });
            });
        if shown.is_some() {
            self.viewer = Some(view);
        }
    }
}
