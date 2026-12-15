//! Turns omnibox input into a URL or a search query.

/// Normalizes user omnibox input into a navigable URL or a search engine query.
pub fn normalize_url_or_search(input: &str, search_template: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return "about:blank".to_owned();
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("about:")
        || lower.starts_with("file://")
    {
        return trimmed.to_owned();
    }

    let has_whitespace = trimmed.chars().any(char::is_whitespace);
    let local = lower.starts_with("localhost") || is_local_ip(trimmed);
    if !has_whitespace && (looks_like_host(trimmed) || local) {
        let scheme = if local { "http" } else { "https" };
        return format!("{scheme}://{trimmed}");
    }

    let encoded = percent_encode_query(trimmed);
    search_template.replace("{query}", &encoded)
}

fn looks_like_host(input: &str) -> bool {
    let host_part = input.split('/').next().unwrap_or(input);
    let host_only = host_part.split(':').next().unwrap_or(host_part);
    host_only.contains('.') && !host_only.starts_with('.') && !host_only.ends_with('.')
}

/// Loopback or private-network IPv4 host, or `[::1]`, with optional port and path.
/// These serve plain http (routers, LAN and dev servers), so https would fail.
fn is_local_ip(input: &str) -> bool {
    let host_part = input.split('/').next().unwrap_or(input);
    if let Some(rest) = host_part.strip_prefix('[') {
        let v6 = rest.split(']').next().unwrap_or(rest);
        return v6
            .parse::<std::net::Ipv6Addr>()
            .is_ok_and(|ip| ip.is_loopback());
    }
    let host_only = host_part.split(':').next().unwrap_or(host_part);
    host_only
        .parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| ip.is_loopback() || ip.is_private())
}

fn percent_encode_query(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for byte in query.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = "https://duckduckgo.com/?q={query}";

    #[test]
    fn preserves_explicit_schemes() {
        assert_eq!(
            normalize_url_or_search("https://example.com/a", SEARCH),
            "https://example.com/a"
        );
        assert_eq!(
            normalize_url_or_search("about:blank", SEARCH),
            "about:blank"
        );
    }

    #[test]
    fn upgrades_bare_domains_and_localhost() {
        assert_eq!(
            normalize_url_or_search("example.org/docs", SEARCH),
            "https://example.org/docs"
        );
        assert_eq!(
            normalize_url_or_search("localhost:3000/test", SEARCH),
            "http://localhost:3000/test"
        );
        assert_eq!(
            normalize_url_or_search("127.0.0.1:8080", SEARCH),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn local_ips_use_http() {
        for (input, expected) in [
            ("192.168.1.1", "http://192.168.1.1"),
            ("10.0.0.5:8080/admin", "http://10.0.0.5:8080/admin"),
            ("172.16.0.1", "http://172.16.0.1"),
            ("172.31.255.1/x", "http://172.31.255.1/x"),
            ("127.1.2.3", "http://127.1.2.3"),
            ("[::1]", "http://[::1]"),
            ("[::1]:3000/test", "http://[::1]:3000/test"),
        ] {
            assert_eq!(normalize_url_or_search(input, SEARCH), expected);
        }
    }

    #[test]
    fn public_ips_stay_https() {
        assert_eq!(
            normalize_url_or_search("8.8.8.8", SEARCH),
            "https://8.8.8.8"
        );
        assert_eq!(
            normalize_url_or_search("172.32.0.1", SEARCH),
            "https://172.32.0.1"
        );
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(
            normalize_url_or_search("rust cef browser", SEARCH),
            "https://duckduckgo.com/?q=rust+cef+browser"
        );
    }
}
