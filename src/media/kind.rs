use super::http;
use crate::I;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Image,
    Audio(&'static str),
    Video(&'static str),
}

impl Kind {
    // Local paths are already decoded by Media::local. URL parameters are not file names.
    pub fn of(src: &str) -> Option<Self> {
        if http(src) {
            let url = url::Url::parse(src).ok()?;
            return Self::path(
                &percent_encoding::percent_decode_str(url.path())
                    .decode_utf8()
                    .ok()?,
            );
        }
        Self::path(src)
    }

    fn path(path: &str) -> Option<Self> {
        let ext = Path::new(path).extension()?.to_str()?;
        Some(match ext.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" | "bmp" | "ico" => Self::Image,
            "mp3" => Self::Audio("audio/mpeg"),
            "wav" | "wave" => Self::Audio("audio/wav"),
            "m4a" | "m4b" => Self::Audio("audio/mp4"),
            "aac" => Self::Audio("audio/aac"),
            "ogg" | "oga" | "opus" => Self::Audio("audio/ogg"),
            "flac" => Self::Audio("audio/flac"),
            "weba" => Self::Audio("audio/webm"),
            "aif" | "aiff" => Self::Audio("audio/aiff"),
            "mp4" | "m4v" => Self::Video("video/mp4"),
            "mov" => Self::Video("video/quicktime"),
            "webm" => Self::Video("video/webm"),
            "ogv" => Self::Video("video/ogg"),
            "mkv" => Self::Video("video/x-matroska"),
            "avi" => Self::Video("video/x-msvideo"),
            "mpg" | "mpeg" => Self::Video("video/mpeg"),
            _ => return None,
        })
    }

    pub fn icon(self) -> I {
        match self {
            Self::Image => I::Image,
            Self::Audio(_) => I::FileAudio,
            Self::Video(_) => I::FileVideo,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => tr!("preview-image"),
            Self::Audio(_) => tr!("play-audio"),
            Self::Video(_) => tr!("play-video"),
        }
    }
}
