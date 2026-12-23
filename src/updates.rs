use std::cmp::Ordering;
use std::fmt;
use std::io::{Read, Write};
use std::process::Command;

use gtk::gio;
use gtk::prelude::*;

pub const APP_NAME: &str = "Turing Screen Design";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY_URL: &str = "https://github.com/cmagnani/turing-screen-design";
pub const REPOSITORY_SLUG: &str = "cmagnani/turing-screen-design";
pub const RELEASES_URL: &str = "https://github.com/cmagnani/turing-screen-design/releases";
pub const COMPATIBILITY_TARGET: &str = "Turing Smart Screen Python 3.10.0";

const GITHUB_API_HOST: &str = "api.github.com";
const LATEST_RELEASE_PATH: &str = "/repos/cmagnani/turing-screen-design/releases/latest";
const TAGS_PATH: &str = "/repos/cmagnani/turing-screen-design/tags?per_page=10";
const MAX_RESPONSE_BYTES: usize = 512 * 1024;
const MAX_REDIRECTS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let without_build = without_v.split('+').next()?;
        let (core, pre) = match without_build.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty() {
                    return None;
                }
                (core, Some(pre.to_string()))
            }
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parse_digits(parts.next()?)?;
        let minor = parse_digits(parts.next()?)?;
        let patch = match parts.next() {
            Some(part) => parse_digits(part)?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn parse_digits(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_prerelease(self.pre.as_deref(), other.pre.as_deref()))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(left: Option<&str>, right: Option<&str>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => {
            let mut l_parts = left.split('.');
            let mut r_parts = right.split('.');
            loop {
                match (l_parts.next(), r_parts.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(l), Some(r)) => {
                        let ord = match (parse_digits(l), parse_digits(r)) {
                            (Some(ln), Some(rn)) => ln.cmp(&rn),
                            (Some(_), None) => Ordering::Less,
                            (None, Some(_)) => Ordering::Greater,
                            (None, None) => l.cmp(r),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

pub fn current_version() -> Version {
    Version::parse(CURRENT_VERSION).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: None,
    })
}

pub fn current_tag() -> String {
    format!("v{CURRENT_VERSION}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRelease {
    pub version: Version,
    pub tag: String,
    pub url: String,
}

impl RemoteRelease {
    pub fn is_newer_than(&self, current: &Version) -> bool {
        self.version > *current
    }

    pub fn is_newer_than_current(&self) -> bool {
        self.is_newer_than(&current_version())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Checking,
    Checked(RemoteRelease),
    Failed(String),
}

impl UpdateState {
    pub fn available_update(&self) -> Option<&RemoteRelease> {
        match self {
            Self::Checked(release) if release.is_newer_than_current() => Some(release),
            _ => None,
        }
    }
}

pub fn fetch_latest_release() -> Result<RemoteRelease, String> {
    let (status, body) = http_get_github(LATEST_RELEASE_PATH)?;
    if status == 200 {
        return parse_latest_release_json(&body);
    }
    if status == 404 {
        let (tags_status, tags_body) = http_get_github(TAGS_PATH)?;
        if tags_status == 200 {
            return parse_latest_tag_json(&tags_body);
        }
        return Err(format!("GitHub HTTP {tags_status}"));
    }
    Err(format!("GitHub HTTP {status}"))
}

fn http_get_github(path: &str) -> Result<(u16, String), String> {
    match fetch_via_gio(GITHUB_API_HOST, path, 0) {
        Ok(response) => Ok(response),
        Err(gio_error) => {
            let url = format!("https://{GITHUB_API_HOST}{path}");
            fetch_via_curl(&url).map_err(|curl_error| format!("{gio_error}; {curl_error}"))
        }
    }
}

fn fetch_via_gio(host: &str, path: &str, redirects: usize) -> Result<(u16, String), String> {
    let client = gio::SocketClient::new();
    client.set_tls(true);
    client.set_timeout(8);
    let connection = client
        .connect_to_host(host, 443, gio::Cancellable::NONE)
        .map_err(|error| format!("TLS connect failed: {error}"))?;
    let request = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}\r\n\
         User-Agent: turing-screen-design/{CURRENT_VERSION}\r\n\
         Accept: application/vnd.github+json\r\n\
         X-GitHub-Api-Version: 2022-11-28\r\n\
         Accept-Encoding: identity\r\n\
         Connection: close\r\n\r\n"
    );
    let mut writer = connection.output_stream().into_write();
    writer
        .write_all(request.as_bytes())
        .map_err(|error| format!("HTTP write failed: {error}"))?;
    writer
        .flush()
        .map_err(|error| format!("HTTP flush failed: {error}"))?;

    let mut reader = connection.input_stream().into_read();
    let mut raw = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if raw.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        let remaining = MAX_RESPONSE_BYTES - raw.len();
        let to_read = remaining.min(buffer.len());
        match reader.read(&mut buffer[..to_read]) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buffer[..n]),
            Err(error) => return Err(format!("HTTP read failed: {error}")),
        }
    }

    let parsed = parse_http_response(&raw)?;
    if matches!(parsed.status, 301 | 302 | 307 | 308) {
        if redirects >= MAX_REDIRECTS {
            return Err("Too many redirects".into());
        }
        let location = parsed
            .location
            .ok_or_else(|| "Redirect missing Location header".to_string())?;
        let (next_host, next_path) = resolve_redirect(host, &location)?;
        return fetch_via_gio(&next_host, &next_path, redirects + 1);
    }
    let body = String::from_utf8(parsed.body).map_err(|error| format!("Invalid UTF-8: {error}"))?;
    Ok((parsed.status, body))
}

fn resolve_redirect(current_host: &str, location: &str) -> Result<(String, String), String> {
    let trimmed = location.trim();
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let (host_part, path_part) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        let host = host_part.split(':').next().unwrap_or(host_part);
        if host.is_empty() {
            return Err("Redirect URL has empty host".into());
        }
        return Ok((host.to_string(), path_part.to_string()));
    }
    if trimmed.starts_with('/') {
        return Ok((current_host.to_string(), trimmed.to_string()));
    }
    Err("Unsupported redirect URL".into())
}

fn fetch_via_curl(url: &str) -> Result<(u16, String), String> {
    let output = Command::new("curl")
        .args([
            "-sS",
            "-L",
            "--connect-timeout",
            "4",
            "--max-time",
            "6",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: turing-screen-design/{CURRENT_VERSION}"),
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
            "-w",
            "\n%{http_code}",
            url,
        ])
        .output()
        .map_err(|error| format!("curl failed: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("curl error: {}", stderr.trim()));
    }
    let text = String::from_utf8(output.stdout).map_err(|error| format!("Invalid UTF-8: {error}"))?;
    let (body, code) = text
        .rsplit_once('\n')
        .ok_or_else(|| "Unexpected curl output".to_string())?;
    let status: u16 = code
        .trim()
        .parse()
        .map_err(|_| format!("Invalid HTTP status code: {}", code.trim()))?;
    Ok((status, body.to_string()))
}

struct HttpResponse {
    status: u16,
    location: Option<String>,
    body: Vec<u8>,
}

fn parse_http_response(raw: &[u8]) -> Result<HttpResponse, String> {
    let (header_bytes, body_bytes) = split_headers_and_body(raw)
        .ok_or_else(|| "Malformed HTTP response".to_string())?;
    let headers_text =
        std::str::from_utf8(header_bytes).map_err(|error| format!("Invalid HTTP headers: {error}"))?;
    let mut lines = headers_text.lines();
    let status_line = lines
        .next()
        .ok_or_else(|| "Missing HTTP status line".to_string())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("Invalid HTTP status line: {status_line}"))?;

    let mut location = None;
    let mut chunked = false;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim();
            let value = value.trim();
            if name.eq_ignore_ascii_case("location") {
                location = Some(value.to_string());
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value
                    .split(',')
                    .any(|token| token.trim().eq_ignore_ascii_case("chunked"))
            {
                chunked = true;
            }
        }
    }

    let body = if chunked {
        decode_chunked(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    Ok(HttpResponse {
        status,
        location,
        body,
    })
}

fn split_headers_and_body(raw: &[u8]) -> Option<(&[u8], &[u8])> {
    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((&raw[..pos], &raw[pos + 4..]));
    }
    if let Some(pos) = raw.windows(2).position(|w| w == b"\n\n") {
        return Some((&raw[..pos], &raw[pos + 2..]));
    }
    None
}

fn decode_chunked(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        let rest = &input[pos..];
        let line_end = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "Malformed chunked response: missing size CRLF".to_string())?;
        let size_line = std::str::from_utf8(&rest[..line_end])
            .map_err(|_| "Malformed chunked response: invalid size encoding".to_string())?;
        let hex_size = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex_size, 16)
            .map_err(|_| format!("Malformed chunked response: invalid chunk size '{hex_size}'"))?;
        pos += line_end + 2;
        if size == 0 {
            break;
        }
        if pos + size > input.len() {
            return Err("Malformed chunked response: truncated chunk".into());
        }
        out.extend_from_slice(&input[pos..pos + size]);
        pos += size;
        if input[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else {
            return Err("Malformed chunked response: missing trailing CRLF".into());
        }
    }
    Ok(out)
}

pub fn parse_latest_release_json(body: &str) -> Result<RemoteRelease, String> {
    let value = parse_json(body)?;
    let JsonValue::Object(entries) = value else {
        return Err("Expected JSON object for release".into());
    };
    let tag = find_object_string(&entries, "tag_name")
        .ok_or_else(|| "Release missing tag_name".to_string())?;
    let version = Version::parse(tag)
        .ok_or_else(|| format!("Invalid release version tag: {tag}"))?;
    let url = find_object_string(&entries, "html_url")
        .filter(|u| u.starts_with("https://github.com/"))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{REPOSITORY_URL}/releases/tag/{tag}"));
    Ok(RemoteRelease {
        version,
        tag: tag.to_string(),
        url,
    })
}

pub fn parse_latest_tag_json(body: &str) -> Result<RemoteRelease, String> {
    let value = parse_json(body)?;
    let JsonValue::Array(items) = value else {
        return Err("Expected JSON array for tags".into());
    };
    let mut latest: Option<RemoteRelease> = None;
    for item in items {
        let JsonValue::Object(entries) = item else {
            continue;
        };
        let Some(tag) = find_object_string(&entries, "name") else {
            continue;
        };
        let Some(version) = Version::parse(tag) else {
            continue;
        };
        if latest
            .as_ref()
            .is_none_or(|current| version > current.version)
        {
            latest = Some(RemoteRelease {
                version,
                tag: tag.to_string(),
                url: format!("{REPOSITORY_URL}/releases/tag/{tag}"),
            });
        }
    }
    latest.ok_or_else(|| "No version tags found on GitHub".into())
}

enum JsonValue {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

fn find_object_string<'a>(entries: &'a [(String, JsonValue)], key: &str) -> Option<&'a str> {
    entries.iter().find_map(|(k, v)| match v {
        JsonValue::String(s) if k == key => Some(s.as_str()),
        _ => None,
    })
}

fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("Unexpected trailing data in JSON".into());
    }
    Ok(value)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => Ok(JsonValue::String(self.parse_string()?)),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(b) => Err(format!("Unexpected character '{}' in JSON", b as char)),
            None => Err("Unexpected end of JSON".into()),
        }
    }

    fn parse_literal(&mut self, expected: &[u8], value: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(value)
        } else {
            Err("Invalid JSON literal".into())
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err("Invalid JSON number".into()),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("Invalid JSON number fraction".into());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("Invalid JSON number exponent".into());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if self.pos == start {
            return Err("Invalid JSON number".into());
        }
        Ok(JsonValue::Number)
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("Expected ':' in JSON object".into());
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err("Expected ',' or '}' in JSON object".into()),
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err("Expected ',' or ']' in JSON array".into()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("Expected string in JSON".into());
        }
        self.pos += 1;
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                let slice = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                    .map_err(|_| "Invalid UTF-8 in JSON string".to_string())?;
                out.push_str(slice);
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                let slice = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                    .map_err(|_| "Invalid UTF-8 in JSON string".to_string())?;
                out.push_str(slice);
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "Unterminated escape in JSON string".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code_unit = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code_unit) {
                            if !self.bytes[self.pos..].starts_with(b"\\u") {
                                return Err("Missing low surrogate in JSON string".into());
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("Invalid low surrogate in JSON string".into());
                            }
                            let combined = 0x10000
                                + (((code_unit as u32) - 0xD800) << 10)
                                + ((low as u32) - 0xDC00);
                            let ch = char::from_u32(combined)
                                .ok_or_else(|| "Invalid Unicode scalar in JSON string".to_string())?;
                            out.push(ch);
                        } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                            return Err("Unexpected low surrogate in JSON string".into());
                        } else {
                            let ch = char::from_u32(code_unit as u32)
                                .ok_or_else(|| "Invalid Unicode escape in JSON string".to_string())?;
                            out.push(ch);
                        }
                    }
                    _ => return Err("Invalid escape sequence in JSON string".into()),
                }
                chunk_start = self.pos;
            } else if b < 0x20 {
                return Err("Unescaped control character in JSON string".into());
            } else {
                self.pos += 1;
            }
        }
        Err("Unterminated JSON string".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let end = self.pos + 4;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| "Truncated \\u escape in JSON string".to_string())?;
        let text = std::str::from_utf8(slice)
            .map_err(|_| "Invalid \\u escape in JSON string".to_string())?;
        let value = u16::from_str_radix(text, 16)
            .map_err(|_| "Invalid hex digits in \\u escape".to_string())?;
        self.pos = end;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_rejects_invalid_versions() {
        assert_eq!(
            Version::parse("v0.2.0"),
            Some(Version {
                major: 0,
                minor: 2,
                patch: 0,
                pre: None,
            })
        );
        assert_eq!(
            Version::parse("0.2.0"),
            Some(Version {
                major: 0,
                minor: 2,
                patch: 0,
                pre: None,
            })
        );
        assert_eq!(
            Version::parse("V1.10.3"),
            Some(Version {
                major: 1,
                minor: 10,
                patch: 3,
                pre: None,
            })
        );
        assert_eq!(
            Version::parse("0.2.0-rc.1"),
            Some(Version {
                major: 0,
                minor: 2,
                patch: 0,
                pre: Some("rc.1".into()),
            })
        );
        assert_eq!(
            Version::parse("1.2+build.42"),
            Some(Version {
                major: 1,
                minor: 2,
                patch: 0,
                pre: None,
            })
        );
        for invalid in ["", "latest", "v1", "1.2.3.4", "v1.x.3", "1.2.3-", "1..2"] {
            assert_eq!(Version::parse(invalid), None, "expected None for {invalid}");
        }
    }

    #[test]
    fn orders_versions_numerically_and_by_prerelease() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.10.0") > v("0.2.0"));
        assert!(v("0.2.0") > v("0.2.0-rc.1"));
        assert!(v("0.2.0-rc.10") > v("0.2.0-rc.2"));
        assert!(v("0.2.0-alpha.1") < v("0.2.0-alpha.beta"));
        assert!(v("0.2.0") > v("0.1.0"));
        assert_eq!(v("0.2.0"), v("v0.2.0+meta"));
    }

    #[test]
    fn parses_release_json_without_shadowing_nested_fields() {
        let payload = r#"{
            "author": {
                "login": "cmagnani",
                "html_url": "https://github.com/cmagnani",
                "tag_name": "v99.99.99"
            },
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/cmagnani/turing-screen-design/releases/tag/v0.3.0",
            "body": "Notes with \"quotes\", newline\n and emoji \uD83D\uDE80!",
            "assets": [{"name": "bundle.tgz", "size": 12345}]
        }"#;
        let release = parse_latest_release_json(payload).unwrap();
        assert_eq!(release.tag, "v0.3.0");
        assert_eq!(release.version, Version::parse("0.3.0").unwrap());
        assert_eq!(
            release.url,
            "https://github.com/cmagnani/turing-screen-design/releases/tag/v0.3.0"
        );

        let fallback_payload = r#"{
            "tag_name": "v0.4.0",
            "html_url": "https://evil.example/fake"
        }"#;
        let fallback = parse_latest_release_json(fallback_payload).unwrap();
        assert_eq!(
            fallback.url,
            format!("{REPOSITORY_URL}/releases/tag/v0.4.0")
        );

        let missing_url = r#"{"tag_name": "v0.5.0"}"#;
        assert_eq!(
            parse_latest_release_json(missing_url).unwrap().url,
            format!("{REPOSITORY_URL}/releases/tag/v0.5.0")
        );
    }

    #[test]
    fn parses_tags_json_and_picks_highest_version() {
        let payload = r#"[
            {"name": "nightly", "commit": {"sha": "abc"}},
            {"name": "v0.1.0", "commit": {"sha": "111"}},
            {"name": "v0.10.0", "commit": {"sha": "222"}},
            {"name": "v0.9.0", "commit": {"sha": "333"}}
        ]"#;
        let release = parse_latest_tag_json(payload).unwrap();
        assert_eq!(release.tag, "v0.10.0");
        assert_eq!(
            release.url,
            format!("{REPOSITORY_URL}/releases/tag/v0.10.0")
        );
    }

    #[test]
    fn parses_http_responses_including_chunked_and_redirects() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"tag_name\":\"v0.2.0\"}";
        let res = parse_http_response(plain).unwrap();
        assert_eq!(res.status, 200);
        assert_eq!(res.body, br#"{"tag_name":"v0.2.0"}"#);

        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n6;ext=1\r\n{\"ok\":\r\n5\r\ntrue}\r\n0\r\n\r\n";
        let res = parse_http_response(chunked).unwrap();
        assert_eq!(res.status, 200);
        assert_eq!(res.body, br#"{"ok":true}"#);

        let not_found = b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n{}";
        let res = parse_http_response(not_found).unwrap();
        assert_eq!(res.status, 404);

        let redirect = b"HTTP/1.1 302 Found\r\nlocation: https://api.github.com/other/path\r\n\r\n";
        let res = parse_http_response(redirect).unwrap();
        assert_eq!(res.status, 302);
        assert_eq!(
            res.location.as_deref(),
            Some("https://api.github.com/other/path")
        );
    }

    #[test]
    fn update_state_reports_available_update_only_when_newer() {
        let current = current_version();
        let newer = RemoteRelease {
            version: Version {
                major: current.major,
                minor: current.minor + 1,
                patch: 0,
                pre: None,
            },
            tag: format!("v{}.{}.0", current.major, current.minor + 1),
            url: RELEASES_URL.into(),
        };
        let same = RemoteRelease {
            version: current.clone(),
            tag: current_tag(),
            url: RELEASES_URL.into(),
        };
        let older = RemoteRelease {
            version: Version {
                major: 0,
                minor: 0,
                patch: 1,
                pre: None,
            },
            tag: "v0.0.1".into(),
            url: RELEASES_URL.into(),
        };

        assert_eq!(UpdateState::Checking.available_update(), None);
        assert_eq!(UpdateState::Failed("offline".into()).available_update(), None);
        assert_eq!(UpdateState::Checked(same).available_update(), None);
        if older.version < current {
            assert_eq!(UpdateState::Checked(older).available_update(), None);
        }
        assert_eq!(
            UpdateState::Checked(newer.clone()).available_update(),
            Some(&newer)
        );
    }
}
