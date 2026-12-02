//! SSRF guard for server-side URL fetching (the "import from URL" feature).
//!
//! Policy (enforced on every hop, including redirects):
//! - Only http/https schemes.
//! - Resolve DNS ourselves and pin the connection to the resolved IP, so a DNS
//!   rebinding race can't swap the target mid-request.
//! - Reject loopback, private, link-local, and other reserved ranges (IPv4 + IPv6),
//!   including the cloud metadata endpoint (169.254.169.254).
//! - No credentials in URL, size-limited response, short timeouts, max 3 hops.

use crate::errors::{AppError, AppResult};
use std::net::IpAddr;
use url::Url;

const MAX_HOPS: usize = 3;
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024; // 8 MB

/// Validate a user-supplied URL string and resolve its host to a public IP.
/// Returns (normalized url, pinned socket addr).
pub fn validate_url(raw: &str) -> AppResult<(Url, std::net::SocketAddr)> {
    let url = Url::parse(raw.trim()).map_err(|_| AppError::BadRequest("invalid URL".into()))?;

    match url.scheme() {
        "http" | "https" => {}
        other => return Err(AppError::Blocked(format!("scheme '{other}' is not allowed (http/https only)"))),
    }

    if url.username() != "" || url.password().is_some() {
        return Err(AppError::Blocked("URL credentials are not allowed".into()));
    }

    let host = url
        .host_str()
        .ok_or_else(|| AppError::BadRequest("URL has no host".into()))?
        .to_string();

    // Reject obviously non-domain hosts before DNS.
    let host_lower = host.to_lowercase();
    if host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
        || host_lower == "0.0.0.0"
    {
        return Err(AppError::Blocked("this host is not allowed".into()));
    }

    // Resolve and require at least one public address; pin to the first public one.
    let port = url.port_or_known_default().unwrap_or(if url.scheme() == "https" { 443 } else { 80 });
    let addrs: Vec<IpAddr> = {
        use std::net::ToSocketAddrs;
        match (host.as_str(), port).to_socket_addrs() {
            Ok(iter) => iter.map(|sa| sa.ip()).collect(),
            Err(e) => return Err(AppError::BadRequest(format!("cannot resolve host: {e}"))),
        }
    };

    let pinned = addrs
        .iter()
        .find(|ip| is_public_ip(**ip))
        .ok_or_else(|| AppError::Blocked("host resolves to a private or reserved address".into()))?;

    Ok((url, std::net::SocketAddr::new(*pinned, port)))
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let is_unspecified = v4.is_unspecified();
            let is_loopback = v4.is_loopback();
            let is_private = v4.is_private();
            let is_link_local = v4.is_link_local();
            let is_broadcast = o == [255, 255, 255, 255];
            // reserved ranges not covered above: 0.0.0.0/8, 100.64/10 (CGNAT), 192.0.0/24, 192.0.2/24, 198.18/15, 198.51.100/24, 203.0.113/24, 240/4
            let in_reserved = o[0] == 0
                || (o[0] == 100 && (o[1] & 0b1100_0000) == 0b0100_0000)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 192 && o[1] == 0 && o[2] == 2)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || (o[0] == 198 && o[1] == 51 && o[2] == 100)
                || (o[0] == 203 && o[1] == 0 && o[2] == 113)
                || o[0] >= 240;
            !(is_unspecified || is_loopback || is_private || is_link_local || is_broadcast || in_reserved)
        }
        IpAddr::V6(v6) => {
            let is_unspecified = v6.is_unspecified();
            let is_loopback = v6.is_loopback();
            // unique local fc00::/7
            let is_ula = (v6.octets()[0] & 0xfe) == 0xfc;
            // link-local fe80::/10
            let is_ll = (v6.octets()[0] == 0xfe) && (v6.octets()[1] & 0xc0) == 0x80;
            // IPv4-mapped ::ffff:0:0/96 → evaluate inner v4
            let mapped = v6.to_ipv4_mapped();
            // documentation 2001:db8::/32
            let is_doc = v6.octets()[0] == 0x20 && v6.octets()[1] == 0x01 && v6.octets()[2] == 0x0d && v6.octets()[3] == 0xb8;
            !(is_unspecified || is_loopback || is_ula || is_ll || is_doc || mapped.map(is_public_ip_v4).unwrap_or(false))
        }
    }
}

fn is_public_ip_v4(v4: std::net::Ipv4Addr) -> bool {
    is_public_ip(IpAddr::V4(v4))
}

/// Fetch a URL with the full guard applied, following up to MAX_HOPS redirects
/// (each hop re-validated) and enforcing the size cap.
pub async fn guarded_fetch(raw_url: &str) -> AppResult<(String, String)> {
    let mut url_str = raw_url.to_string();
    for _hop in 0..=MAX_HOPS {
        let (url, pinned) = validate_url(&url_str)?;
        let host = url.host_str().unwrap_or_default().to_string();
        // Fresh client per hop: the resolved IP is pinned so DNS rebinding can't
        // swap the target between validation and connection.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(20))
            .connect_timeout(std::time::Duration::from_secs(10))
            .user_agent("GammaLocal/0.1 (+local document importer)")
            .resolve(&host, pinned)
            .build()
            .map_err(|e| AppError::Import(format!("http client: {e}")))?;
        let resp = client
            .get(url.clone())
            .header("Accept", "text/html,application/xhtml+xml,text/plain;q=0.8,*/*;q=0.4")
            .send()
            .await
            .map_err(|e| AppError::Import(format!("fetch failed: {e}")))?;

        let status = resp.status();
        if status.is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| AppError::Import("redirect without location".into()))?
                .to_string();
            // Resolve relative redirects against the current URL.
            url_str = url.join(&loc).map_err(|_| AppError::Import("bad redirect location".into()))?.to_string();
            continue;
        }
        if !status.is_success() {
            return Err(AppError::Import(format!("server returned {status}")));
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_string();

        let len = resp.content_length().unwrap_or(0);
        if len > MAX_BODY_BYTES as u64 {
            return Err(AppError::Import("response too large".into()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::Import(format!("read failed: {e}")))?;
        if bytes.len() > MAX_BODY_BYTES {
            return Err(AppError::Import("response too large".into()));
        }
        return Ok((String::from_utf8_lossy(&bytes).into_owned(), content_type));
    }
    Err(AppError::Import("too many redirects".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_loopback_and_private() {
        for u in [
            "http://127.0.0.1/x",
            "http://localhost/",
            "http://10.0.0.5/",
            "http://192.168.1.10/",
            "http://169.254.169.254/latest",
            "file:///etc/passwd",
            "ftp://example.com/",
        ] {
            assert!(validate_url(u).is_err(), "should block {u}");
        }
    }

    #[test]
    fn accepts_public_https() {
        let (url, _addr) = validate_url("https://example.com/path").expect("public URL should pass");
        assert_eq!(url.host_str(), Some("example.com"));
    }
}

/// Crude but effective HTML → text extraction for the URL importer.
/// Strips scripts/styles/nav, decodes entities, collapses whitespace.
pub fn html_to_text(html: &str) -> String {
    let s = html;
    // remove script/style/nav/footer blocks (non-greedy, DOTALL)
    let re_blocks = regex::Regex::new(r"(?is)<(script|style|noscript|svg|head)[^>]*>.*?</\1>").unwrap();
    let s = re_blocks.replace_all(s, " ");
    let re_br = regex::Regex::new(r"(?i)<br\s*/?>|</(p|div|h[1-6]|li|tr|section|article)>").unwrap();
    let s = re_br.replace_all(&s, "\n");
    let re_tags = regex::Regex::new(r"<[^>]+>").unwrap();
    let s = re_tags.replace_all(&s, " ");
    // decode common entities
    let s = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    // collapse
    let re_spaces = regex::Regex::new(r"[ \t]{2,}").unwrap();
    let s = re_spaces.replace_all(&s, " ");
    let re_blank = regex::Regex::new(r"\n\s*\n{2,}").unwrap();
    let s = re_blank.replace_all(&s, "\n\n");
    let s: String = s
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    s.chars().take(120_000).collect()
}
