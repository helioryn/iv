use anyhow::{bail, Result};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};

/// Desktop and daemon traffic stay on IPv4 loopback only.
pub const LOOPBACK_HOST: &str = "127.0.0.1";

pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_matches('[').trim_matches(']');
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

pub fn require_loopback_host(host: &str) -> Result<()> {
    if is_loopback_host(host) {
        Ok(())
    } else {
        bail!("refusing non-loopback bind host: {host}");
    }
}

pub fn require_loopback_url(url: &str) -> Result<()> {
    let parsed = url::Url::parse(url).map_err(|e| anyhow::anyhow!("invalid url {url}: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => bail!("refusing non-http desktop url scheme: {other}"),
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("desktop url missing host: {url}"))?;
    require_loopback_host(host)
}

pub fn pick_loopback_port() -> Result<u16> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let port = listener.local_addr()?.port();
    drop(listener);
    if port == 0 {
        bail!("failed to allocate a loopback port");
    }
    Ok(port)
}

pub fn loopback_origin(port: u16) -> String {
    format!("http://{LOOPBACK_HOST}:{port}")
}

/// Token injection and navigation stay on the managed daemon origin only.
pub fn token_init_script(origin: &str, token: &str) -> String {
    let origin_json = serde_json::to_string(origin).unwrap_or_else(|_| "\"\"".into());
    let token_json = serde_json::to_string(token).unwrap_or_else(|_| "\"\"".into());
    format!(
        "if (window.location.origin === {origin_json}) {{ window.__IV_TOKEN__ = {token_json}; }}"
    )
}

pub fn navigation_allowed(url: &str, allowed_origin: &str) -> bool {
    if url == "about:blank" {
        return true;
    }
    url == allowed_origin
        || url.starts_with(&format!("{allowed_origin}/"))
        || url.starts_with(&format!("{allowed_origin}?"))
        || url.starts_with(&format!("{allowed_origin}#"))
}

// Minimal URL parser so the desktop crate does not pull a remote-capable HTTP client.
mod url {
    pub struct Url {
        scheme: String,
        host: Option<String>,
    }

    impl Url {
        pub fn parse(input: &str) -> Result<Self, String> {
            let (scheme, rest) = input
                .split_once("://")
                .ok_or_else(|| "missing scheme".to_string())?;
            if scheme.is_empty() {
                return Err("empty scheme".into());
            }
            let hostport = rest.split(['/', '?', '#']).next().unwrap_or("");
            if hostport.is_empty() {
                return Ok(Self {
                    scheme: scheme.to_ascii_lowercase(),
                    host: None,
                });
            }
            let host = if let Some(stripped) = hostport.strip_prefix('[') {
                stripped.split(']').next().unwrap_or("").to_string()
            } else {
                hostport.split(':').next().unwrap_or("").to_string()
            };
            Ok(Self {
                scheme: scheme.to_ascii_lowercase(),
                host: if host.is_empty() { None } else { Some(host) },
            })
        }

        pub fn scheme(&self) -> &str {
            &self.scheme
        }

        pub fn host_str(&self) -> Option<&str> {
            self.host.as_deref()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts_accepted() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("::1"));
        assert!(require_loopback_host("127.0.0.1").is_ok());
    }

    #[test]
    fn non_loopback_hosts_rejected() {
        for host in ["0.0.0.0", "192.168.1.10", "8.8.8.8", "example.com", "::"] {
            assert!(!is_loopback_host(host), "{host} must be rejected");
            assert!(require_loopback_host(host).is_err());
        }
    }

    #[test]
    fn loopback_urls_accepted() {
        assert!(require_loopback_url("http://127.0.0.1:8787/").is_ok());
        assert!(require_loopback_url("http://localhost:8787/api/health").is_ok());
    }

    #[test]
    fn remote_urls_rejected() {
        assert!(require_loopback_url("http://0.0.0.0:8787/").is_err());
        assert!(require_loopback_url("https://example.com/").is_err());
        assert!(require_loopback_url("http://192.168.0.5:8787/").is_err());
    }

    #[test]
    fn allocated_port_is_loopback() {
        let port = pick_loopback_port().unwrap();
        assert!(port > 0);
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
        assert!(listener.is_ok());
    }

    #[test]
    fn token_script_is_origin_guarded() {
        let script = token_init_script("http://127.0.0.1:8787", "abc-123");
        assert!(script.contains("window.location.origin === \"http://127.0.0.1:8787\""));
        assert!(script.contains("window.__IV_TOKEN__ = \"abc-123\""));
        assert!(!script.contains("localhost"));
    }

    #[test]
    fn navigation_stays_on_daemon_origin() {
        let origin = "http://127.0.0.1:8787";
        assert!(navigation_allowed("about:blank", origin));
        assert!(navigation_allowed("http://127.0.0.1:8787/", origin));
        assert!(navigation_allowed(
            "http://127.0.0.1:8787/api/health",
            origin
        ));
        assert!(!navigation_allowed("http://127.0.0.1:9999/", origin));
        assert!(!navigation_allowed("http://localhost:8787/", origin));
        assert!(!navigation_allowed("https://example.com/", origin));
        assert!(!navigation_allowed("http://127.0.0.1:87870/", origin));
    }
}
