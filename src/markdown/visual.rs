//! Render untrusted diagrams off the UI thread. No browser, file or network resources.
use cpui::{Bitmap, Ui};
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, LazyLock, OnceLock, Weak, mpsc};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) enum Kind {
    Mermaid,
    Svg,
    Math { display: bool },
}

#[derive(Clone)]
pub(super) struct Graphic {
    pub bitmap: Bitmap,
    pub width: f32,
    pub height: f32,
}

type Output = OnceLock<Option<Graphic>>;

pub(super) enum Preview {
    Pending,
    Ready(Graphic),
    Unavailable,
}

struct Request {
    kind: Kind,
    source: String,
    dark: bool,
    size: i32,
    output: Weak<Output>,
    wake: cpui::Waker,
}

// A single bounded queue also limits simultaneous layouts across long replies.
static WORKER: LazyLock<mpsc::SyncSender<Request>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::sync_channel::<Request>(16);
    let _ = std::thread::Builder::new()
        .name("helmr-markdown".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            for req in rx {
                if let Some(output) = req.output.upgrade() {
                    let result = std::panic::catch_unwind(|| {
                        render(req.kind, &req.source, req.dark, req.size)
                    })
                    .ok()
                    .flatten();
                    let _ = output.set(result);
                    req.wake.wake();
                }
            }
        });
    tx
});

pub(super) fn request(ui: &mut Ui, kind: Kind, source: &str, size: i32) -> Preview {
    if source.len() > limit(kind) {
        return Preview::Unavailable;
    }
    let dark = ui.theme().is_dark();
    let wake = ui.waker();
    let preview = ui.local_mut(
        ("graphic", kind, source, size, dark),
        || None::<Arc<Output>>,
        |slot| {
            if slot.is_none() {
                let output = Arc::new(Output::new());
                match WORKER.try_send(Request {
                    kind,
                    source: source.into(),
                    size,
                    dark,
                    wake,
                    output: Arc::downgrade(&output),
                }) {
                    Ok(()) => *slot = Some(output),
                    Err(mpsc::TrySendError::Full(_)) => return Preview::Pending,
                    Err(_) => return Preview::Unavailable,
                }
            }
            match slot.as_ref().and_then(|s| s.get()) {
                Some(Some(graphic)) => Preview::Ready(graphic.clone()),
                Some(None) => Preview::Unavailable,
                None => Preview::Pending,
            }
        },
    );
    if matches!(preview, Preview::Pending) {
        ui.request_repaint_after(std::time::Duration::from_millis(100));
    }
    preview
}

fn limit(kind: Kind) -> usize {
    match kind {
        Kind::Math { .. } => 4096,
        Kind::Mermaid => 24 * 1024,
        Kind::Svg => 512 * 1024,
    }
}

fn render(kind: Kind, source: &str, dark: bool, size: i32) -> Option<Graphic> {
    if source.trim().is_empty() || source.len() > limit(kind) {
        return None;
    }
    let svg = match kind {
        Kind::Math { display } => {
            let options = mathra::Options {
                display,
                strict: true,
                ..Default::default()
            };
            let formula = mathra::convert(source.trim(), &options).ok()?;
            formula
                .svg
                .replace("currentColor", if dark { "#edeef1" } else { "#24262b" })
        }
        Kind::Mermaid => {
            if source.lines().count() > 300 || source.matches(['>', '<']).count() > 400 {
                return None;
            }
            let mut options = mermaid_rs_renderer::RenderOptions::modern();
            if dark {
                options.theme = mermaid_rs_renderer::Theme::dark();
                options.theme.primary_color = "#303344".into();
                options.theme.primary_border_color = "#8988b7".into();
                options.theme.line_color = "#abaec2".into();
                options.theme.sequence_actor_fill = options.theme.primary_color.clone();
                options.theme.sequence_actor_border = options.theme.primary_border_color.clone();
            }
            options.theme.background = "transparent".into();
            options.theme.edge_label_background = "transparent".into();
            mermaid_rs_renderer::render_with_options(source, options).ok()?
        }
        Kind::Svg => source.to_owned(),
    };
    rasterize(&svg, size)
}

pub(crate) fn svg_file(bytes: &[u8]) -> Option<Bitmap> {
    if bytes.len() > limit(Kind::Svg) {
        return None;
    }
    Some(rasterize(std::str::from_utf8(bytes).ok()?, 14)?.bitmap)
}

fn rasterize(svg: &str, size: i32) -> Option<Graphic> {
    use usvg::roxmltree::{Document, ParsingOptions};
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        for family in ["Arial", "DejaVu Sans", "Liberation Sans", "Noto Sans"] {
            let found = fonts
                .faces()
                .any(|f| f.families.iter().any(|(n, _)| n == family));
            if found {
                fonts.set_sans_serif_family(family);
                break;
            }
        }
        Arc::new(fonts)
    });
    let doc = Document::parse_with_options(
        svg,
        ParsingOptions {
            nodes_limit: 16000,
            allow_dtd: false,
            ..Default::default()
        },
    )
    .ok()?;
    let mut text = false;
    for node in doc.descendants().filter(|n| n.is_element()) {
        if node.ancestors().take(65).count() > 64 {
            return None;
        }
        match node.tag_name().name() {
            "text" => text = true,
            "script" | "foreignObject" | "feImage" => return None,
            _ => {}
        }
    }
    let mut options = usvg::Options {
        font_size: size as f32,
        font_family: "sans-serif".into(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    if text {
        options.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_xmltree(&doc, &options).ok()?;
    if tree.root().children().is_empty() {
        return None;
    }
    let (width, height) = (tree.size().width(), tree.size().height());
    let scale = (2048. / width.max(height)).min(2.);
    let w = (width * scale).ceil() as u32;
    let h = (height * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia stores premultiplied RGBA, CPUi expects straight alpha.
    for p in pixmap.data_mut().chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(Graphic {
        bitmap: Bitmap::from_rgba(w, h, pixmap.take())?,
        width,
        height,
    })
}

#[test]
fn renders_diagrams_and_math_without_external_svg_resources() {
    for (kind, source) in [
        (Kind::Math { display: true }, r"\int_0^1 \frac{x}{2}\,dx"),
        (Kind::Mermaid, "flowchart LR\nA --> B"),
        (
            Kind::Svg,
            r#"<svg width="40" height="20" xmlns="http://www.w3.org/2000/svg"><rect width="40" height="20"/></svg>"#,
        ),
    ] {
        let g = render(kind, source, true, 14).unwrap();
        assert!(g.bitmap.rgba().chunks_exact(4).any(|p| p[3] != 0));
    }
    let external = r#"<svg width="100" height="100" xmlns="http://www.w3.org/2000/svg"><image href="file:///image.png" width="100" height="100"/></svg>"#;
    assert!(render(Kind::Svg, external, false, 14).is_none());
}
