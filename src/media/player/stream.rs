// A player can read only the file selected by the user. The request URI is never
// interpreted as a path or a network destination.
use super::super::{http, remote};
use http_range::HttpRange;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use wry::http::{Method, Request, Response, header::*};

const CHUNK: u64 = 2 * 1024 * 1024;

pub(super) enum Source {
    Local(File),
    Online {
        agent: ureq::Agent,
        url: String,
        total: u64,
        offset: u64,
        buffer: Vec<u8>,
    },
}

impl Source {
    pub fn open(src: &str, proxy: &crate::proxy::Settings) -> Option<Self> {
        if http(src) {
            Self::fetch(remote::agent(src, proxy)?, src, 0)
        } else {
            let path = Path::new(src);
            if !path.is_absolute() || !path.is_file() {
                return None;
            }
            Some(Self::Local(File::open(path).ok()?))
        }
    }

    // WebKit often asks for individual samples. Reuse one contiguous block across requests.
    fn fetch(agent: ureq::Agent, url: &str, offset: u64) -> Option<Self> {
        let last = offset.saturating_add(CHUNK - 1);
        let mut data = agent
            .get(url)
            .header("Accept-Encoding", "identity")
            .header("Range", format!("bytes={offset}-{last}"))
            .call()
            .ok()?;
        match data.status().as_u16() {
            206 => {
                let header = data.headers().get(CONTENT_RANGE)?.to_str().ok()?;
                let (span, total) = header.strip_prefix("bytes ")?.split_once('/')?;
                let (start, end) = span.split_once('-')?;
                let total = total.parse::<u64>().ok()?;
                let end = end.parse::<u64>().ok()?;
                if start.parse::<u64>().ok()? != offset
                    || !(offset..=last).contains(&end)
                    || end >= total
                {
                    return None;
                }
                let mut buffer = vec![0; (end - offset + 1) as usize];
                data.body_mut().as_reader().read_exact(&mut buffer).ok()?;
                Some(Self::Online {
                    agent,
                    url: url.into(),
                    total,
                    offset,
                    buffer,
                })
            }
            200 if offset == 0 => {
                // Servers without range support get a bounded, auto-deleted seekable file.
                const LIMIT: u64 = 256 * 1024 * 1024;
                let mut file = tempfile::tempfile().ok()?;
                let size =
                    std::io::copy(&mut data.body_mut().as_reader().take(LIMIT + 1), &mut file)
                        .ok()?;
                (size <= LIMIT).then_some(Self::Local(file))
            }
            _ => None,
        }
    }

    pub fn read(&mut self, req: &Request<Vec<u8>>, mime: &str) -> Option<Response<Vec<u8>>> {
        let range = req.headers().get(RANGE);
        let len = match self {
            Self::Local(file) => file.metadata().ok()?.len(),
            Self::Online { total, .. } => *total,
        };
        let mut response = Response::builder()
            .header(CONTENT_TYPE, mime)
            .header(CACHE_CONTROL, "no-store")
            .header(X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(ACCEPT_RANGES, "bytes");
        if req.method() == Method::HEAD {
            return response.header(CONTENT_LENGTH, len).body(Vec::new()).ok();
        }
        let (start, length) = if let Some(header) = range {
            let ranges = HttpRange::parse_bytes(header.as_bytes(), len).ok()?;
            let [range] = ranges.as_slice() else {
                return None;
            };
            (range.start, range.length)
        } else {
            (0, len)
        };
        if length == 0 {
            return None;
        }
        let size = length.min(CHUNK);
        let bytes = match self {
            Self::Local(file) => {
                file.seek(SeekFrom::Start(start)).ok()?;
                let mut bytes = vec![0; size as usize];
                file.read_exact(&mut bytes).ok()?;
                bytes
            }
            Self::Online {
                agent,
                url,
                offset,
                buffer,
                ..
            } => {
                if start < *offset || start - *offset >= buffer.len() as u64 {
                    let next = Self::fetch(agent.clone(), url, start)?;
                    if !matches!(&next, Self::Online { total, .. } if *total == len) {
                        return None;
                    }
                    *self = next;
                }
                let Self::Online { offset, buffer, .. } = self else {
                    return None;
                };
                let from = (start - *offset) as usize;
                buffer[from..(from + size as usize).min(buffer.len())].to_vec()
            }
        };
        let size = bytes.len() as u64;
        if range.is_some() || size < len {
            response = response.status(206).header(
                CONTENT_RANGE,
                format!("bytes {start}-{}/{len}", start + size - 1),
            );
        }
        response.header(CONTENT_LENGTH, size).body(bytes).ok()
    }
}

#[test]
fn seeks_are_bounded_and_use_the_selected_file_only() {
    use std::io::Write;
    let mut file = tempfile::tempfile().unwrap();
    file.seek(SeekFrom::Start(CHUNK)).unwrap();
    file.write_all(b"tail").unwrap();
    let mut source = Source::Local(file);
    let mut read = |range: &str| {
        let req = Request::builder()
            .uri("/stream")
            .header(RANGE, range)
            .body(vec![])
            .unwrap();
        source.read(&req, "video/mp4")
    };
    assert_eq!(read("bytes=0-").unwrap().body().len(), CHUNK as usize);
    let tail = read("bytes=-4").unwrap();
    assert_eq!(tail.status(), 206);
    assert_eq!(tail.body(), b"tail");
    assert_eq!(
        tail.headers()[CONTENT_RANGE],
        format!("bytes {CHUNK}-{}/{}", CHUNK + 3, CHUNK + 4)
    );
    assert!(read("bytes=99999999-").is_none());
}
