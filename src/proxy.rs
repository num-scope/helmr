use serde::{Deserialize, Serialize};
use ureq::{Proxy, ProxyBuilder, ProxyProtocol};

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    System,
    Direct,
    Custom,
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub server: String,
    pub auth: bool,
    pub username: String,
}

type Result<T> = std::result::Result<T, &'static str>;

impl Settings {
    pub fn has_password_for(&self, draft: &Self) -> bool {
        self.auth && self.server == draft.server.trim() && self.username == draft.username
    }

    fn credential(&self) -> Result<keyring::Entry> {
        let account = format!("{}@{}", self.username, self.server);
        keyring::Entry::new("Helmr Proxy", &account).map_err(|_| tr!("proxy-keyring-error"))
    }

    fn custom(&self, password: Option<&str>) -> Result<ProxyBuilder> {
        let invalid = tr!("proxy-invalid-server");
        let server = self.server.trim();
        let (scheme, address) = server.split_once("://").unwrap_or(("http", server));
        let address = address.strip_suffix('/').unwrap_or(address);
        if address.is_empty()
            || address.ends_with(':')
            || address.contains(['/', '@', '?', '#', '\\'])
            || server.chars().any(char::is_whitespace)
        {
            return Err(invalid);
        }
        let url = url::Url::parse(&format!("{scheme}://{address}")).map_err(|_| invalid)?;
        let protocol = match url.scheme() {
            "http" => ProxyProtocol::Http,
            "https" => ProxyProtocol::Https,
            "socks5" => ProxyProtocol::Socks5,
            "socks5h" => ProxyProtocol::Socks5h,
            _ => return Err(invalid),
        };
        let mut builder = Proxy::builder(protocol).host(url.host_str().ok_or(invalid)?);
        if let Some(port) = url.port() {
            if port == 0 {
                return Err(invalid);
            }
            builder = builder.port(port);
        }
        if self.auth {
            if self.username.trim().is_empty() || self.username.contains(':') {
                return Err(tr!("proxy-invalid-username"));
            }
            let stored;
            let password = match password {
                Some("") => return Err(tr!("proxy-password-required")),
                Some(value) => value,
                None => {
                    stored = self
                        .credential()?
                        .get_password()
                        .map_err(|_| tr!("proxy-keyring-error"))?;
                    &stored
                }
            };
            builder = builder.username(&self.username).password(password);
        }
        Ok(builder)
    }

    pub fn save(&mut self, mut draft: Self, password: &str) -> Result<()> {
        if draft.mode != Mode::Custom {
            self.mode = draft.mode;
            return Ok(());
        }
        draft.server = draft.server.trim().to_owned();
        let reuse = self.has_password_for(&draft);
        draft
            .custom((!reuse || !password.is_empty()).then_some(password))?
            .build()
            .map_err(|_| tr!("proxy-invalid-server"))?;
        if draft.auth && !password.is_empty() {
            draft
                .credential()?
                .set_password(password)
                .map_err(|_| tr!("proxy-keyring-error"))?;
        }
        if self.auth
            && (!draft.auth || !reuse)
            && let Ok(entry) = self.credential()
        {
            let _ = entry.delete_credential();
        }
        if !draft.auth {
            draft.username.clear();
        }
        *self = draft;
        Ok(())
    }

    pub fn resolve(&self, url: &str, for_image: bool) -> Result<Option<Proxy>> {
        let builder = match self.mode {
            Mode::Direct => return Ok(None),
            Mode::Custom => Some(self.custom(None)?),
            Mode::System => system(url)?,
        };
        builder
            .map(|mut builder| {
                // Forwarding a URL would let the proxy bypass the image resolver's address checks.
                if for_image {
                    builder = builder.resolve_target(true).force_tunnel(true);
                }
                builder.build().map_err(|_| tr!("proxy-invalid-server"))
            })
            .transpose()
    }

    pub fn configure_update(&self, cmd: &mut std::process::Command, url: &str) -> Result<()> {
        // Scope credentials to the update subprocess. Never change the desktop environment.
        for name in ["ALL_PROXY", "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY"] {
            if name != "NO_PROXY" || self.mode != Mode::System {
                cmd.env_remove(name).env_remove(name.to_ascii_lowercase());
            }
        }
        if let Some(proxy) = self.resolve(url, false)? {
            // The bundled Core's ureq build ignores SOCKS environment proxies.
            if !matches!(proxy.protocol(), ProxyProtocol::Http | ProxyProtocol::Https) {
                return Err(tr!("proxy-core-unsupported"));
            }
            cmd.env("HTTPS_PROXY", proxy.uri().to_string());
        }
        Ok(())
    }
}

fn system(url: &str) -> Result<Option<ProxyBuilder>> {
    let Some(config) = proxy_cfg::get_proxy_config().ok().flatten() else {
        return Ok(None);
    };
    let scheme = url.split_once(':').map_or("https", |(scheme, _)| scheme);
    // Preserve the case of any credentials in the environment.
    let Some(server) = config
        .proxies
        .get(scheme)
        .or_else(|| config.proxies.get("all"))
        .or_else(|| config.proxies.get("*"))
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    if !config.use_proxy_for_address(url) {
        return Ok(None);
    }
    let proxy = Proxy::new(server).map_err(|_| tr!("proxy-invalid-server"))?;
    let mut builder = Proxy::builder(proxy.protocol())
        .host(proxy.host())
        .port(proxy.port());
    if let Some(username) = proxy.username() {
        builder = builder
            .username(username)
            .password(proxy.password().unwrap_or_default());
    }
    for host in config.whitelist {
        builder = builder.no_proxy(&host);
    }
    Ok(Some(builder))
}

#[test]
fn proxy_modes_validate_before_saving_and_keep_credentials_separate() {
    let mut saved: Settings = serde_json::from_str("{}").unwrap();
    assert!(saved.mode == Mode::System);
    let mut draft = Settings {
        mode: Mode::Custom,
        ..Default::default()
    };
    for server in [
        "",
        "http://u:p@host",
        "localhost:99999",
        "ftp://host",
        "host/path",
    ] {
        draft.server = server.into();
        assert!(saved.save(draft.clone(), "").is_err());
        assert!(saved.mode == Mode::System);
    }
    draft.server = "127.0.0.1:7890".into();
    draft.username = "User@example".into();
    draft.auth = true;
    assert!(saved.save(draft.clone(), "").is_err());
    let proxy = draft.custom(Some("P@ss:/%")).unwrap().build().unwrap();
    let parsed = Proxy::new(&proxy.uri().to_string()).unwrap();
    assert_eq!(parsed.username(), Some("User@example"));
    assert_eq!(parsed.password(), Some("P@ss:/%"));
    draft.auth = false;
    saved.save(draft.clone(), "").unwrap();
    let target = "https://example.com/";
    let proxy = saved.resolve(target, false).unwrap().unwrap();
    assert_eq!(proxy.port(), 7890);
    assert!(proxy.username().is_none());
    let mut cmd = std::process::Command::new("helmr-core");
    draft.server = "socks5://localhost:1080".into();
    saved.save(draft.clone(), "").unwrap();
    assert_eq!(
        saved.resolve(target, false).unwrap().unwrap().protocol(),
        ProxyProtocol::Socks5
    );
    assert!(saved.configure_update(&mut cmd, target).is_err());
    draft.mode = Mode::Direct;
    saved.save(draft, "").unwrap();
    assert!(saved.resolve(target, false).unwrap().is_none());
    saved.configure_update(&mut cmd, target).unwrap();
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "HTTPS_PROXY" && v.is_none())
    );
}
