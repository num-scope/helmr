use super::{MAX_BYTES, decode};
use cpui::Bitmap;
use std::{net::IpAddr, time::Duration};
use ureq::{
    config::Config,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

// Check the actual connection addresses on each hop, including redirects.
#[derive(Debug)]
struct PublicResolver;

impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        if uri.authority().is_none_or(|a| a.as_str().contains('@')) {
            return Err(ureq::Error::HostNotFound);
        }
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addrs.iter().any(|addr| match addr.ip().to_canonical() {
            IpAddr::V4(ip) => {
                let [a, b, ..] = ip.octets();
                a == 0
                    || a >= 224
                    || ip.is_private()
                    || ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_documentation()
                    || (a == 100 && (64..128).contains(&b))
                    || (a == 198 && (18..=19).contains(&b))
            }
            IpAddr::V6(ip) => ip.segments()[0] & 0xe000 != 0x2000,
        }) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addrs)
    }
}

pub(super) fn load(url: &str) -> Option<Bitmap> {
    let config = Config::builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(url.starts_with("https://"))
        .max_redirects(3)
        .proxy(None)
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), PublicResolver);
    let mut response = agent
        .get(url)
        .header("Accept", "image/png,image/jpeg,image/webp,image/svg+xml")
        .call()
        .ok()?;
    let svg = response.body().mime_type() == Some("image/svg+xml");
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    if svg {
        crate::markdown::visual::svg_file(&bytes)
    } else {
        decode(&bytes)
    }
}
