//! Short display labels (domain, monogram letter) derived from a tab's URL.

pub(crate) fn domain_label(url: &str, fallback: &str) -> String {
    let authority = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.");
    if host.is_empty() {
        fallback.to_owned()
    } else {
        host.to_owned()
    }
}

pub(crate) fn domain_monogram(url: &str, title: &str) -> String {
    let src = domain_label(url, title);
    src.chars()
        .find(char::is_ascii_alphanumeric)
        .unwrap_or('E')
        .to_ascii_uppercase()
        .to_string()
}
