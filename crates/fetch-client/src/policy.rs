//! The host allow-list of external-source requests (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.2, phase
//! F3.1). Pure functions, no network: `cfa4-fetch` applies them before every connection and again
//! to every redirect target and every resolved address; the engine applies them to a request before
//! it starts a process.
//!
//! A URL passes when its scheme is `https`, it has no user information, its port is 443 (or none),
//! its host is a plain ASCII domain name (an IDN is given in its `xn--` form; an IP address in any
//! notation is refused) and the host, lower-cased, is **exactly** in the list (no wildcards, no
//! sub-domains). A resolved address passes [`address_allowed`] (SSRF protection).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Redirects one request may follow.
pub const MAX_REDIRECTS: usize = 3;

/// The longest URL accepted.
pub const MAX_URL: usize = 2048;

/// Why a URL or address is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("only https:// addresses are allowed")]
    NotHttps,
    #[error("the address is too long or has a space or control character")]
    Malformed,
    #[error("an address with user information is refused")]
    UserInfo,
    #[error("only port 443 is allowed")]
    Port,
    #[error("the host is not a plain domain name (an IP address, a bracketed or non-ASCII host is refused)")]
    BadHost,
    #[error("the host {0:?} is not in the provider's allow-list")]
    NotAllowed(String),
    #[error("more than {MAX_REDIRECTS} redirects")]
    TooManyRedirects,
    #[error("the address {0} is not a public address")]
    PrivateAddress(IpAddr),
}

/// The checked parts of an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The lower-cased host.
    pub host: String,
}

/// A plain domain name: ASCII letters, digits and `-` in dot-separated labels of 1 to 63
/// characters (not starting or ending with `-`), at most 253 characters, at least two labels, and
/// a last label that is not all digits or `0x…` (the notations of an IPv4 address).
fn domain_name(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if !labels.iter().all(|l| label_ok(l)) {
        return false;
    }
    let last = labels.last().copied().unwrap_or_default();
    !(last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x"))
}

/// Parses an `https://` address and checks everything but the allow-list.
pub fn parse_url(url: &str) -> Result<Target, PolicyError> {
    if url.len() > MAX_URL || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(PolicyError::Malformed);
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).and_then(|_| url.get(8..)))
        .ok_or(PolicyError::NotHttps)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest.get(..end).unwrap_or_default();
    if authority.contains('@') {
        return Err(PolicyError::UserInfo);
    }
    if authority.contains(['[', ']']) || authority.contains('\\') {
        return Err(PolicyError::BadHost);
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port
        && p != "443"
    {
        return Err(PolicyError::Port);
    }
    let host = host.to_ascii_lowercase();
    if !host.is_ascii() || !domain_name(&host) {
        return Err(PolicyError::BadHost);
    }
    Ok(Target { host })
}

/// The hosts one provider descriptor allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostPolicy {
    hosts: Vec<String>,
}

impl HostPolicy {
    /// A policy over `hosts`; an entry must itself be a plain lower-case domain name.
    pub fn new(hosts: &[String]) -> Result<Self, PolicyError> {
        if hosts.is_empty() {
            return Err(PolicyError::NotAllowed(String::new()));
        }
        for h in hosts {
            if h != &h.to_ascii_lowercase() || !domain_name(h) {
                return Err(PolicyError::BadHost);
            }
        }
        Ok(Self { hosts: hosts.to_vec() })
    }

    /// Checks one address: the URL rules and the exact host match.
    pub fn check_url(&self, url: &str) -> Result<Target, PolicyError> {
        let t = parse_url(url)?;
        if self.hosts.contains(&t.host) { Ok(t) } else { Err(PolicyError::NotAllowed(t.host)) }
    }

    /// Checks the target of redirect number `n` (counted from 1): at most [`MAX_REDIRECTS`], and
    /// the target passes the same rules as the first address.
    pub fn check_redirect(&self, n: usize, url: &str) -> Result<Target, PolicyError> {
        if n > MAX_REDIRECTS {
            return Err(PolicyError::TooManyRedirects);
        }
        self.check_url(url)
    }
}

fn v4_public(a: Ipv4Addr) -> bool {
    let [o0, o1, o2, _] = a.octets();
    !(a.is_unspecified()
        || a.is_loopback()
        || a.is_private()
        || a.is_link_local()
        || a.is_multicast()
        || a.is_broadcast()
        || o0 == 0
        || (o0 == 100 && (64..=127).contains(&o1)) // 100.64.0.0/10 (carrier-grade NAT)
        || (o0 == 192 && o1 == 0 && o2 == 0) // 192.0.0.0/24 (IETF protocol assignments)
        || (o0 == 192 && o1 == 0 && o2 == 2) // documentation
        || (o0 == 198 && o1 == 51 && o2 == 100)
        || (o0 == 203 && o1 == 0 && o2 == 113)
        || (o0 == 198 && (18..=19).contains(&o1)) // benchmarking
        || o0 >= 240) // reserved
}

fn v6_public(a: Ipv6Addr) -> bool {
    if let Some(v4) = a.to_ipv4_mapped() {
        return v4_public(v4);
    }
    let s = a.segments();
    // NAT64 64:ff9b::/96 carries an IPv4 address in its last 32 bits
    if s[0] == 0x64 && s[1] == 0xff9b && s[2..6].iter().all(|x| *x == 0) {
        let [b0, b1] = s[6].to_be_bytes();
        let [b2, b3] = s[7].to_be_bytes();
        return v4_public(Ipv4Addr::new(b0, b1, b2, b3));
    }
    !(a.is_unspecified()
        || a.is_loopback()
        || a.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
        || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated) fec0::/10
        || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        || (s[0] == 0 && s[1..6].iter().all(|x| *x == 0))) // ::/96 IPv4-compatible
}

/// Whether a resolved address is a public one: not loopback, private, link-local, carrier-grade
/// NAT, multicast, unspecified, reserved or documentation (IPv4-mapped and NAT64 addresses are
/// judged by the IPv4 address they carry).
pub fn address_allowed(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4_public(a),
        IpAddr::V6(a) => v6_public(a),
    }
}

/// Checks one resolved address, as an error.
pub fn check_address(ip: IpAddr) -> Result<(), PolicyError> {
    if address_allowed(ip) { Ok(()) } else { Err(PolicyError::PrivateAddress(ip)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> HostPolicy {
        HostPolicy::new(&["vimeo.com".to_string(), "player.vimeo.com".to_string()]).unwrap()
    }

    #[test]
    fn an_exact_host_over_https_passes() {
        let p = policy();
        assert_eq!(p.check_url("https://vimeo.com/api/oembed.json?url=x").unwrap().host, "vimeo.com");
        assert_eq!(p.check_url("https://VIMEO.com:443/x").unwrap().host, "vimeo.com", "lower-cased, port 443");
        assert_eq!(p.check_url("HTTPS://player.vimeo.com").unwrap().host, "player.vimeo.com");
    }

    #[test]
    fn everything_else_is_refused() {
        let p = policy();
        let cases = [
            ("http://vimeo.com/", PolicyError::NotHttps),
            ("ftp://vimeo.com/", PolicyError::NotHttps),
            ("https://user:pw@vimeo.com/", PolicyError::UserInfo),
            ("https://vimeo.com@evil.example/", PolicyError::UserInfo),
            ("https://vimeo.com:8443/", PolicyError::Port),
            ("https://vimeo.com:/", PolicyError::Port),
            ("https://127.0.0.1/", PolicyError::BadHost),
            ("https://2130706433/", PolicyError::BadHost),
            ("https://0x7f.0.0.1/", PolicyError::BadHost),
            ("https://[::1]/", PolicyError::BadHost),
            ("https://localhost/", PolicyError::BadHost),
            ("https://vimeo.com\\@evil.example/", PolicyError::UserInfo),
            ("https://vímeo.com/", PolicyError::BadHost),
            ("https://-vimeo.com/", PolicyError::BadHost),
            ("https://vimeo..com/", PolicyError::BadHost),
            ("https:///x", PolicyError::BadHost),
            ("https://vimeo.com /x", PolicyError::Malformed),
            ("https://vimeo.com/\n", PolicyError::Malformed),
        ];
        for (url, want) in cases {
            assert_eq!(p.check_url(url).unwrap_err(), want, "{url}");
        }
        assert_eq!(p.check_url("https://evil.vimeo.com/").unwrap_err(), PolicyError::NotAllowed("evil.vimeo.com".into()), "no sub-domains");
        assert_eq!(p.check_url("https://vimeo.com.evil.example/").unwrap_err(), PolicyError::NotAllowed("vimeo.com.evil.example".into()));
        assert_eq!(p.check_url(&format!("https://vimeo.com/{}", "a".repeat(MAX_URL))).unwrap_err(), PolicyError::Malformed);
    }

    #[test]
    fn a_policy_needs_plain_lower_case_hosts() {
        assert!(HostPolicy::new(&[]).is_err());
        assert!(HostPolicy::new(&["Vimeo.com".into()]).is_err());
        assert!(HostPolicy::new(&["*.vimeo.com".into()]).is_err());
        assert!(HostPolicy::new(&["10.0.0.1".into()]).is_err());
        assert!(HostPolicy::new(&["xn--bcher-kva.example".into()]).is_ok(), "an IDN in its xn-- form");
    }

    #[test]
    fn redirects_are_counted_and_every_target_is_checked() {
        let p = policy();
        assert!(p.check_redirect(1, "https://player.vimeo.com/x").is_ok());
        assert!(p.check_redirect(MAX_REDIRECTS, "https://vimeo.com/x").is_ok());
        assert_eq!(p.check_redirect(MAX_REDIRECTS + 1, "https://vimeo.com/x").unwrap_err(), PolicyError::TooManyRedirects);
        assert!(matches!(p.check_redirect(1, "https://cdn.example/x"), Err(PolicyError::NotAllowed(_))), "an allowed host may not send us elsewhere");
        assert_eq!(p.check_redirect(1, "http://vimeo.com/").unwrap_err(), PolicyError::NotHttps, "no downgrade");
    }

    #[test]
    fn only_public_addresses_pass() {
        let no = [
            "0.0.0.0",
            "127.0.0.1",
            "127.255.255.254",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "224.0.0.1",
            "239.255.255.255",
            "255.255.255.255",
            "240.0.0.1",
            "192.0.0.8",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.7",
            "203.0.113.9",
            "0.1.2.3",
            "::",
            "::1",
            "ff02::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "::7f00:1",
        ];
        for a in no {
            assert!(!address_allowed(a.parse().unwrap()), "{a}");
        }
        let yes = [
            "8.8.8.8",
            "1.1.1.1",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "93.184.216.34",
            "2606:4700:4700::1111",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ];
        for a in yes {
            assert!(address_allowed(a.parse().unwrap()), "{a}");
        }
        assert_eq!(check_address("127.0.0.1".parse().unwrap()).unwrap_err(), PolicyError::PrivateAddress("127.0.0.1".parse().unwrap()));
    }
}
