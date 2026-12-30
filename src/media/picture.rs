use super::MAX_BYTES;
use cpui::{Bitmap, Ui};
use image::{
    AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, Limits, codecs::gif::GifDecoder,
    metadata::LoopCount,
};
use std::{
    io::Cursor,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Picture {
    pub poster: Bitmap,
    gif: Option<Arc<[u8]>>,
}

impl From<Bitmap> for Picture {
    fn from(poster: Bitmap) -> Self {
        Self { poster, gif: None }
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(96 * 1024 * 1024);
    limits
}

pub(super) fn decode_base64(data: &str) -> Option<Picture> {
    use base64::Engine;
    if data.len() as u64 > MAX_BYTES.div_ceil(3) * 4 {
        return None;
    }
    decode(
        &base64::engine::general_purpose::STANDARD
            .decode(data)
            .ok()?,
    )
}

pub(super) fn decode(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    if bytes.trim_ascii_start().starts_with(b"<") {
        return crate::markdown::visual::svg_file(bytes).map(Into::into);
    }
    if bytes.starts_with(b"GIF8") {
        let mut decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
        decoder.set_limits(limits()).ok()?;
        let (w, h) = decoder.dimensions();
        if u64::from(w) * u64::from(h) > 8_000_000 {
            return None;
        }
        let frame = decoder.into_frames().next()?.ok()?;
        return Some(Picture {
            poster: bitmap(frame.into_buffer())?,
            gif: Some(bytes.into()),
        });
    }
    if let Ok(format @ (ImageFormat::Bmp | ImageFormat::Ico)) = image::guess_format(bytes) {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits());
        return bitmap(reader.decode().ok()?.into_rgba8()).map(Into::into);
    }
    let size = imagesize::blob_size(bytes).ok()?;
    if size.width.checked_mul(size.height)? > 24_000_000 {
        return None;
    }
    let map = match imagesize::image_type(bytes).ok()? {
        imagesize::ImageType::Png => Bitmap::from_png(bytes),
        imagesize::ImageType::Jpeg => Bitmap::from_jpeg(bytes),
        imagesize::ImageType::Webp => Bitmap::from_webp(bytes),
        _ => return None,
    }
    .ok()?;
    fit(map).map(Into::into)
}

fn bitmap(pixels: image::RgbaImage) -> Option<Bitmap> {
    fit(Bitmap::from_rgba(
        pixels.width(),
        pixels.height(),
        pixels.into_raw(),
    )?)
}

fn fit(map: Bitmap) -> Option<Bitmap> {
    let (width, height) = map.size();
    if width == 0 || height == 0 {
        return None;
    }
    if width.max(height) <= 1440 {
        return Some(map);
    }
    let scale = 1440.0 / width.max(height) as f32;
    let w = (width as f32 * scale).round().max(1.) as usize;
    let h = (height as f32 * scale).round().max(1.) as usize;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let offset = 4 * ((y * height as usize / h) * width as usize + x * width as usize / w);
            out.extend_from_slice(&map.rgba()[offset..offset + 4]);
        }
    }
    Bitmap::from_rgba(w as u32, h as u32, out)
}

// Decode at most one frame ahead. Dropping the visible widget disconnects its worker.
struct Playback {
    frames: mpsc::Receiver<(Bitmap, Duration)>,
    current: Bitmap,
    due: Option<Instant>,
}

impl Playback {
    fn start(data: Arc<[u8]>, poster: Bitmap) -> Self {
        let (tx, frames) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut pass = 0;
            loop {
                let Ok(mut decoder) = GifDecoder::new(Cursor::new(&*data)) else {
                    return;
                };
                if decoder.set_limits(limits()).is_err() {
                    return;
                }
                let repeats = decoder.loop_count();
                let mut count = 0;
                for frame in decoder.into_frames() {
                    let Ok(frame) = frame else { return };
                    let delay = Duration::from(frame.delay()).max(Duration::from_millis(20));
                    let Some(map) = bitmap(frame.into_buffer()) else {
                        return;
                    };
                    if tx.send((map, delay)).is_err() {
                        return;
                    }
                    count += 1;
                }
                pass += 1;
                if count < 2 || matches!(repeats, LoopCount::Finite(n) if pass > n.get()) {
                    return;
                }
            }
        });
        Self {
            frames,
            current: poster,
            due: Some(Instant::now()),
        }
    }

    fn advance(&mut self, playing: bool) -> (Bitmap, Option<Duration>) {
        let now = Instant::now();
        if playing && self.due.is_some_and(|due| due <= now) {
            self.due = match self.frames.try_recv() {
                Ok((frame, delay)) => {
                    self.current = frame;
                    Some(now + delay)
                }
                Err(mpsc::TryRecvError::Empty) => Some(now + Duration::from_millis(12)),
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
        }
        (
            self.current.clone(),
            self.due.map(|due| due.saturating_duration_since(now)),
        )
    }
}

impl Picture {
    pub fn animated(&self) -> bool {
        self.gif.is_some()
    }

    pub fn frame(&self, ui: &mut Ui, playing: bool) -> Bitmap {
        let Some(bytes) = &self.gif else {
            return self.poster.clone();
        };
        let (map, delay) = ui.local_mut(
            ("gif", bytes.as_ptr()),
            || Playback::start(bytes.clone(), self.poster.clone()),
            |state| state.advance(playing),
        );
        if playing && let Some(delay) = delay {
            ui.request_repaint_after(delay);
        }
        map
    }
}
