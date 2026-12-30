use super::{MAX_BYTES, Picture, decode};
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
        // Only the connector's own proxy URI may resolve to a local address.
        // A target or redirect can have identical text, but is a different URI.
        if config.proxy().is_some_and(|p| std::ptr::eq(p.uri(), uri)) {
            return DefaultResolver::default().resolve(uri, config, timeout);
        }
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

pub(super) fn agent(url: &str, proxy: &crate::proxy::Settings) -> Option<ureq::Agent> {
    let config = Config::builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(url.starts_with("https://"))
        .max_redirects(3)
        .proxy(proxy.resolve(url, true).ok()?)
        .build();
    Some(ureq::Agent::with_parts(
        config,
        DefaultConnector::default(),
        PublicResolver,
    ))
}

pub(super) fn load(url: &str, proxy: &crate::proxy::Settings) -> Option<Picture> {
    let mut response = agent(url, proxy)?
        .get(url)
        .header(
            "Accept",
            "image/png,image/jpeg,image/webp,image/svg+xml,image/gif,image/bmp,image/x-icon",
        )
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
        crate::markdown::visual::svg_file(&bytes).map(Into::into)
    } else {
        decode(&bytes)
    }
}

#[test]
fn local_image_proxy_cannot_be_used_as_an_image_target() {
    use crate::proxy::{Mode, Settings};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}/", listener.local_addr().unwrap());
    let settings = Settings {
        mode: Mode::Custom,
        server: server.clone(),
        ..Default::default()
    };
    let url = "http://93.184.216.34/image.png";
    let config = Config::builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(settings.resolve(url, true).unwrap())
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), PublicResolver);
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(&socket).lines();
        assert_eq!(
            lines.next().unwrap().unwrap(),
            "CONNECT 93.184.216.34:80 HTTP/1.1"
        );
        while !lines.next().unwrap().unwrap().is_empty() {}
        socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
        let mut lines = BufReader::new(&socket).lines();
        while !lines.next().unwrap().unwrap().is_empty() {}
        write!(
            socket,
            "HTTP/1.1 302 Found\r\nLocation: {server}\r\nContent-Length: 0\r\n\r\n"
        )
        .unwrap();
    });
    assert!(matches!(
        agent.get(url).call(),
        Err(ureq::Error::HostNotFound)
    ));
    worker.join().unwrap();
}
