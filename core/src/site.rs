//! Turns a URL into a "site key" used to match saved logins to pages.
//! `https://accounts.google.com/x` and `https://mail.google.com` both become
//! `google.com` (the registrable domain, using the Public Suffix List).

use url::Url;

/// Returns the site key for a URL, or None for URLs we never save logins for.
pub fn site_key(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    // Chrome exports Android app logins as android://<hash>@<package>/
    if let Some(rest) = raw.strip_prefix("android://") {
        let pkg = rest.split('@').next_back()?.trim_end_matches('/');
        return if pkg.is_empty() { None } else { Some(format!("android:{pkg}")) };
    }
    let with_scheme = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
    let url = Url::parse(&with_scheme).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    // IP addresses and single-label hosts (like "localhost") are used as-is.
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') || !host.contains('.') {
        return Some(match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host,
        });
    }
    match psl::domain_str(&host) {
        Some(d) => Some(d.to_string()),
        None => Some(host),
    }
}

#[cfg(test)]
mod tests {
    use super::site_key;

    #[test]
    fn keys() {
        assert_eq!(site_key("https://accounts.google.com/signin").as_deref(), Some("google.com"));
        assert_eq!(site_key("https://www.bbc.co.uk/").as_deref(), Some("bbc.co.uk"));
        assert_eq!(site_key("example.com").as_deref(), Some("example.com"));
        assert_eq!(site_key("http://localhost:3000/login").as_deref(), Some("localhost:3000"));
        assert_eq!(site_key("http://192.168.1.1/").as_deref(), Some("192.168.1.1"));
        assert_eq!(site_key("android://abc==@com.example.app/").as_deref(), Some("android:com.example.app"));
        assert_eq!(site_key("chrome://settings"), None);
        assert_eq!(site_key(""), None);
    }
}
