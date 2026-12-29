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
    /// Parses a semantic version string with an optional `v` or `V` prefix, pre-release suffix, and build metadata.
    /// - `input`: raw version or tag text to parse.
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        // Choice: accept both `v`/`V`-prefixed tags and bare version strings.
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        // Choice: strip `+build` metadata because it does not affect SemVer precedence.
        let without_build = without_v.split('+').next()?;
        let (core, pre) = match without_build.split_once('-') {
            // Split the core version from a non-empty pre-release suffix.
            Some((core, pre)) => {
                // Reject trailing hyphens with no pre-release identifier.
                if pre.is_empty() {
                    return None;
                }
                (core, Some(pre.to_string()))
            }
            // Keep the full string as the core version when no pre-release suffix is present.
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parse_digits(parts.next()?)?;
        let minor = parse_digits(parts.next()?)?;
        let patch = match parts.next() {
            // Parse the explicit patch component when provided.
            Some(part) => parse_digits(part)?,
            // Choice: default omitted patch components (such as `1.2`) to `0`.
            None => 0,
        };
        // Reject versions with more than three dot-separated core components.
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

/// Parses a non-empty slice of ASCII decimal digits into a `u64`.
/// - `part`: numeric component text to validate and parse.
fn parse_digits(part: &str) -> Option<u64> {
    // Reject empty strings and non-digit bytes so signs like `+` or `-` are disallowed.
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

impl fmt::Display for Version {
    /// Formats this `Version` as `major.minor.patch` with an optional `-pre` suffix.
    /// - `f`: destination formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        // Append the pre-release identifier only when one is present.
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl Ord for Version {
    /// Compares this `Version` against `other` using semantic version precedence.
    /// - `other`: version to compare with.
    fn cmp(&self, other: &Self) -> Ordering {
        // Choice: compare numeric core fields first, then break ties by pre-release rules.
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_prerelease(self.pre.as_deref(), other.pre.as_deref()))
    }
}

impl PartialOrd for Version {
    /// Returns the ordering between this `Version` and `other`.
    /// - `other`: version to compare with.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Compares two optional dot-separated pre-release strings using SemVer precedence.
/// - `left`: optional pre-release string from the left version.
/// - `right`: optional pre-release string from the right version.
fn compare_prerelease(left: Option<&str>, right: Option<&str>) -> Ordering {
    match (left, right) {
        // Treat two releases without pre-release identifiers as equal.
        (None, None) => Ordering::Equal,
        // Choice: a stable release ranks higher than any pre-release.
        (None, Some(_)) => Ordering::Greater,
        // A pre-release ranks lower than a stable release.
        (Some(_), None) => Ordering::Less,
        // Compare dot-separated pre-release identifiers from left to right.
        (Some(left), Some(right)) => {
            let mut l_parts = left.split('.');
            let mut r_parts = right.split('.');
            loop {
                match (l_parts.next(), r_parts.next()) {
                    // All compared identifiers matched equally.
                    (None, None) => return Ordering::Equal,
                    // A shorter identifier list precedes a longer one when prior parts match.
                    (None, Some(_)) => return Ordering::Less,
                    // A longer identifier list ranks higher when prior parts match.
                    (Some(_), None) => return Ordering::Greater,
                    // Compare the next pair of corresponding identifiers.
                    (Some(l), Some(r)) => {
                        let ord = match (parse_digits(l), parse_digits(r)) {
                            // Compare two purely numeric identifiers by integer value.
                            (Some(ln), Some(rn)) => ln.cmp(&rn),
                            // Choice: numeric identifiers rank below alphanumeric ones per SemVer.
                            (Some(_), None) => Ordering::Less,
                            // Alphanumeric identifiers rank above numeric ones.
                            (None, Some(_)) => Ordering::Greater,
                            // Compare non-numeric identifiers lexically in ASCII order.
                            (None, None) => l.cmp(r),
                        };
                        // Return at the first differing identifier.
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

/// Returns the running application version parsed from `CURRENT_VERSION`.
pub fn current_version() -> Version {
    // Choice: fall back to `0.0.0` if the compiled version string cannot be parsed.
    Version::parse(CURRENT_VERSION).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: None,
    })
}

/// Returns the running application version formatted as a `v`-prefixed Git tag.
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
    /// Reports whether this `RemoteRelease` has a strictly newer version than `current`.
    /// - `current`: baseline version to compare against.
    pub fn is_newer_than(&self, current: &Version) -> bool {
        self.version > *current
    }

    /// Reports whether this `RemoteRelease` is newer than the running application version.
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
    /// Returns the remote release in this `UpdateState` if it is newer than the current version.
    pub fn available_update(&self) -> Option<&RemoteRelease> {
        match self {
            // Expose the release only when a completed check found a newer version.
            Self::Checked(release) if release.is_newer_than_current() => Some(release),
            // Return `None` while checking, on failure, or when already up to date.
            _ => None,
        }
    }
}

/// Fetches the latest application release from GitHub, falling back to tags when no release exists.
pub fn fetch_latest_release() -> Result<RemoteRelease, String> {
    let (status, body) = http_get_github(LATEST_RELEASE_PATH)?;
    // Parse the release payload directly on HTTP `200`.
    if status == 200 {
        return parse_latest_release_json(&body);
    }
    // Choice: fall back to the tags endpoint when no published GitHub release exists.
    if status == 404 {
        let (tags_status, tags_body) = http_get_github(TAGS_PATH)?;
        // Parse the highest valid version tag on HTTP `200`.
        if tags_status == 200 {
            return parse_latest_tag_json(&tags_body);
        }
        // Surface any unexpected HTTP status from the tags fallback request.
        return Err(format!("GitHub HTTP {tags_status}"));
    }
    // Surface any unexpected HTTP status from the latest release request.
    Err(format!("GitHub HTTP {status}"))
}

/// Sends a GitHub API `GET` request via `gio` TLS sockets with a `curl` fallback.
/// - `path`: request path relative to `GITHUB_API_HOST`.
fn http_get_github(path: &str) -> Result<(u16, String), String> {
    match fetch_via_gio(GITHUB_API_HOST, path, 0) {
        // Return the `gio` response immediately when it succeeds.
        Ok(response) => Ok(response),
        // Choice: retry through `curl` if `gio` fails, combining both error messages on failure.
        Err(gio_error) => {
            let url = format!("https://{GITHUB_API_HOST}{path}");
            fetch_via_curl(&url).map_err(|curl_error| format!("{gio_error}; {curl_error}"))
        }
    }
}

/// Performs an HTTPS `GET` request through `gio::SocketClient`, following up to `MAX_REDIRECTS` redirects.
/// - `host`: remote TLS hostname to connect to.
/// - `path`: HTTP request target path.
/// - `redirects`: number of redirects already followed.
fn fetch_via_gio(host: &str, path: &str, redirects: usize) -> Result<(u16, String), String> {
    let client = gio::SocketClient::new();
    client.set_tls(true);
    // Choice: use an 8-second socket timeout so update checks fail promptly when offline.
    client.set_timeout(8);
    let connection = client
        .connect_to_host(host, 443, gio::Cancellable::NONE)
        .map_err(|error| format!("TLS connect failed: {error}"))?;
    // Choice: request `identity` encoding and `Connection: close` to keep response parsing minimal.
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
        // Choice: stop reading at `MAX_RESPONSE_BYTES` to bound memory usage.
        if raw.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        let remaining = MAX_RESPONSE_BYTES - raw.len();
        let to_read = remaining.min(buffer.len());
        match reader.read(&mut buffer[..to_read]) {
            // Stop reading when the remote peer closes the stream.
            Ok(0) => break,
            // Append the newly read chunk to the raw response buffer.
            Ok(n) => raw.extend_from_slice(&buffer[..n]),
            // Abort on any socket read error.
            Err(error) => return Err(format!("HTTP read failed: {error}")),
        }
    }

    let parsed = parse_http_response(&raw)?;
    // Follow standard HTTP redirect status codes.
    if matches!(parsed.status, 301 | 302 | 307 | 308) {
        // Guard against redirect loops by enforcing `MAX_REDIRECTS`.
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

/// Resolves a redirect `Location` header into a target `(host, path)` pair.
/// - `current_host`: hostname reused for root-relative redirects.
/// - `location`: raw `Location` header value.
fn resolve_redirect(current_host: &str, location: &str) -> Result<(String, String), String> {
    let trimmed = location.trim();
    // Choice: only permit HTTPS absolute redirects to avoid downgrading to plaintext HTTP.
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let (host_part, path_part) = match rest.find('/') {
            // Split host and path at the first slash.
            Some(index) => (&rest[..index], &rest[index..]),
            // Default to the root path when no slash follows the host.
            None => (rest, "/"),
        };
        let host = host_part.split(':').next().unwrap_or(host_part);
        // Reject malformed redirect URLs with an empty host.
        if host.is_empty() {
            return Err("Redirect URL has empty host".into());
        }
        return Ok((host.to_string(), path_part.to_string()));
    }
    // Reuse the current host for root-relative redirects.
    if trimmed.starts_with('/') {
        return Ok((current_host.to_string(), trimmed.to_string()));
    }
    // Reject unsupported schemes or non-root-relative redirect values.
    Err("Unsupported redirect URL".into())
}

/// Performs an HTTPS `GET` request via the `curl` binary and returns its status code and body.
/// - `url`: full HTTPS URL to request.
fn fetch_via_curl(url: &str) -> Result<(u16, String), String> {
    // Choice: enforce short connect/total timeouts and append the status code on the final line.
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
    // Return trimmed `curl` stderr when the process exits with a failure status.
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

/// Parses a raw HTTP response into its status code, optional `Location` header, and decoded body.
/// - `raw`: raw HTTP response bytes read from the socket.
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
        // Parse only lines containing a `name: value` header separator.
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim();
            let value = value.trim();
            // Capture the redirect target header case-insensitively.
            if name.eq_ignore_ascii_case("location") {
                location = Some(value.to_string());
            // Detect chunked transfer encoding across any comma-separated tokens.
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value
                    .split(',')
                    .any(|token| token.trim().eq_ignore_ascii_case("chunked"))
            {
                chunked = true;
            }
        }
    }

    // Decode chunked transfer framing when indicated by the response headers.
    let body = if chunked {
        decode_chunked(body_bytes)?
    // Preserve raw body bytes when the response is not chunked.
    } else {
        body_bytes.to_vec()
    };
    Ok(HttpResponse {
        status,
        location,
        body,
    })
}

/// Splits a raw HTTP response into header and body slices at the first blank line.
/// - `raw`: raw HTTP response bytes to split.
fn split_headers_and_body(raw: &[u8]) -> Option<(&[u8], &[u8])> {
    // Prefer the standard CRLF header-body separator.
    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((&raw[..pos], &raw[pos + 4..]));
    }
    // Choice: also accept LF-only separators for lenient parsing of non-standard responses.
    if let Some(pos) = raw.windows(2).position(|w| w == b"\n\n") {
        return Some((&raw[..pos], &raw[pos + 2..]));
    }
    // Return `None` when no header terminator is present.
    None
}

/// Decodes an HTTP chunked transfer-encoded payload into contiguous bytes.
/// - `input`: raw chunked body bytes following the HTTP headers.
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
        // Choice: ignore optional chunk extensions after `;` when reading the hex size.
        let hex_size = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex_size, 16)
            .map_err(|_| format!("Malformed chunked response: invalid chunk size '{hex_size}'"))?;
        pos += line_end + 2;
        // Stop decoding at the terminating zero-length chunk.
        if size == 0 {
            break;
        }
        // Reject chunks that extend past the end of the input buffer.
        if pos + size > input.len() {
            return Err("Malformed chunked response: truncated chunk".into());
        }
        out.extend_from_slice(&input[pos..pos + size]);
        pos += size;
        // Consume the required CRLF terminator after each chunk payload.
        if input[pos..].starts_with(b"\r\n") {
            pos += 2;
        // Fail when a chunk is missing its trailing CRLF.
        } else {
            return Err("Malformed chunked response: missing trailing CRLF".into());
        }
    }
    Ok(out)
}

/// Parses a GitHub latest-release JSON object into a `RemoteRelease`.
/// - `body`: JSON response body from the GitHub releases endpoint.
pub fn parse_latest_release_json(body: &str) -> Result<RemoteRelease, String> {
    let value = parse_json(body)?;
    // Require the top-level release payload to be a JSON object.
    let JsonValue::Object(entries) = value else {
        return Err("Expected JSON object for release".into());
    };
    let tag = find_object_string(&entries, "tag_name")
        .ok_or_else(|| "Release missing tag_name".to_string())?;
    let version = Version::parse(tag)
        .ok_or_else(|| format!("Invalid release version tag: {tag}"))?;
    // Choice: trust `html_url` only under `https://github.com/`, otherwise construct the release tag URL.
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

/// Parses a GitHub tags JSON array and returns the highest valid semantic version tag.
/// - `body`: JSON response body from the GitHub tags endpoint.
pub fn parse_latest_tag_json(body: &str) -> Result<RemoteRelease, String> {
    let value = parse_json(body)?;
    // Require the top-level tags payload to be a JSON array.
    let JsonValue::Array(items) = value else {
        return Err("Expected JSON array for tags".into());
    };
    let mut latest: Option<RemoteRelease> = None;
    for item in items {
        // Ignore non-object entries in the tags array.
        let JsonValue::Object(entries) = item else {
            continue;
        };
        // Ignore tag objects that lack a string `name` field.
        let Some(tag) = find_object_string(&entries, "name") else {
            continue;
        };
        // Choice: ignore tags that do not parse as valid semantic versions.
        let Some(version) = Version::parse(tag) else {
            continue;
        };
        // Replace the current best release when this tag has a higher version.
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

/// Finds the first string value associated with `key` in a JSON object entry slice.
/// - `entries`: parsed `(key, value)` pairs belonging to a JSON object.
/// - `key`: property name to look up.
fn find_object_string<'a>(entries: &'a [(String, JsonValue)], key: &str) -> Option<&'a str> {
    entries.iter().find_map(|(k, v)| match v {
        // Return the string value when both the key name and value type match.
        JsonValue::String(s) if k == key => Some(s.as_str()),
        // Skip non-matching keys and non-string values.
        _ => None,
    })
}

/// Parses a complete JSON document string into a `JsonValue`.
/// - `input`: raw JSON text to parse.
fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    // Reject trailing non-whitespace bytes after the root JSON value.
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
    /// Advances `self` past ASCII JSON whitespace bytes.
    fn skip_ws(&mut self) {
        // Loop while bytes remain at the current cursor position.
        while let Some(&b) = self.bytes.get(self.pos) {
            // Consume standard JSON whitespace characters (` `, `\t`, `\r`, `\n`).
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            // Stop at the first non-whitespace byte.
            } else {
                break;
            }
        }
    }

    /// Returns the byte at the current cursor position of `self` without advancing.
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Parses the next JSON value starting at the cursor position of `self`.
    /// - `depth`: current nesting depth used to guard against excessive recursion.
    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        // Choice: limit nesting depth to `64` to prevent stack overflow on malicious payloads.
        if depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        self.skip_ws();
        match self.peek() {
            // Dispatch object parsing.
            Some(b'{') => self.parse_object(depth + 1),
            // Dispatch array parsing.
            Some(b'[') => self.parse_array(depth + 1),
            // Dispatch quoted string parsing.
            Some(b'"') => Ok(JsonValue::String(self.parse_string()?)),
            // Match the `true` boolean literal.
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool),
            // Match the `false` boolean literal.
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool),
            // Match the `null` literal.
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            // Dispatch numeric token parsing.
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            // Report any unexpected leading byte.
            Some(b) => Err(format!("Unexpected character '{}' in JSON", b as char)),
            // Report unexpected end of input.
            None => Err("Unexpected end of JSON".into()),
        }
    }

    /// Consumes an exact JSON literal keyword from `self` and returns `value`.
    /// - `expected`: literal byte slice to match.
    /// - `value`: `JsonValue` returned when the literal matches.
    fn parse_literal(&mut self, expected: &[u8], value: JsonValue) -> Result<JsonValue, String> {
        // Advance past the literal when the upcoming bytes match exactly.
        if self.bytes[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(value)
        // Fail when the input does not match the expected keyword.
        } else {
            Err("Invalid JSON literal".into())
        }
    }

    /// Validates and skips a JSON number token at the cursor position of `self`.
    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        // Consume an optional leading minus sign.
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            // Choice: consume a single `0` without trailing digits to forbid leading zeroes per JSON.
            Some(b'0') => self.pos += 1,
            // Consume a non-zero leading digit followed by any remaining digits.
            Some(b'1'..=b'9') => {
                // Consume all subsequent integer digits.
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            // Reject numbers missing a valid integer part.
            _ => return Err("Invalid JSON number".into()),
        }
        // Parse an optional fractional component.
        if self.peek() == Some(b'.') {
            self.pos += 1;
            // Require at least one digit after the decimal point.
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("Invalid JSON number fraction".into());
            }
            // Consume all remaining fractional digits.
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        // Parse an optional exponent component.
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            // Consume an optional `+` or `-` exponent sign.
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            // Require at least one digit in the exponent.
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("Invalid JSON number exponent".into());
            }
            // Consume all remaining exponent digits.
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        // Defensively reject empty number tokens.
        if self.pos == start {
            return Err("Invalid JSON number".into());
        }
        Ok(JsonValue::Number)
    }

    /// Parses a JSON object starting at `{` from `self`.
    /// - `depth`: nesting depth passed to child value parses.
    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        // Return immediately for an empty object.
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            // Require a colon separating each key from its value.
            if self.peek() != Some(b':') {
                return Err("Expected ':' in JSON object".into());
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                // Consume a comma and continue parsing the next entry.
                Some(b',') => self.pos += 1,
                // Consume the closing brace and return the completed object.
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                // Reject any unexpected delimiter or EOF.
                _ => return Err("Expected ',' or '}' in JSON object".into()),
            }
        }
    }

    /// Parses a JSON array starting at `[` from `self`.
    /// - `depth`: nesting depth passed to child value parses.
    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        // Return immediately for an empty array.
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                // Consume a comma and continue parsing the next element.
                Some(b',') => self.pos += 1,
                // Consume the closing bracket and return the completed array.
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                // Reject any unexpected delimiter or EOF.
                _ => return Err("Expected ',' or ']' in JSON array".into()),
            }
        }
    }

    /// Parses a double-quoted JSON string with escape decoding from `self`.
    fn parse_string(&mut self) -> Result<String, String> {
        // Require an opening double quote.
        if self.peek() != Some(b'"') {
            return Err("Expected string in JSON".into());
        }
        self.pos += 1;
        let mut out = String::new();
        // Choice: track `chunk_start` to copy unescaped UTF-8 spans in bulk rather than byte by byte.
        let mut chunk_start = self.pos;
        // Scan until the closing quote or end of input.
        while let Some(&b) = self.bytes.get(self.pos) {
            // Flush the trailing unescaped slice and return on the closing quote.
            if b == b'"' {
                let slice = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                    .map_err(|_| "Invalid UTF-8 in JSON string".to_string())?;
                out.push_str(slice);
                self.pos += 1;
                return Ok(out);
            }
            // Flush preceding unescaped bytes and decode the escape sequence.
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
                    // Decode escaped double quote.
                    b'"' => out.push('"'),
                    // Decode escaped backslash.
                    b'\\' => out.push('\\'),
                    // Decode escaped forward slash.
                    b'/' => out.push('/'),
                    // Decode escaped backspace control character.
                    b'b' => out.push('\u{0008}'),
                    // Decode escaped form feed control character.
                    b'f' => out.push('\u{000C}'),
                    // Decode escaped newline.
                    b'n' => out.push('\n'),
                    // Decode escaped carriage return.
                    b'r' => out.push('\r'),
                    // Decode escaped horizontal tab.
                    b't' => out.push('\t'),
                    // Decode a `\uXXXX` Unicode escape, including UTF-16 surrogate pairs.
                    b'u' => {
                        let code_unit = self.parse_hex4()?;
                        // Combine high surrogates with the following low surrogate escape.
                        if (0xD800..=0xDBFF).contains(&code_unit) {
                            // Require a `\u` escape immediately after a high surrogate.
                            if !self.bytes[self.pos..].starts_with(b"\\u") {
                                return Err("Missing low surrogate in JSON string".into());
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            // Verify the second code unit lies in the UTF-16 low-surrogate range.
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("Invalid low surrogate in JSON string".into());
                            }
                            let combined = 0x10000
                                + (((code_unit as u32) - 0xD800) << 10)
                                + ((low as u32) - 0xDC00);
                            let ch = char::from_u32(combined)
                                .ok_or_else(|| "Invalid Unicode scalar in JSON string".to_string())?;
                            out.push(ch);
                        // Reject lone low surrogates without a preceding high surrogate.
                        } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                            return Err("Unexpected low surrogate in JSON string".into());
                        // Convert Basic Multilingual Plane code units directly to `char`.
                        } else {
                            let ch = char::from_u32(code_unit as u32)
                                .ok_or_else(|| "Invalid Unicode escape in JSON string".to_string())?;
                            out.push(ch);
                        }
                    }
                    // Reject unrecognized escape sequences.
                    _ => return Err("Invalid escape sequence in JSON string".into()),
                }
                chunk_start = self.pos;
            // Reject unescaped ASCII control characters per the JSON specification.
            } else if b < 0x20 {
                return Err("Unescaped control character in JSON string".into());
            // Advance past ordinary unescaped bytes.
            } else {
                self.pos += 1;
            }
        }
        Err("Unterminated JSON string".into())
    }

    /// Parses four hexadecimal digits from `self` into a UTF-16 `u16` code unit.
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
