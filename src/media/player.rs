mod stream;

use super::{Kind, Media, file_name};
use cpui::Ui;
use std::sync::mpsc;
use wry::{
    RequestAsyncResponder, WebView, WebViewBuilder,
    http::{Request, Response, header::CONTENT_TYPE},
};

const HOME: &str = if cfg!(windows) {
    "http://helmr-media.localhost/"
} else {
    "helmr-media://localhost/"
};

fn builder(src: &str, kind: Kind, proxy: crate::proxy::Settings) -> WebViewBuilder<'static> {
    let (tag, mime) = match kind {
        Kind::Video(mime) => ("video", mime),
        Kind::Audio(mime) => ("audio", mime),
        Kind::Image => unreachable!(),
    };
    let page = include_str!("player/page.html")
        .replace("__TAG__", tag)
        .replace("__ERROR__", tr!("media-failed"));
    let (tx, rx) = mpsc::sync_channel::<(Request<Vec<u8>>, RequestAsyncResponder)>(8);
    let src = src.to_owned();
    std::thread::spawn(move || {
        let mut source = stream::Source::open(&src, &proxy);
        for (req, reply) in rx {
            reply.respond(
                source
                    .as_mut()
                    .and_then(|s| s.read(&req, mime))
                    .unwrap_or_else(|| error(416)),
            );
        }
    });
    WebViewBuilder::new()
        .with_incognito(true)
        .with_autoplay(true)
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_navigation_handler(|url| url == HOME)
        .with_asynchronous_custom_protocol("helmr-media".into(), move |_, req, reply| {
            match req.uri().path() {
                "/" => reply.respond(
                    Response::builder()
                        .header(CONTENT_TYPE, "text/html; charset=utf-8")
                        .body(page.as_bytes().to_vec())
                        .unwrap(),
                ),
                "/stream" => {
                    if let Err(e) = tx.try_send((req, reply)) {
                        let (mpsc::TrySendError::Full((_, reply))
                        | mpsc::TrySendError::Disconnected((_, reply))) = e;
                        reply.respond(error(503));
                    }
                }
                _ => reply.respond(error(404)),
            }
        })
        .with_url(HOME)
}

fn error(status: u16) -> Response<Vec<u8>> {
    Response::builder().status(status).body(Vec::new()).unwrap()
}

fn dimensions(kind: Kind) -> (i32, i32) {
    if matches!(kind, Kind::Video(_)) {
        (860, 500)
    } else {
        (480, 136)
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) struct Player {
    name: String,
    pending: Option<WebViewBuilder<'static>>,
    view: Option<WebView>,
}

#[cfg(not(target_os = "linux"))]
fn window() -> cpui::Window {
    cpui::Window::named("media-player")
}

#[cfg(not(target_os = "linux"))]
impl Media {
    pub(super) fn play(&mut self, ui: &mut Ui, src: &str, kind: Kind) {
        let name = file_name(src).to_owned();
        let (w, h) = dimensions(kind);
        self.player = Some(Player {
            name: name.clone(),
            pending: Some(builder(src, kind, self.proxy.clone())),
            view: None,
        });
        ui.open_window(
            window(),
            cpui::Options::new(&name)
                .size(w, h)
                .min_size(320, 100)
                .centered()
                .parent(ui.window()),
        );
        ui.waker().wake();
    }

    pub fn close_player(&mut self, id: cpui::Window) {
        if id == window() {
            self.player = None;
        }
    }

    pub fn player_window(&mut self, ui: &mut Ui) -> bool {
        if ui.window() != window() {
            return false;
        }
        let Some(player) = &mut self.player else {
            ui.close_window();
            return true;
        };
        let (width, height) = ui.window_size();
        let scale = ui.scale_factor();
        let bounds = wry::Rect {
            size: wry::dpi::PhysicalSize::new((width * scale) as u32, (height * scale) as u32)
                .into(),
            ..Default::default()
        };
        if let Some(builder) = player.pending.take() {
            ui.set_title(&player.name);
            player.view = builder.with_bounds(bounds).build_as_child(&*ui).ok();
        } else if let Some(view) = &player.view {
            let _ = view.set_bounds(bounds);
        }
        if player.view.is_none() {
            ui.column()
                .fill()
                .justify_center()
                .items_center()
                .children(|ui| {
                    ui.text(tr!("media-failed"));
                });
        }
        true
    }
}

// GTK owns this window so both Wayland and X11 can host the web view.
#[cfg(target_os = "linux")]
pub(super) struct Player {
    window: gtk::Window,
    _view: WebView,
}

#[cfg(target_os = "linux")]
impl Drop for Player {
    fn drop(&mut self) {
        use gtk::prelude::*;
        self.window.close();
    }
}

#[cfg(target_os = "linux")]
impl Media {
    pub(super) fn play(&mut self, ui: &mut Ui, src: &str, kind: Kind) {
        use gtk::prelude::*;
        use wry::WebViewBuilderExtUnix;
        if gtk::init().is_err() {
            ui.toast(tr!("media-failed"));
            return;
        }
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(file_name(src));
        let (w, h) = dimensions(kind);
        window.set_default_size(w, h);
        let Ok(view) = builder(src, kind, self.proxy.clone()).build_gtk(&window) else {
            window.close();
            ui.toast(tr!("media-failed"));
            return;
        };
        window.show_all();
        self.player = Some(Player {
            window,
            _view: view,
        });
        ui.request_repaint();
    }

    pub fn poll_player(&mut self, ui: &mut Ui) {
        use gtk::prelude::*;
        if let Some(player) = &self.player {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
            if player.window.is_visible() {
                ui.request_repaint_after(std::time::Duration::from_millis(16));
            } else {
                self.player = None;
            }
        }
    }
}
