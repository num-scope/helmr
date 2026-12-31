use super::Span;
use unicode_segmentation::UnicodeSegmentation;
use url::{Position, Url};

const GLOBE: char = '\u{fedcf}';

pub(super) fn span(target: &str, style: &Span) -> Span {
    let (icon, text) = label(target).unzip();
    Span {
        text: text.unwrap_or_else(|| target.to_owned()),
        link: Some(target.to_owned()),
        icon,
        ..style.clone()
    }
}

// Use only the parsed host for branding. Never request a page or favicon from chat.
fn label(target: &str) -> Option<(char, String)> {
    let url = Url::parse(target).ok()?;
    let host = url.host_str()?;
    if !url.username().is_empty()
        || url.password().is_some()
        || target.contains('\\')
        || target.contains(char::is_control)
        || crate::media::code_location(target)
    {
        return None;
    }
    let site = if url.port().is_some() {
        &url[Position::BeforeHost..Position::AfterPort]
    } else {
        host.strip_prefix("www.").unwrap_or(host)
    };
    let path = url.path().trim_matches('/');
    let last = path.rsplit('/').next()?;
    let short = |s: &str| {
        let s = percent_encoding::percent_decode_str(s).decode_utf8_lossy();
        if let Some((i, _)) = s.grapheme_indices(true).nth(32) {
            format!("{}…", &s[..i])
        } else {
            s.into_owned()
        }
    };
    let at = |name: &str, slug: &str| {
        if slug.is_empty() {
            name.to_owned()
        } else {
            format!("{name} · {}", short(slug))
        }
    };
    // Remix Icon 4.6, shifted into supplementary private use to avoid system fonts.
    let (icon, name) = match site {
        "github.com" | "gitlab.com" => {
            let (icon, name) = if site == "github.com" {
                ('\u{fedca}', "GitHub")
            } else {
                ('\u{fedcc}', "GitLab")
            };
            let (repo, route) = if site == "gitlab.com" {
                path.split_once("/-/").unwrap_or((path, ""))
            } else {
                let boundary = path
                    .match_indices('/')
                    .nth(1)
                    .map_or(path.len(), |(i, _)| i);
                (&path[..boundary], path[boundary..].trim_start_matches('/'))
            };
            let (kind, rest) = route.split_once('/').unwrap_or((route, ""));
            let id = rest.split('/').next()?;
            let number = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
            let title = match kind {
                "issues" if number => format!("{} #{}", short(repo), short(id)),
                "pull" if number => format!("{} PR #{}", short(repo), short(id)),
                "merge_requests" if number => format!("{} !{}", short(repo), short(id)),
                "commit" if !id.is_empty() => {
                    format!(
                        "{} @{}",
                        short(repo),
                        id.chars().take(7).collect::<String>()
                    )
                }
                "blob" | "tree" | "releases" => at(&short(repo), last),
                _ if path.is_empty() => name.to_owned(),
                _ => short(path),
            };
            (icon, title)
        }
        "youtube.com" | "m.youtube.com" | "youtu.be" => {
            let video = url.query_pairs().find(|(key, _)| key == "v");
            (
                '\u{ff2d4}',
                at("YouTube", video.as_ref().map_or(last, |(_, v)| v)),
            )
        }
        "bilibili.com" | "m.bilibili.com" | "b23.tv" => ('\u{feabf}', at("Bilibili", last)),
        "x.com" | "twitter.com" => {
            let name = match path.split_once("/status/") {
                Some((user, id)) => format!("@{user} · {id}"),
                None if path.is_empty() => "X".to_owned(),
                None => format!("@{path}"),
            };
            ('\u{ff3e6}', short(&name))
        }
        "npmjs.com" => (
            '\u{fef9d}',
            at("npm", path.strip_prefix("package/").unwrap_or(path)),
        ),
        "stackoverflow.com" => ('\u{ff182}', at("Stack Overflow", last)),
        "reddit.com" => ('\u{ff061}', at("Reddit", last)),
        "zhihu.com" | "zhuanlan.zhihu.com" => ('\u{ff2d8}', at("知乎", last)),
        "mp.weixin.qq.com" => ('\u{ff2b5}', at("微信", last)),
        "figma.com" => ('\u{ff5e7}', at("Figma", last)),
        "notion.so" => ('\u{ff348}', at("Notion", last)),
        "discord.com" | "discord.gg" => ('\u{fec37}', at("Discord", last)),
        "t.me" => ('\u{ff1ef}', at("Telegram", last)),
        _ => {
            let icon = match site {
                "openai.com" | "platform.openai.com" | "chatgpt.com" => '\u{ff34a}',
                "claude.ai" | "docs.claude.com" => '\u{ff5b2}',
                "google.com" | "docs.google.com" | "drive.google.com" => '\u{fedd4}',
                "apple.com" | "developer.apple.com" => '\u{fea3f}',
                "microsoft.com" | "learn.microsoft.com" => '\u{fef57}',
                _ => GLOBE,
            };
            let name = if path.is_empty() {
                site.to_owned()
            } else if path.contains('/') {
                format!("{site}/…/{}", short(last))
            } else {
                format!("{site}/{}", short(last))
            };
            (icon, name)
        }
    };
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return None;
    }
    Some((icon, name))
}
