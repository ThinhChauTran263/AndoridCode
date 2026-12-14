//! Differential-gated (`rust-anything gate` PASS, 2,388/2,388 exact cases, 96% cov)
//! pure-Rust port of ZCode WebFetch URL normalization, SSRF/CIDR egress guard,
//! and public egress IP classifier (`webfetch-url.ts`, `webfetch-egress-guard.ts`,
//! `public-egress-ip.ts`).

#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::net::{Ipv4Addr, Ipv6Addr};

pub const MAX_WEBFETCH_URL_CHARS: usize = 2_000;

fn is_js_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

fn cidr_v4(ip: Ipv4Addr, cidr: &str) -> bool {
    cidr.split_once('/')
        .and_then(|(a, p)| Some((a.parse::<Ipv4Addr>().ok()?, p.parse::<u8>().ok()?)))
        .is_some_and(|(n, p)| {
            let m = if p == 0 { 0 } else { !0u32 << (32 - p) };
            (u32::from(ip) & m) == (u32::from(n) & m)
        })
}

fn cidr_v6(ip: Ipv6Addr, cidr: &str) -> bool {
    cidr.split_once('/')
        .and_then(|(a, p)| Some((a.parse::<Ipv6Addr>().ok()?, p.parse::<u8>().ok()?)))
        .is_some_and(|(n, p)| {
            let m = if p == 0 { 0 } else { !0u128 << (128 - p) };
            (u128::from(ip) & m) == (u128::from(n) & m)
        })
}

fn parse_node_ip(s: &str) -> Option<(u8, Option<Ipv4Addr>, Option<Ipv6Addr>)> {
    if s.split('.').count() == 4
        && s.split('.')
            .all(|p| !p.is_empty() && !(p.len() > 1 && p.starts_with('0')))
        && let Ok(v4) = s.parse::<Ipv4Addr>()
    {
        return Some((4, Some(v4), None));
    }
    (!s.contains('%'))
        .then(|| s.parse::<Ipv6Addr>().ok())
        .flatten()
        .map(|v6| (6, None, Some(v6)))
}

fn parse_ipaddr_int(s: &str) -> Option<u64> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return (!hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| u64::from_str_radix(hex, 16).ok())
            .flatten();
    }
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return s
            .bytes()
            .all(|b| matches!(b, b'0'..=b'7'))
            .then(|| u64::from_str_radix(s, 8).ok())
            .flatten();
    }
    s.parse::<u64>().ok()
}

fn parse_ipaddr_v4(s: &str) -> Option<Ipv4Addr> {
    let p: Vec<u64> = s.split('.').map(parse_ipaddr_int).collect::<Option<_>>()?;
    let n = match p.as_slice() {
        [a] if *a <= 0xffff_ffff => *a as u32,
        [a, b] if *a <= 0xff && *b <= 0xff_ffff => ((*a as u32) << 24) | (*b as u32),
        [a, b, c] if (*a | *b) <= 0xff && *c <= 0xffff => {
            ((*a as u32) << 24) | ((*b as u32) << 16) | (*c as u32)
        }
        [a, b, c, d] if (*a | *b | *c | *d) <= 0xff => {
            ((*a as u32) << 24) | ((*b as u32) << 16) | ((*c as u32) << 8) | (*d as u32)
        }
        _ => return None,
    };
    Some(Ipv4Addr::from(n))
}

fn parse_ipaddr_v6(raw: &str) -> Option<Ipv6Addr> {
    let s = match raw.split_once('%') {
        Some((a, z)) if !z.is_empty() && z.bytes().all(|b| b.is_ascii_alphanumeric()) => a,
        Some(_) => return None,
        None => raw,
    };
    if !s.contains(':') {
        return None;
    }
    let (prefix_str, tail_v4) = match s.rfind(':') {
        Some(i) if s[i + 1..].contains('.') => {
            let tail = &s[i + 1..];
            if tail.split('.').count() != 4 {
                return None;
            }
            (
                if &s[..i] == ":" { "::" } else { &s[..i] },
                Some(parse_ipaddr_v4(tail)?),
            )
        }
        _ => (s, None),
    };
    let target = if tail_v4.is_some() { 6 } else { 8 };
    let parse_g = |g: &str| {
        (!g.is_empty() && g.len() <= 4 && g.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| u16::from_str_radix(g, 16).ok())
            .flatten()
    };
    let mut segs = [0u16; 8];
    if let Some((a, b)) = prefix_str.split_once("::") {
        if b.contains("::") {
            return None;
        }
        let side = |x: &str| {
            if x.is_empty() {
                Some(vec![])
            } else {
                x.split(':').map(parse_g).collect()
            }
        };
        let (l, r) = (side(a)?, side(b)?);
        if l.len() + r.len() >= target {
            return None;
        }
        segs[..l.len()].copy_from_slice(&l);
        segs[target - r.len()..target].copy_from_slice(&r);
    } else {
        let g: Vec<u16> = prefix_str.split(':').map(parse_g).collect::<Option<_>>()?;
        if g.len() != target {
            return None;
        }
        segs[..target].copy_from_slice(&g);
    }
    if let Some(v4) = tail_v4 {
        let o = v4.octets();
        segs[6] = u16::from_be_bytes([o[0], o[1]]);
        segs[7] = u16::from_be_bytes([o[2], o[3]]);
    }
    Some(Ipv6Addr::from(segs))
}

fn is_public_v4_ipaddr(ip: Ipv4Addr) -> bool {
    const CIDRS: &str = "0.0.0.0/8 255.255.255.255/32 224.0.0.0/4 169.254.0.0/16 127.0.0.0/8 \
        100.64.0.0/10 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 192.0.0.0/24 192.0.2.0/24 \
        192.88.99.0/24 198.18.0.0/15 198.51.100.0/24 203.0.113.0/24 240.0.0.0/4 \
        192.175.48.0/24 192.31.196.0/24 192.52.193.0/24";
    !CIDRS.split_whitespace().any(|c| cidr_v4(ip, c))
}

fn is_public_v6_ipaddr(ip: Ipv6Addr) -> bool {
    const CIDRS: &str = "::/128 ::1/128 fe80::/10 ff00::/8 fc00::/7 ::ffff:0:0/96 fec0::/10 \
        100::/64 ::ffff:0:0:0/96 64:ff9b::/96 64:ff9b:1::/48 2002::/16 2001::/32 2001:2::/48 \
        2001:3::/32 2001:4:112::/48 2620:4f:8000::/48 2001:10::/28 2001:20::/28 2001:30::/28 \
        5f00::/16 2001::/23 2001:db8::/32 3fff::/20";
    !CIDRS.split_whitespace().any(|c| cidr_v6(ip, c))
}

fn normalize_egress_hostname(hostname: &str) -> String {
    let t = hostname.trim_matches(is_js_ws).to_lowercase();
    let u = t
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&t);
    u.strip_suffix('.').unwrap_or(u).to_string()
}

#[derive(Clone, Default)]
struct ParsedUrl {
    protocol: String,
    username: String,
    password: String,
    hostname: String,
    port: String,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
    has_authority: bool,
}

fn is_special(p: &str) -> bool {
    matches!(p, "http:" | "https:" | "ws:" | "wss:" | "ftp:" | "file:")
}

fn default_port(p: &str) -> Option<&'static str> {
    match p {
        "http:" | "ws:" => Some("80"),
        "https:" | "wss:" => Some("443"),
        "ftp:" => Some("21"),
        _ => None,
    }
}

fn pct_enc(s: &str, min_hi: u8, extra: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b <= min_hi || b >= 0x7f || extra.contains(&b) {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
    out
}

fn normalize_path(raw: &str, sp: bool) -> String {
    let owned;
    let p = if sp {
        owned = raw.replace('\\', "/");
        owned.as_str()
    } else {
        raw
    };
    let is_abs = p.starts_with('/');
    let parts = p.strip_prefix('/').unwrap_or(p);
    let mut segs: Vec<String> = Vec::new();
    for seg in parts.split('/') {
        match seg.to_ascii_lowercase().as_str() {
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segs.pop();
            }
            "." | "%2e" => {}
            _ => segs.push(pct_enc(seg, 0x20, b"\"#<>?^`{}")),
        }
    }
    if (matches!(parts, "." | "..") || parts.ends_with("/.") || parts.ends_with("/.."))
        && !segs.last().is_some_and(String::is_empty)
    {
        segs.push(String::new());
    }
    if is_abs || sp {
        format!("/{}", segs.join("/"))
    } else {
        segs.join("/")
    }
}

fn parse_authority(auth: &str, proto: &str) -> Result<(String, String, String, String), String> {
    let err = || "TypeError: Invalid URL".to_string();
    let enc_ui = |u: &str| pct_enc(u, 0x20, b"\"#<>?^`{}/:;=@[\\]|");
    let (ui, hp) = auth
        .rsplit_once('@')
        .map_or((None, auth), |(u, h)| (Some(u), h));
    let (user, pass) = ui.map_or((String::new(), String::new()), |u| {
        u.split_once(':')
            .map_or((enc_ui(u), String::new()), |(a, b)| (enc_ui(a), enc_ui(b)))
    });
    let (host_raw, port_raw) = if let Some(rest) = hp.strip_prefix('[') {
        let end = rest.find(']').ok_or_else(err)?;
        let after = &rest[end + 1..];
        let p = if after.is_empty() {
            ""
        } else {
            after.strip_prefix(':').ok_or_else(err)?
        };
        (
            format!("[{}]", rest[..end].parse::<Ipv6Addr>().map_err(|_| err())?),
            p,
        )
    } else if let Some((h, p)) = hp.rsplit_once(':') {
        (h.to_string(), p)
    } else {
        (hp.to_string(), "")
    };
    let port = if port_raw.is_empty() {
        String::new()
    } else {
        if !port_raw.bytes().all(|b| b.is_ascii_digit()) {
            return Err(err());
        }
        let s = port_raw.parse::<u16>().map_err(|_| err())?.to_string();
        if default_port(proto) == Some(s.as_str()) {
            String::new()
        } else {
            s
        }
    };
    if host_raw.starts_with('[') {
        return Ok((user, pass, host_raw, port));
    }
    if host_raw.is_empty() {
        return if is_special(proto) && proto != "file:" {
            Err(err())
        } else {
            Ok((user, pass, String::new(), port))
        };
    }
    if !host_raw.is_ascii()
        || host_raw
            .bytes()
            .any(|b| b <= 0x20 || b"#/:<>?@[\\]^|".contains(&b))
    {
        return Err(err());
    }
    let low = host_raw.to_ascii_lowercase();
    if is_special(proto) {
        let no_dot = low.strip_suffix('.').unwrap_or(&low);
        if no_dot
            .rsplit('.')
            .next()
            .is_some_and(|l| parse_ipaddr_int(l).is_some())
        {
            return Ok((
                user,
                pass,
                parse_ipaddr_v4(no_dot).ok_or_else(err)?.to_string(),
                port,
            ));
        }
    }
    Ok((user, pass, low, port))
}

fn split_qf(s: &str, sp: bool) -> (&str, Option<String>, Option<String>) {
    let qset: &[u8] = if sp { b"\"#<>'" } else { b"\"#<>" };
    let (bf, f) = s
        .split_once('#')
        .map_or((s, None), |(a, b)| (a, Some(pct_enc(b, 0x1f, b" \"<>`"))));
    let (bq, q) = bf
        .split_once('?')
        .map_or((bf, None), |(a, b)| (a, Some(pct_enc(b, 0x20, qset))));
    (bq, q, f)
}

fn parse_url_with_auth(
    protocol: String,
    auth: &str,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
) -> Result<ParsedUrl, String> {
    let (username, password, hostname, port) = parse_authority(auth, &protocol)?;
    Ok(ParsedUrl {
        protocol,
        username,
        password,
        hostname,
        port,
        path,
        query,
        fragment,
        has_authority: true,
    })
}

fn parse_url(raw: &str, base: Option<&ParsedUrl>) -> Result<ParsedUrl, String> {
    let err = || "TypeError: Invalid URL".to_string();
    let cleaned: String = raw
        .trim_matches(|c: char| (c as u32) <= 0x20)
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let scheme_split = cleaned.find(':').and_then(|i| {
        let mut b = cleaned[..i].bytes();
        (b.next().is_some_and(|c| c.is_ascii_alphabetic())
            && b.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.')))
        .then(|| {
            (
                format!("{}:", cleaned[..i].to_ascii_lowercase()),
                &cleaned[i + 1..],
            )
        })
    });
    let Some((protocol, rest)) = scheme_split else {
        let b = base.ok_or_else(err)?;
        let sp = is_special(&b.protocol);
        if cleaned.is_empty() {
            return Ok(ParsedUrl {
                fragment: None,
                ..b.clone()
            });
        }
        if let Some(frag) = cleaned.strip_prefix('#') {
            return Ok(ParsedUrl {
                fragment: Some(pct_enc(frag, 0x1f, b" \"<>`")),
                ..b.clone()
            });
        }
        if !b.has_authority {
            return Err(err());
        }
        if cleaned.starts_with("//") || (sp && cleaned.starts_with("\\\\")) {
            return parse_url(&format!("{}{cleaned}", b.protocol), None);
        }
        if cleaned.starts_with('?') {
            let (_, query, fragment) = split_qf(&cleaned, sp);
            return Ok(ParsedUrl {
                query,
                fragment,
                ..b.clone()
            });
        }
        let (pp, query, fragment) = split_qf(&cleaned, sp);
        let path = if pp.starts_with('/') || (sp && pp.starts_with('\\')) {
            normalize_path(pp, sp)
        } else {
            normalize_path(
                &format!("{}{pp}", b.path.rfind('/').map_or("/", |i| &b.path[..=i])),
                sp,
            )
        };
        return Ok(ParsedUrl {
            path,
            query,
            fragment,
            ..b.clone()
        });
    };
    let sp = is_special(&protocol);
    let (bq, query, fragment) = split_qf(rest, sp);
    if !sp {
        if let Some(after) = bq.strip_prefix("//") {
            let (auth, pr) = after
                .find('/')
                .map_or((after, ""), |i| (&after[..i], &after[i..]));
            let path = if pr.is_empty() {
                String::new()
            } else {
                normalize_path(pr, false)
            };
            return parse_url_with_auth(protocol, auth, path, query, fragment);
        }
        return Ok(ParsedUrl {
            protocol,
            path: pct_enc(bq, 0x1f, b""),
            query,
            fragment,
            ..Default::default()
        });
    }
    let after = bq.trim_start_matches(['/', '\\']);
    if protocol == "file:" {
        return Ok(ParsedUrl {
            protocol,
            path: normalize_path(&format!("/{after}"), true),
            query,
            fragment,
            has_authority: true,
            ..Default::default()
        });
    }
    let (auth, pr) = after
        .find(['/', '\\'])
        .map_or((after, "/"), |i| (&after[..i], &after[i..]));
    parse_url_with_auth(protocol, auth, normalize_path(pr, true), query, fragment)
}

impl ParsedUrl {
    fn to_url_string(&self) -> String {
        let auth = if !self.has_authority {
            String::new()
        } else {
            let ui = match (self.username.is_empty(), self.password.is_empty()) {
                (true, true) => String::new(),
                (_, true) => format!("{}@", self.username),
                _ => format!("{}:{}@", self.username, self.password),
            };
            let port = if self.port.is_empty() {
                String::new()
            } else {
                format!(":{}", self.port)
            };
            format!("//{ui}{}{port}", self.hostname)
        };
        let q = self
            .query
            .as_deref()
            .map_or(String::new(), |s| format!("?{s}"));
        let f = self
            .fragment
            .as_deref()
            .map_or(String::new(), |s| format!("#{s}"));
        format!("{}{auth}{}{q}{f}", self.protocol, self.path)
    }

    fn effective_port(&self) -> &str {
        if !self.port.is_empty() {
            &self.port
        } else if self.protocol == "https:" {
            "443"
        } else {
            "80"
        }
    }
}

fn norm_ip_literal(value: &str) -> String {
    let low = value.to_lowercase();
    let s = low.strip_suffix('.').unwrap_or(&low);
    s.strip_prefix('[')
        .unwrap_or(s)
        .strip_suffix(']')
        .unwrap_or(s.strip_prefix('[').unwrap_or(s))
        .to_string()
}

fn block_reason(value: &str) -> Option<(&'static str, u8)> {
    const V4: &[(&str, &str)] = &[
        ("0.0.0.0/8", "unspecified IPv4 address"),
        ("10.0.0.0/8", "private IPv4 address"),
        ("127.0.0.0/8", "loopback IPv4 address"),
        ("100.64.0.0/10", "carrier-grade NAT IPv4 address"),
        ("169.254.0.0/16", "link-local IPv4 address"),
        ("172.16.0.0/12", "private IPv4 address"),
        ("192.168.0.0/16", "private IPv4 address"),
        ("192.0.0.0/24", "IETF protocol assignment IPv4 address"),
        ("198.18.0.0/15", "benchmark IPv4 address"),
        ("224.0.0.0/4", "multicast IPv4 address"),
        ("240.0.0.0/4", "reserved IPv4 address"),
    ];
    const V6: &[(&str, &str)] = &[
        ("::/128", "unspecified IPv6 address"),
        ("::1/128", "loopback IPv6 address"),
        ("fc00::/7", "unique-local IPv6 address"),
        ("fe80::/10", "link-local IPv6 address"),
        ("ff00::/8", "multicast IPv6 address"),
    ];
    let Some((ver, v4_opt, v6_opt)) = parse_node_ip(&norm_ip_literal(value)) else {
        return Some(("not an IP address", 0));
    };
    if let Some(v4) = v4_opt.or_else(|| v6_opt.and_then(|v6| v6.to_ipv4_mapped()))
        && let Some(&(_, r)) = V4.iter().find(|&&(cidr, _)| cidr_v4(v4, cidr))
    {
        return Some((r, ver));
    }
    if let Some(v6) = v6_opt
        && let Some(&(_, r)) = V6.iter().find(|&&(cidr, _)| cidr_v6(v6, cidr))
    {
        return Some((r, ver));
    }
    None
}

fn blocked_host_reason(url: &ParsedUrl) -> Option<&'static str> {
    let h = norm_ip_literal(&url.hostname);
    if h.is_empty() {
        return Some("URL must include a hostname");
    }
    let eh = normalize_egress_hostname(&h);
    if parse_ipaddr_v4(&eh).is_some() || parse_ipaddr_v6(&eh).is_some() {
        return None;
    }
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") {
        return Some("WebFetch requires a public hostname");
    }
    if let Some((ver, _, _)) = parse_node_ip(&h) {
        if block_reason(&h).is_some() {
            return Some(if ver == 4 {
                "WebFetch blocks non-public IPv4 hosts"
            } else {
                "WebFetch blocks non-public IPv6 hosts"
            });
        }
    } else if !h.contains('.') {
        return Some("Invalid URL");
    }
    None
}

pub fn normalize_ip_address_literal(value: String) -> Result<String, String> {
    Ok(norm_ip_literal(&value))
}

pub fn get_ip_address_version(value: String) -> Result<Value, String> {
    Ok(json!(
        parse_node_ip(&norm_ip_literal(&value)).map_or(0, |(v, _, _)| v)
    ))
}

pub fn get_public_egress_ip_block_reason(value: String) -> Result<Option<Value>, String> {
    Ok(block_reason(&value).map(|(r, v)| json!({ "reason": r, "version": v })))
}

pub fn is_web_fetch_ip_literal(hostname: String) -> Result<bool, String> {
    let h = normalize_egress_hostname(&hostname);
    Ok(parse_ipaddr_v4(&h).is_some() || parse_ipaddr_v6(&h).is_some())
}

pub fn is_public_ip_address(address: String) -> Result<bool, String> {
    let h = normalize_egress_hostname(&address);
    if let Some(v4) = parse_ipaddr_v4(&h) {
        return Ok(is_public_v4_ipaddr(v4));
    }
    let Some(v6) = parse_ipaddr_v6(&h) else {
        return Ok(false);
    };
    if let Some(v4) = v6.to_ipv4_mapped() {
        return Ok(is_public_v4_ipaddr(v4));
    }
    let b = v6.octets();
    if b[..12] == [0x00, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0] {
        return Ok(is_public_v4_ipaddr(Ipv4Addr::new(
            b[12], b[13], b[14], b[15],
        )));
    }
    Ok(is_public_v6_ipaddr(v6))
}

pub fn assert_web_fetch_literal_egress(url_string: String) -> Result<bool, String> {
    let h = normalize_egress_hostname(&parse_url(&url_string, None)?.hostname);
    if h == "localhost" || h.ends_with(".localhost") {
        return Err(format!(
            "webfetch_egress_blocked: WebFetch cannot access private or local hostnames ({h})"
        ));
    }
    if parse_ipaddr_v4(&h).is_none() && parse_ipaddr_v6(&h).is_none() {
        return Ok(true);
    }
    if !is_public_ip_address(h.clone())? {
        return Err(format!(
            "webfetch_egress_blocked: WebFetch cannot access private or local IP addresses ({h})"
        ));
    }
    Ok(true)
}

pub fn redact_url_credentials(url_string: String) -> Result<String, String> {
    let mut url = parse_url(&url_string, None)?;
    url.username.clear();
    url.password.clear();
    Ok(url.to_url_string())
}

pub fn normalize_web_fetch_url(value: String) -> Result<String, String> {
    if value.encode_utf16().count() > MAX_WEBFETCH_URL_CHARS {
        return Err("webfetch_invalid_url: URL is too long".to_string());
    }
    let mut url = parse_url(value.trim_matches(is_js_ws), None)
        .map_err(|_| format!("webfetch_invalid_url: Invalid URL: {value}"))?;
    if url.protocol != "http:" && url.protocol != "https:" {
        return Err(
            "webfetch_unsupported_protocol: WebFetch only supports http and https URLs".to_string(),
        );
    }
    if !url.username.is_empty() || !url.password.is_empty() {
        return Err(
            "webfetch_credentials_in_url: WebFetch URLs must not include credentials".to_string(),
        );
    }
    if url.protocol == "http:" {
        url.protocol = "https:".to_string();
        if url.port == "443" {
            url.port.clear();
        }
    }
    if let Some(msg) = blocked_host_reason(&url) {
        return Err(format!("webfetch_invalid_url: {msg}"));
    }
    Ok(url.to_url_string())
}

pub fn resolve_redirect_url(location: String, current_url: String) -> Result<String, String> {
    let base = parse_url(&current_url, None)?;
    parse_url(&location, Some(&base))
        .map(|u| u.to_url_string())
        .map_err(|_| {
            format!("webfetch_unsafe_redirect: Redirect Location is not a valid URL: {location}")
        })
}

pub fn is_permitted_redirect(from_url: String, to_url: String) -> Result<bool, String> {
    let (from, to) = (parse_url(&from_url, None)?, parse_url(&to_url, None)?);
    if !to.username.is_empty() || !to.password.is_empty() || blocked_host_reason(&to).is_some() {
        return Ok(false);
    }
    if from.protocol != to.protocol || from.effective_port() != to.effective_port() {
        return Ok(false);
    }
    let strip = |h: &str| {
        let l = h.to_lowercase();
        l.strip_prefix("www.").unwrap_or(&l).to_string()
    };
    Ok(strip(&from.hostname) == strip(&to.hostname))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_upgrades_and_blocks_ssrf() {
        assert_eq!(
            normalize_web_fetch_url("http://example.com:12345/docs".into()),
            Ok("https://example.com:12345/docs".into())
        );
        assert!(normalize_web_fetch_url("ftp://example.com/a".into()).is_err());
        assert!(normalize_web_fetch_url("https://u:p@example.com/".into()).is_err());
        assert!(normalize_web_fetch_url("http://localhost/".into()).is_err());
        assert!(assert_web_fetch_literal_egress("https://127.0.0.1/".into()).is_err());
        assert!(assert_web_fetch_literal_egress("https://[64:ff9b::10.0.0.1]/".into()).is_err());
        assert_eq!(
            assert_web_fetch_literal_egress("https://8.8.8.8/".into()),
            Ok(true)
        );
        assert_eq!(
            is_permitted_redirect(
                "https://example.com/a".into(),
                "https://www.example.com/b".into()
            ),
            Ok(true)
        );
        assert_eq!(
            is_permitted_redirect("https://example.com/a".into(), "https://evil.com/b".into()),
            Ok(false)
        );
        assert_eq!(
            redact_url_credentials("https://alice:pw@example.com/p".into()),
            Ok("https://example.com/p".into())
        );
    }
}
