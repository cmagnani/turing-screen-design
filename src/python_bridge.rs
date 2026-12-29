use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::i18n::tr;

const INSTALL_AND_TEST_SCRIPT: &str = r##"root="$1"
staged="$2"
base="$3"
themes="$root/res/themes"
if [ ! -d "$themes" ] || { [ ! -f "$root/config.yaml" ] && [ ! -f "$root/main.py" ] && [ ! -f "$root/theme-editor.py" ]; }; then
    exit 66
fi
marker=".turing-screen-design-managed"
name="$base"
if [ -e "$themes/$name" ] && [ -f "$themes/$name/$marker" ]; then
    tmp="$themes/.turing-tmp-$$"
    rm -rf -- "$tmp"
    cp -R -- "$staged" "$tmp"
    : > "$tmp/$marker"
    chmod -R a+rX -- "$tmp"
    rm -rf -- "$themes/$name"
    mv -- "$tmp" "$themes/$name"
else
    if [ -e "$themes/$name" ]; then
        i=2
        while [ "$i" -le 1000 ]; do
            candidate="$base-$i"
            if [ ! -e "$themes/$candidate" ]; then
                name="$candidate"
                break
            fi
            i=$((i + 1))
        done
        if [ -e "$themes/$name" ]; then
            printf '%s\n' "Could not choose a unique theme folder name" >&2
            exit 73
        fi
    fi
    dest="$themes/$name"
    cp -R -- "$staged" "$dest"
    : > "$dest/$marker"
    chmod -R a+rX -- "$dest"
fi
cd -- "$root"

python3 - "$root/config.yaml" "$name" <<'PYEOF'
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

cfg = Path(sys.argv[1])
if cfg.is_symlink():
    cfg = cfg.resolve()
theme = sys.argv[2]

def format_yaml_scalar(value: str) -> str:
    lower = value.lower()
    is_num = False
    try:
        float(value)
        is_num = True
    except ValueError:
        pass
    if (
        re.fullmatch(r"[A-Za-z0-9._-]+", value)
        and lower not in {"true", "false", "yes", "no", "on", "off", "null", "~"}
        and not is_num
    ):
        return value
    return "'" + value.replace("'", "''") + "'"

def split_comment(body: str):
    quote = None
    i = 0
    while i < len(body):
        ch = body[i]
        if quote is not None:
            if ch == quote:
                if quote == "'" and i + 1 < len(body) and body[i + 1] == "'":
                    i += 2
                    continue
                if quote == '"' and i > 0 and body[i - 1] == "\\":
                    i += 1
                    continue
                quote = None
        else:
            if ch in ("'", '"'):
                quote = ch
            elif ch == "#" and (i == 0 or body[i - 1].isspace()):
                return body[:i], body[i:]
        i += 1
    return body, ""

def replace_theme_line(line: str, formatted: str) -> str:
    m = re.match(r"^(\ufeff?[ \t]*THEME[ \t]*:)([^\r\n]*)(\r?\n?)$", line)
    if not m:
        return line
    prefix, rest, eol = m.group(1), m.group(2), m.group(3)
    val_part, comment = split_comment(rest)
    if comment:
        stripped = val_part.rstrip(" \t")
        trail = val_part[len(stripped):]
        return f"{prefix} {formatted}{trail}{comment}{eol}"
    return f"{prefix} {formatted}{eol}"

formatted = format_yaml_scalar(theme)
existed = cfg.exists()
lines = cfg.read_text(encoding="utf-8").splitlines(keepends=True) if existed else []

config_idx = None
top_theme_indices = []
for idx, line in enumerate(lines):
    check = line.lstrip("\ufeff") if idx == 0 else line
    if not check.strip():
        continue
    stripped = check.lstrip(" \t")
    if stripped.startswith("#"):
        continue
    if check[0] in (" ", "\t"):
        continue
    if re.match(r"^config[ \t]*:(?:[ \t]*(?:#.*)?\r?\n?)?$", check):
        config_idx = idx
        break
    if re.match(r"^THEME[ \t]*:", check):
        top_theme_indices.append(idx)

if config_idx is not None:
    theme_indices = []
    child_indent = "  "
    found_child_indent = False
    for idx in range(config_idx + 1, len(lines)):
        line = lines[idx]
        if not line.strip():
            continue
        stripped = line.lstrip(" \t")
        if stripped.startswith("#"):
            continue
        if line[0] not in (" ", "\t"):
            break
        if not found_child_indent:
            child_indent = line[: len(line) - len(stripped)]
            found_child_indent = True
        if re.match(r"^[ \t]+THEME[ \t]*:", line):
            theme_indices.append(idx)
    if theme_indices:
        last_idx = theme_indices[-1]
        lines[last_idx] = replace_theme_line(lines[last_idx], formatted)
        for dup_idx in reversed(theme_indices[:-1]):
            del lines[dup_idx]
    else:
        if lines[config_idx] and not lines[config_idx].endswith("\n"):
            lines[config_idx] += "\n"
        lines.insert(config_idx + 1, f"{child_indent}THEME: {formatted}\n")
elif top_theme_indices:
    last_idx = top_theme_indices[-1]
    lines[last_idx] = replace_theme_line(lines[last_idx], formatted)
    for dup_idx in reversed(top_theme_indices[:-1]):
        del lines[dup_idx]
else:
    if lines and not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    lines.append(f"config:\n  THEME: {formatted}\n")

cfg.parent.mkdir(parents=True, exist_ok=True)
fd, tmp_name = tempfile.mkstemp(dir=str(cfg.parent), prefix=".config-tmp-")
try:
    with os.fdopen(fd, "w", encoding="utf-8") as handle:
        handle.writelines(lines)
    if existed:
        shutil.copymode(cfg, tmp_name)
    os.replace(tmp_name, cfg)
except Exception:
    try:
        os.unlink(tmp_name)
    except OSError:
        pass
    raise
PYEOF

printf 'TURING_INSTALLED_THEME=%s\n' "$name"

if [ -n "${TURING_SYSTEMD_USER_SERVICE:-}" ]; then
    printf 'TURING_METHOD=user-systemd\nTURING_SERVICE=%s\n' "$TURING_SYSTEMD_USER_SERVICE"
    exit 0
fi

svc="${TURING_SYSTEMD_SERVICE:-}"
real_root="$(readlink -f -- "$root" 2>/dev/null || printf '%s' "$root")"

if [ -z "$svc" ] && command -v systemctl >/dev/null 2>&1; then
    for cmdfile in $(grep -al 'main\.py' /proc/[0-9]*/cmdline 2>/dev/null || true); do
        pid_dir="$(dirname -- "$cmdfile")"
        if [ "$pid_dir" = "/proc/$$" ]; then
            continue
        fi
        proc_cwd="$(readlink -f -- "$pid_dir/cwd" 2>/dev/null || true)"
        proc_cmd="$(cat "$cmdfile" 2>/dev/null | tr '\0' ' ' || true)"
        matched=0
        if [ -n "$proc_cwd" ] && [ "$proc_cwd" = "$real_root" ]; then
            matched=1
        else
            case "$proc_cmd" in
                *"$root"/*|*"$real_root"/*) matched=1 ;;
            esac
        fi
        if [ "$matched" -eq 1 ]; then
            detected_svc="$(cat "$pid_dir/cgroup" 2>/dev/null | sed -n 's|.*/system\.slice/\([^/]*\.service\).*|\1|p' | head -n 1 || true)"
            if [ -n "$detected_svc" ]; then
                svc="$detected_svc"
                break
            fi
        fi
    done
fi

if [ -n "$svc" ] && command -v systemctl >/dev/null 2>&1; then
    systemctl restart -- "$svc"
    printf 'TURING_METHOD=systemd\nTURING_SERVICE=%s\n' "$svc"
    exit 0
fi

if command -v rc-service >/dev/null 2>&1 && [ -d /etc/init.d ]; then
    rc_svc=""
    for init_script in /etc/init.d/*; do
        if [ -f "$init_script" ] && [ -x "$init_script" ] && grep -Fl -- "$real_root" "$init_script" >/dev/null 2>&1; then
            rc_svc="$(basename -- "$init_script")"
            break
        fi
    done
    if [ -n "$rc_svc" ]; then
        rc-service "$rc_svc" restart
        printf 'TURING_METHOD=openrc\nTURING_SERVICE=%s\n' "$rc_svc"
        exit 0
    fi
fi

if [ ! -f "$root/theme-editor.py" ]; then
    printf 'TURING_METHOD=config-only\n'
    exit 0
fi

printf 'TURING_METHOD=editor\n'
py=""
py_mode="${TURING_PYTHON_MODE:-}"
py_bin="${TURING_PYTHON_BIN:-}"

if [ "$py_mode" = "uv" ] && [ -n "$py_bin" ]; then
    if [ -x "$py_bin" ] || command -v "$py_bin" >/dev/null 2>&1; then
        exec "$py_bin" run theme-editor.py "$name"
    fi
elif [ "$py_mode" = "poetry" ] && [ -n "$py_bin" ]; then
    if [ -x "$py_bin" ] || command -v "$py_bin" >/dev/null 2>&1; then
        exec "$py_bin" run python theme-editor.py "$name"
    fi
elif [ "$py_mode" = "venv" ] && [ -n "$py_bin" ]; then
    if [ -x "$py_bin/bin/python3" ]; then
        py="$py_bin/bin/python3"
    elif [ -x "$py_bin/bin/python" ]; then
        py="$py_bin/bin/python"
    fi
elif [ "$py_mode" = "bin" ] && [ -n "$py_bin" ]; then
    if [ -x "$py_bin" ] || command -v "$py_bin" >/dev/null 2>&1; then
        py="$py_bin"
    fi
fi

if [ -z "$py" ]; then
    for vdir in "$root/.venv" "$root/venv" "$root/env"; do
        if [ -x "$vdir/bin/python3" ]; then
            py="$vdir/bin/python3"
            break
        elif [ -x "$vdir/bin/python" ]; then
            py="$vdir/bin/python"
            break
        fi
    done
fi

if [ -z "$py" ]; then
    for cfg in "$root"/*/pyvenv.cfg "$root"/.*/pyvenv.cfg; do
        if [ -f "$cfg" ]; then
            vdir="$(dirname -- "$cfg")"
            if [ -x "$vdir/bin/python3" ]; then
                py="$vdir/bin/python3"
                break
            elif [ -x "$vdir/bin/python" ]; then
                py="$vdir/bin/python"
                break
            fi
        fi
    done
fi

if [ -z "$py" ]; then
    real_root="$(readlink -f -- "$root" 2>/dev/null || printf '%s' "$root")"
    for cmdfile in $(grep -al 'main\.py' /proc/[0-9]*/cmdline 2>/dev/null || true); do
        pid_dir="$(dirname -- "$cmdfile")"
        if [ "$pid_dir" = "/proc/$$" ]; then
            continue
        fi
        proc_cwd="$(readlink -f -- "$pid_dir/cwd" 2>/dev/null || true)"
        proc_cmd="$(cat "$cmdfile" 2>/dev/null | tr '\0' ' ' || true)"
        matched=0
        if [ -n "$proc_cwd" ] && [ "$proc_cwd" = "$real_root" ]; then
            matched=1
        else
            case "$proc_cmd" in
                *"$root"/*|*"$real_root"/*) matched=1 ;;
            esac
        fi
        if [ "$matched" -eq 1 ]; then
            proc_venv="$(cat "$pid_dir/environ" 2>/dev/null | tr '\0' '\n' | sed -n 's/^VIRTUAL_ENV=//p' | head -n 1 || true)"
            if [ -n "$proc_venv" ]; then
                if [ -x "$proc_venv/bin/python3" ]; then
                    py="$proc_venv/bin/python3"
                    break
                elif [ -x "$proc_venv/bin/python" ]; then
                    py="$proc_venv/bin/python"
                    break
                fi
            fi
            proc_exe="$(cat "$cmdfile" 2>/dev/null | tr '\0' '\n' | head -n 1 || true)"
            case "$proc_exe" in
                /*python*)
                    if [ -x "$proc_exe" ]; then
                        py="$proc_exe"
                        break
                    fi
                    ;;
            esac
        fi
    done
fi

if [ -z "$py" ] && [ -f "$root/pyproject.toml" ]; then
    poetry_bin=""
    if command -v poetry >/dev/null 2>&1; then
        poetry_bin="poetry"
    elif [ -x /root/.local/bin/poetry ]; then
        poetry_bin="/root/.local/bin/poetry"
    fi
    if [ -n "$poetry_bin" ]; then
        candidate="$("$poetry_bin" env info -e 2>/dev/null || true)"
        if [ -n "$candidate" ] && [ -x "$candidate" ]; then
            py="$candidate"
        fi
    fi
fi

if [ -z "$py" ] && [ -f "$root/uv.lock" ]; then
    uv_bin=""
    if command -v uv >/dev/null 2>&1; then
        uv_bin="uv"
    elif [ -x /root/.local/bin/uv ]; then
        uv_bin="/root/.local/bin/uv"
    fi
    if [ -n "$uv_bin" ]; then
        exec "$uv_bin" run theme-editor.py "$name"
    fi
fi

if [ -z "$py" ]; then
    py="python3"
fi
exec "$py" theme-editor.py "$name"
"##;

const DISPLAY_ENV_VARS: [&str; 7] = [
    "DISPLAY",
    "XAUTHORITY",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
    "LANG",
    "LC_ALL",
    "PYTHONPATH",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchError {
    pub message: String,
    pub details: Option<String>,
}

impl LaunchError {
    /// Creates a `LaunchError` containing a message and no extra details.
    /// - `message`: human-readable error message.
    pub fn simple(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            details: None,
        }
    }
}

struct XhostRootGuard {
    revoke: bool,
}

impl XhostRootGuard {
    /// Temporarily grants local `root` access to the X display when needed and returns a guard to revoke it.
    /// - `elevate`: whether the command will run with elevated privileges.
    fn acquire(elevate: bool) -> Self {
        // Skip modifying X access control when elevation is not requested.
        if !elevate {
            return Self { revoke: false };
        }
        let has_display = env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());
        // Do nothing when no X11 display is configured.
        if !has_display {
            return Self { revoke: false };
        }
        // Bail out cleanly if `xhost` cannot be invoked.
        let Ok(status_out) = Command::new("xhost").output() else {
            return Self { revoke: false };
        };
        // Leave access control untouched when querying `xhost` fails.
        if !status_out.status.success() {
            return Self { revoke: false };
        }
        let current = String::from_utf8_lossy(&status_out.stdout);
        // Avoid adding or later revoking access if local `root` is already allowed.
        if xhost_allows_local_root(&current) {
            return Self { revoke: false };
        }
        // Choice: grant only local `root` via `SI:localuser:root` instead of disabling access control.
        let revoke = Command::new("xhost")
            .arg("+SI:localuser:root")
            .output()
            .is_ok_and(|out| out.status.success());
        Self { revoke }
    }
}

impl Drop for XhostRootGuard {
    /// Revokes the temporary X11 local `root` access granted to `self`, if any.
    fn drop(&mut self) {
        // Only remove the entry if this guard previously added it.
        if self.revoke {
            let _ = Command::new("xhost").arg("-SI:localuser:root").output();
        }
    }
}

/// Checks whether `xhost` output already grants local `root` access to the X display.
/// - `output`: standard output text returned by running `xhost`.
fn xhost_allows_local_root(output: &str) -> bool {
    output.lines().any(|line| {
        let trimmed = line.trim();
        // Match either an explicit local root entry or globally disabled access control.
        trimmed.eq_ignore_ascii_case("si:localuser:root")
            || trimmed
                .to_ascii_lowercase()
                .contains("access control disabled")
    })
}

pub struct InstallRequest {
    pub root: PathBuf,
    pub staged_dir: PathBuf,
    pub folder_name: String,
}

/// Reports whether the current process is running with effective UID `0`.
pub fn is_running_as_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        // Choice: check effective UID `0` from `/proc/self/status` rather than adding a libc dependency.
        .is_some_and(|status| parse_effective_uid(&status) == Some(0))
}

/// Parses the effective user ID from the contents of `/proc/self/status`.
/// - `status`: raw text read from `/proc/self/status`.
fn parse_effective_uid(status: &str) -> Option<u32> {
    status
        .lines()
        // Locate the `Uid:` line in the proc status output.
        .find_map(|line| line.strip_prefix("Uid:"))
        // Choice: read the second column because `/proc/self/status` orders UIDs as real, effective, saved, filesystem.
        .and_then(|rest| rest.split_whitespace().nth(1))
        .and_then(|euid| euid.parse::<u32>().ok())
}

/// Collects non-empty display and locale environment variables to forward to child processes.
fn display_env_pairs() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut has_xauthority = false;
    for key in DISPLAY_ENV_VARS {
        // Include only variables that are present and non-empty.
        if let Ok(value) = env::var(key)
            && !value.is_empty()
        {
            // Track whether an explicit `XAUTHORITY` path is already present.
            if key == "XAUTHORITY" {
                has_xauthority = true;
            }
            pairs.push((key.to_owned(), value));
        }
    }
    // Choice: fall back to `$HOME/.Xauthority` when `XAUTHORITY` is unset so elevated X11 apps can authenticate.
    if !has_xauthority
        && let Ok(home) = env::var("HOME")
        && !home.is_empty()
    {
        let candidate = Path::new(&home).join(".Xauthority");
        // Only pass the fallback authority path when the file exists.
        if candidate.is_file() {
            pairs.push((
                "XAUTHORITY".to_owned(),
                candidate.to_string_lossy().into_owned(),
            ));
        }
    }
    pairs
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PythonCommand {
    Binary(PathBuf),
    VenvDir(PathBuf),
    UvRun(PathBuf),
    PoetryRun(PathBuf),
}

impl PythonCommand {
    /// Returns the launcher mode label and path string corresponding to `self`.
    fn mode_and_bin(&self) -> (&'static str, String) {
        match self {
            // Map a direct Python executable path to `"bin"` mode.
            Self::Binary(p) => ("bin", p.to_string_lossy().into_owned()),
            // Map a virtual environment directory to `"venv"` mode.
            Self::VenvDir(p) => ("venv", p.to_string_lossy().into_owned()),
            // Map a `uv` executable path to `"uv"` mode.
            Self::UvRun(p) => ("uv", p.to_string_lossy().into_owned()),
            // Map a `poetry` executable path to `"poetry"` mode.
            Self::PoetryRun(p) => ("poetry", p.to_string_lossy().into_owned()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SystemdDiscovery {
    service_name: Option<String>,
    is_user_service: bool,
    command: Option<PythonCommand>,
    pythonpath: Option<String>,
}

/// Returns standard system and user systemd unit directories paired with a user-unit flag.
fn default_systemd_dirs() -> Vec<(PathBuf, bool)> {
    // Choice: search `/etc` before `/usr/lib` and `/lib` so administrator overrides take precedence.
    let mut dirs = vec![
        (PathBuf::from("/etc/systemd/system"), false),
        (PathBuf::from("/usr/lib/systemd/system"), false),
        (PathBuf::from("/lib/systemd/system"), false),
    ];
    // Prefer `XDG_CONFIG_HOME` for user systemd units when it is set and non-empty.
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        dirs.push((Path::new(&xdg).join("systemd").join("user"), true));
    // Fall back to `$HOME/.config/systemd/user` when `XDG_CONFIG_HOME` is unavailable.
    } else if let Ok(home) = env::var("HOME")
        && !home.is_empty()
    {
        dirs.push((
            Path::new(&home).join(".config").join("systemd").join("user"),
            true,
        ));
    }
    dirs
}

/// Removes trailing `/` characters from a path string while preserving the root path `"/"`.
/// - `s`: path string to normalize.
fn trim_trailing_slash(s: &str) -> &str {
    // Keep the lone root slash intact instead of trimming it to an empty string.
    if s == "/" {
        s
    // Strip trailing slashes from non-root paths.
    } else {
        s.trim_end_matches('/')
    }
}

/// Builds a deduplicated list of normalized target path strings for `root`, including its canonical path.
/// - `root`: project root directory to match against systemd unit files.
fn normalized_targets(root: &Path) -> Vec<String> {
    let mut targets = Vec::new();
    let raw = trim_trailing_slash(&root.to_string_lossy()).to_owned();
    // Add the raw normalized path when it is non-empty.
    if !raw.is_empty() {
        targets.push(raw);
    }
    // Also match the canonical path so symlinks resolve to the same target.
    if let Ok(canon) = fs::canonicalize(root) {
        let canon_str = trim_trailing_slash(&canon.to_string_lossy()).to_owned();
        // Avoid duplicating the canonical path when it matches the raw path.
        if !canon_str.is_empty() && !targets.contains(&canon_str) {
            targets.push(canon_str);
        }
    }
    targets
}

/// Discovers systemd service metadata for `root` by scanning the default unit directories.
/// - `root`: project root directory to match against installed systemd units.
fn discover_from_systemd(root: &Path) -> SystemdDiscovery {
    discover_from_systemd_dirs(root, &default_systemd_dirs())
}

/// Discovers systemd service metadata for `root` by scanning the provided unit directories and drop-in configs.
/// - `root`: project root directory to match against unit contents.
/// - `dirs`: list of unit directory paths paired with whether each holds user services.
fn discover_from_systemd_dirs(root: &Path, dirs: &[(PathBuf, bool)]) -> SystemdDiscovery {
    let targets = normalized_targets(root);
    // Return defaults when there are no valid paths to search for.
    if targets.is_empty() {
        return SystemdDiscovery::default();
    }
    for (dir, is_user) in dirs {
        // Skip unit directories that cannot be read or do not exist.
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut service_files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            // Restrict scanning to `.service` unit files.
            .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("service"))
            .collect();
        // Choice: sort unit filenames for deterministic discovery order.
        service_files.sort();
        for service_path in service_files {
            // Ignore unit files that cannot be read as UTF-8 text.
            let Ok(mut combined) = fs::read_to_string(&service_path) else {
                continue;
            };
            // Append any matching `.service.d/*.conf` drop-in overrides before parsing.
            if let Some(file_name) = service_path.file_name() {
                let mut dropin_name = file_name.to_os_string();
                dropin_name.push(".d");
                let mut dropin_dirs = vec![dir.join(&dropin_name)];
                // Include `/etc/systemd/system` drop-ins for vendor-installed units.
                if dir == Path::new("/usr/lib/systemd/system")
                    || dir == Path::new("/lib/systemd/system")
                {
                    let etc_dropin = Path::new("/etc/systemd/system").join(&dropin_name);
                    // Avoid scanning the same drop-in directory twice.
                    if !dropin_dirs.contains(&etc_dropin) {
                        dropin_dirs.push(etc_dropin);
                    }
                }
                for dropin_dir in dropin_dirs {
                    // Skip missing or unreadable drop-in directories.
                    let Ok(drop_entries) = fs::read_dir(&dropin_dir) else {
                        continue;
                    };
                    let mut confs: Vec<PathBuf> = drop_entries
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        // Only load `.conf` drop-in files.
                        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("conf"))
                        .collect();
                    // Choice: sort drop-in files to apply them in systemd lexical order.
                    confs.sort();
                    for conf in confs {
                        // Append readable drop-in contents separated by a newline.
                        if let Ok(extra) = fs::read_to_string(&conf) {
                            combined.push('\n');
                            combined.push_str(&extra);
                        }
                    }
                }
            }
            // Return the first unit whose parsed content matches `root`.
            if let Some(mut found) = parse_systemd_unit(&combined, &targets) {
                found.service_name = service_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
                found.is_user_service = *is_user;
                return found;
            }
        }
    }
    SystemdDiscovery::default()
}

/// Joins backslash-continued lines in systemd unit content into logical lines.
/// - `content`: raw systemd unit file text to normalize.
fn join_systemd_continuations(content: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for raw_line in content.lines() {
        // Choice: strip trailing carriage returns to handle CRLF unit files.
        let line = raw_line.trim_end_matches('\r');
        // Append continued lines into the buffer until a non-continued line ends them.
        if let Some(prefix) = line.strip_suffix('\\') {
            current.push_str(prefix);
            // Choice: replace line continuations with a single space, matching systemd parsing.
            current.push(' ');
        }
        // Finalize the logical line when no trailing backslash is present.
        else {
            current.push_str(line);
            lines.push(std::mem::take(&mut current));
        }
    }
    // Flush any trailing continuation that reached EOF without a closing line.
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Splits a shell-like command string into unquoted argument tokens.
/// - `input`: raw command or environment string to tokenize.
fn split_shell_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    // Walk character by character while tracking quote and escape state.
    while let Some(ch) = chars.next() {
        match quote {
            // Close the active quoted segment on a matching quote character.
            Some(q) if ch == q => {
                quote = None;
            }
            // Allow backslash escapes inside double quotes.
            Some('"') if ch == '\\' => {
                // Consume the escaped character when one follows the backslash.
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            // Keep all other characters verbatim inside quotes (including single-quoted backslashes).
            Some(_) => {
                current.push(ch);
            }
            // Handle unquoted delimiters, quotes, escapes, and ordinary token characters.
            None => match ch {
                // Start a quoted segment and mark token active so empty quotes remain a token.
                '\'' | '"' => {
                    quote = Some(ch);
                    in_token = true;
                }
                // Escape the next character outside quotes when present.
                '\\' => {
                    // Append the escaped character verbatim if not at end of input.
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_token = true;
                    }
                }
                // Whitespace finishes the current token when one is in progress.
                c if c.is_whitespace() => {
                    // Emit only started tokens to collapse consecutive whitespace.
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                // Append ordinary unquoted characters to the active token.
                c => {
                    current.push(c);
                    in_token = true;
                }
            },
        }
    }
    // Emit the final token if the input ended without trailing whitespace.
    if in_token {
        tokens.push(current);
    }
    tokens
}

/// Parses systemd `Environment=` assignments into key-value pairs.
/// - `value`: raw value string from a systemd `Environment` directive.
fn parse_systemd_env_assignments(value: &str) -> Vec<(String, String)> {
    split_shell_tokens(value)
        .into_iter()
        .filter_map(|token| {
            // Skip tokens that do not contain an `=` separator.
            let (k, v) = token.split_once('=')?;
            // Reject assignments with an empty variable name.
            if k.is_empty() {
                None
            }
            // Keep valid key-value pairs as owned strings.
            else {
                Some((k.to_owned(), v.to_owned()))
            }
        })
        .collect()
}

/// Checks whether an `ExecStart` command references `target` as a delimited path token.
/// - `exec`: systemd `ExecStart` command line to scan.
/// - `target`: target directory or path prefix to search for.
fn exec_references_target(exec: &str, target: &str) -> bool {
    let mut search_from = 0;
    // Scan every occurrence because an earlier match may be a substring of another path.
    while let Some(rel) = exec[search_from..].find(target) {
        let start = search_from + rel;
        let end = start + target.len();
        // Treat the start of the command line as a valid left boundary.
        let before_ok = if start == 0 {
            true
        }
        // Choice: accept whitespace, quotes, `=`, and systemd `ExecStart` prefix symbols before `target`.
        else {
            exec[..start].chars().next_back().is_some_and(|ch| {
                ch.is_whitespace() || matches!(ch, '\'' | '"' | '=' | '-' | '@' | '+' | '!' | ':')
            })
        };
        // Treat the end of the command line as a valid right boundary.
        let after_ok = if end == exec.len() {
            true
        }
        // Choice: accept path separators, whitespace, quotes, and shell operators after `target`.
        else {
            exec[end..].chars().next().is_some_and(|ch| {
                ch == '/' || ch.is_whitespace() || matches!(ch, '\'' | '"' | ';' | '&' | '|')
            })
        };
        // Return immediately once a properly bounded match is found.
        if before_ok && after_ok {
            return true;
        }
        // Choice: advance past the match start to inspect any remaining occurrences.
        search_from = start + 1;
    }
    false
}

/// Returns the final path component of a slash-separated token.
/// - `token`: command path or argument string to extract the basename from.
fn path_basename(token: &str) -> &str {
    // Choice: fall back to the full token when no slash separator is present.
    token.rsplit('/').next().unwrap_or(token)
}

/// Reports whether `dir` is a standard system binary directory.
/// - `dir`: directory path entry from a `PATH` environment variable.
fn is_system_bin_dir(dir: &str) -> bool {
    // Choice: exclude standard FHS bin and sbin directories from custom-path lookup.
    matches!(
        dir,
        "/usr/local/sbin" | "/usr/local/bin" | "/usr/sbin" | "/usr/bin" | "/sbin" | "/bin"
    )
}

/// Searches non-system directories in `env_path` for `cmd`, preferring an existing file.
/// - `cmd`: bare command name to resolve.
/// - `env_path`: optional colon-separated `PATH` value from the systemd environment.
fn resolve_non_system_path(cmd: &str, env_path: Option<&str>) -> Option<PathBuf> {
    // Return early when no `PATH` variable is available.
    let path_str = env_path?;
    let mut first_custom: Option<PathBuf> = None;
    for dir in path_str.split(':') {
        let dir = dir.trim();
        // Skip empty segments and standard system directories so custom installs take priority.
        if dir.is_empty() || is_system_bin_dir(dir) {
            continue;
        }
        let candidate = Path::new(dir).join(cmd);
        // Prefer the first candidate that exists as a file on disk.
        if candidate.is_file() {
            return Some(candidate);
        }
        // Choice: remember the first non-system candidate as a fallback if none are readable.
        if first_custom.is_none() {
            first_custom = Some(candidate);
        }
    }
    first_custom
}

/// Resolves a command token to a `PathBuf`, checking non-system `PATH` entries for bare names.
/// - `cmd`: command token or explicit path to resolve.
/// - `env_path`: optional colon-separated `PATH` value used when `cmd` has no slash.
fn resolve_cmd_path(cmd: &str, env_path: Option<&str>) -> PathBuf {
    // Keep explicit paths containing `/` unchanged.
    if cmd.contains('/') {
        PathBuf::from(cmd)
    }
    // Prefer a matching non-system directory entry when `env_path` provides one.
    else if let Some(resolved) = resolve_non_system_path(cmd, env_path) {
        resolved
    }
    // Choice: fall back to the bare command name when no custom location matches.
    else {
        PathBuf::from(cmd)
    }
}

/// Extracts a Python launcher strategy from a shell snippet or wrapper script.
/// - `snippet`: shell command text or script contents to inspect.
/// - `env_path`: optional `PATH` value used to resolve bare `uv` or `poetry` binaries.
fn extract_python_from_shell_snippet(
    snippet: &str,
    env_path: Option<&str>,
) -> Option<PythonCommand> {
    let mut tokens = Vec::new();
    for line in snippet.lines() {
        let trimmed = line.trim_start();
        // Skip comment lines so commented-out commands are ignored.
        if trimmed.starts_with('#') {
            continue;
        }
        // Choice: split compound shell statements on `;`, `&`, and `|` before tokenizing.
        for part in line.split([';', '&', '|']) {
            tokens.extend(split_shell_tokens(part));
        }
    }
    // Choice: prefer explicit virtualenv activation over bare binaries or runners.
    for tok in &tokens {
        // Require a non-empty prefix before `/bin/activate`.
        if let Some(venv) = tok.strip_suffix("/bin/activate")
            && !venv.is_empty()
        {
            return Some(PythonCommand::VenvDir(PathBuf::from(venv)));
        }
    }
    // Look next for an explicit Python interpreter path.
    for tok in &tokens {
        // Only inspect tokens that include a directory separator.
        if tok.contains('/') {
            let base = path_basename(tok);
            // Ignore `.py` script files whose names happen to start with `python`.
            if base.starts_with("python") && !base.ends_with(".py") {
                return Some(PythonCommand::Binary(PathBuf::from(tok)));
            }
        }
    }
    // Fall back to `uv run` or `poetry run` pairs in order of appearance.
    for pair in tokens.windows(2) {
        let base = path_basename(&pair[0]);
        // Match `uv run` invocations and resolve the `uv` binary path.
        if base == "uv" && pair[1] == "run" {
            return Some(PythonCommand::UvRun(resolve_cmd_path(&pair[0], env_path)));
        }
        // Match `poetry run` invocations and resolve the `poetry` binary path.
        if base == "poetry" && pair[1] == "run" {
            return Some(PythonCommand::PoetryRun(resolve_cmd_path(&pair[0], env_path)));
        }
    }
    None
}

/// Reads a small shebang script file from disk for wrapper inspection.
/// - `path`: filesystem path to the executable script to read.
fn read_shebang_script(path: &str) -> Option<String> {
    // Return early if file metadata cannot be queried.
    let meta = fs::metadata(path).ok()?;
    // Choice: reject non-files and cap reads at 64 KiB to avoid loading large binaries.
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return None;
    }
    // Return early if the file is unreadable or not valid UTF-8.
    let content = fs::read_to_string(path).ok()?;
    // Accept only files that start with a shebang line.
    if content.starts_with("#!") {
        Some(content)
    }
    // Ignore files that are not shell or interpreter scripts.
    else {
        None
    }
}

/// Parses a systemd unit file to extract Python launch details if it targets any path in `targets`.
/// - `content`: raw systemd unit file text to parse.
/// - `targets`: normalized installation directory paths to match against the unit.
fn parse_systemd_unit(content: &str, targets: &[String]) -> Option<SystemdDiscovery> {
    let mut in_service = false;
    let mut working_dir: Option<String> = None;
    let mut exec_starts: Vec<String> = Vec::new();
    let mut env_entries: Vec<(String, String)> = Vec::new();

    for line in join_systemd_continuations(content) {
        let trimmed = line.trim();
        // Skip empty lines and systemd `#` or `;` comments.
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        // Track section headers so only `[Service]` directives are collected.
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_service = trimmed == "[Service]";
            continue;
        }
        // Ignore directives outside the `[Service]` section.
        if !in_service {
            continue;
        }
        // Skip malformed lines without a key-value `=` separator.
        let Some((key, raw_val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = raw_val.trim();
        match key {
            // Strip optional systemd `-` prefix and surrounding quotes from `WorkingDirectory`.
            "WorkingDirectory" => {
                let cleaned = val.trim_start_matches('-').trim_matches('"');
                working_dir = (!cleaned.is_empty()).then(|| cleaned.to_owned());
            }
            // Collect `ExecStart` commands, clearing previous entries on an empty reset value.
            "ExecStart" => {
                // Honor systemd's empty-assignment override semantics to reset prior entries.
                if val.is_empty() {
                    exec_starts.clear();
                }
                // Append non-empty `ExecStart` command lines in order.
                else {
                    exec_starts.push(val.to_owned());
                }
            }
            // Collect `Environment` assignments, clearing previous entries on an empty reset value.
            "Environment" => {
                // Honor systemd's empty-assignment override semantics to reset prior entries.
                if val.is_empty() {
                    env_entries.clear();
                }
                // Parse and append all key-value assignments on this line.
                else {
                    env_entries.extend(parse_systemd_env_assignments(val));
                }
            }
            // Ignore unrelated `[Service]` directives.
            _ => {}
        }
    }

    let wd_matches = working_dir
        .as_deref()
        .is_some_and(|wd| {
            let norm = trim_trailing_slash(wd);
            targets.iter().any(|t| t == norm)
        });
    let exec_matches = exec_starts
        .iter()
        .any(|exec| targets.iter().any(|t| exec_references_target(exec, t)));
    // Ignore units whose `WorkingDirectory` and `ExecStart` do not reference any target path.
    if !wd_matches && !exec_matches {
        return None;
    }

    let mut pythonpath: Option<String> = None;
    let mut virtual_env: Option<String> = None;
    let mut env_path: Option<String> = None;
    for (k, v) in env_entries {
        // Ignore empty environment values so they do not override earlier entries.
        if v.is_empty() {
            continue;
        }
        match k.as_str() {
            // Track Python module search path override.
            "PYTHONPATH" => pythonpath = Some(v),
            // Track active virtual environment directory.
            "VIRTUAL_ENV" => virtual_env = Some(v),
            // Track custom `PATH` for resolving non-system tools.
            "PATH" => env_path = Some(v),
            // Ignore unrelated environment variables.
            _ => {}
        }
    }

    let mut command: Option<PythonCommand> = None;
    // Choice: inspect the final `ExecStart`, which represents the active command after overrides.
    if let Some(last_exec) = exec_starts.last() {
        let mut tokens = split_shell_tokens(last_exec);
        // Strip leading systemd executable modifiers from the first token.
        if let Some(first) = tokens.first_mut() {
            let stripped = first
                .trim_start_matches(['-', '@', '+', '!', ':'])
                .to_owned();
            *first = stripped;
        }
        let mut idx = 0;
        // Skip leading `env` wrappers and inline `KEY=VALUE` assignments to find the executable.
        while idx < tokens.len() {
            let base = path_basename(&tokens[idx]);
            // Advance past `env` and any variable assignments before its command argument.
            if base == "env" {
                idx += 1;
                // Skip `NAME=VALUE` pairs that are not option flags.
                while idx < tokens.len() && tokens[idx].contains('=') && !tokens[idx].starts_with('-') {
                    idx += 1;
                }
                continue;
            }
            // Skip standalone inline environment assignments that are not absolute paths.
            if tokens[idx].contains('=') && !tokens[idx].starts_with('/') {
                idx += 1;
                continue;
            }
            break;
        }
        // Classify the executable token and its arguments into a `PythonCommand`.
        if let Some(cmd) = tokens.get(idx) {
            let rest = &tokens[idx + 1..];
            let base = path_basename(cmd);
            // Detect `uv run` launchers.
            if base == "uv" && rest.iter().any(|a| a == "run") {
                command = Some(PythonCommand::UvRun(resolve_cmd_path(
                    cmd,
                    env_path.as_deref(),
                )));
            }
            // Detect `poetry run` launchers.
            else if base == "poetry" && rest.iter().any(|a| a == "run") {
                command = Some(PythonCommand::PoetryRun(resolve_cmd_path(
                    cmd,
                    env_path.as_deref(),
                )));
            }
            // Handle direct Python interpreter invocations.
            else if base.starts_with("python") {
                // Keep explicit interpreter paths unchanged.
                if cmd.contains('/') {
                    command = Some(PythonCommand::Binary(PathBuf::from(cmd)));
                }
                // Choice: prefer `VIRTUAL_ENV` when `ExecStart` invokes a bare Python name.
                else if let Some(venv) = virtual_env.as_deref() {
                    command = Some(PythonCommand::VenvDir(PathBuf::from(venv)));
                }
                // Resolve bare Python names through non-system `PATH` entries when possible.
                else if let Some(resolved) = resolve_non_system_path(cmd, env_path.as_deref()) {
                    command = Some(PythonCommand::Binary(resolved));
                }
                // Choice: keep versioned interpreter names like `python3.11` even without a custom path.
                else if base != "python" && base != "python3" {
                    command = Some(PythonCommand::Binary(PathBuf::from(cmd)));
                }
            }
            // Inspect inline `-c` snippets executed through common POSIX shells.
            else if matches!(base, "sh" | "bash" | "zsh" | "dash") {
                // Only inspect the argument immediately following `-c`.
                if let Some(c_pos) = rest.iter().position(|a| a == "-c")
                    && let Some(snippet) = rest.get(c_pos + 1)
                {
                    command = extract_python_from_shell_snippet(snippet, env_path.as_deref());
                }
            }
            // Inspect wrapper scripts referenced by path when they carry a shebang.
            else if cmd.contains('/')
                && let Some(script) = read_shebang_script(cmd)
            {
                command = extract_python_from_shell_snippet(&script, env_path.as_deref());
            }
        }
    }

    // Choice: fall back to `VIRTUAL_ENV` when `ExecStart` did not yield a Python command.
    if command.is_none()
        && let Some(venv) = virtual_env
    {
        command = Some(PythonCommand::VenvDir(PathBuf::from(venv)));
    }

    Some(SystemdDiscovery {
        service_name: None,
        is_user_service: false,
        command,
        pythonpath,
    })
}

#[cfg(test)]
pub fn build_command(request: &InstallRequest, elevate: bool) -> Command {
    let systemd = discover_from_systemd(&request.root);
    build_command_with_discovery(request, elevate, &systemd)
}

/// Builds the shell command to install and apply a theme using discovered systemd metadata.
/// - `request`: installation request containing target root, staged directory, and folder name.
/// - `elevate`: whether to execute the command through `pkexec`.
/// - `systemd`: discovered systemd service name, Python launcher, and `PYTHONPATH`.
fn build_command_with_discovery(
    request: &InstallRequest,
    elevate: bool,
    systemd: &SystemdDiscovery,
) -> Command {
    let mut env_pairs = display_env_pairs();
    // Forward the discovered systemd unit name under the appropriate user or system key.
    if let Some(svc) = &systemd.service_name {
        // Distinguish user units from system units for the install script.
        let key = if systemd.is_user_service {
            "TURING_SYSTEMD_USER_SERVICE"
        }
        // Use the system-level service variable otherwise.
        else {
            "TURING_SYSTEMD_SERVICE"
        };
        env_pairs.push((key.to_owned(), svc.clone()));
    }
    // Pass the discovered Python launcher mode and binary path when present.
    if let Some(py_cmd) = &systemd.command {
        let (mode, bin) = py_cmd.mode_and_bin();
        env_pairs.push(("TURING_PYTHON_MODE".to_owned(), mode.to_owned()));
        env_pairs.push(("TURING_PYTHON_BIN".to_owned(), bin));
    }
    // Choice: preserve an existing `PYTHONPATH` from the caller environment instead of overwriting it.
    if let Some(pp) = &systemd.pythonpath
        && !env_pairs.iter().any(|(k, _)| k == "PYTHONPATH")
    {
        env_pairs.push(("PYTHONPATH".to_owned(), pp.clone()));
    }
    build_command_with_env(request, elevate, &env_pairs)
}

/// Constructs the `Command` invocation for the install script with explicit environment variables.
/// - `request`: installation request providing positional script arguments.
/// - `elevate`: whether to elevate via `pkexec env` instead of running `/bin/sh` directly.
/// - `env_pairs`: key-value environment pairs to pass to the script process.
fn build_command_with_env(
    request: &InstallRequest,
    elevate: bool,
    env_pairs: &[(String, String)],
) -> Command {
    // Choice: pass all pairs through `pkexec env` when elevating because `pkexec` strips inherited env vars.
    let mut command = if elevate {
        let mut cmd = Command::new("pkexec");
        cmd.arg("env");
        for (key, value) in env_pairs {
            cmd.arg(format!("{key}={value}"));
        }
        cmd.arg("/bin/sh");
        cmd
    }
    // When running without elevation, inherit display vars and override only bridge-specific keys.
    else {
        let mut cmd = Command::new("/bin/sh");
        for (key, value) in env_pairs {
            // Forward only Turing discovery variables and `PYTHONPATH` on non-elevated runs.
            if matches!(
                key.as_str(),
                "TURING_PYTHON_MODE"
                    | "TURING_PYTHON_BIN"
                    | "PYTHONPATH"
                    | "TURING_SYSTEMD_SERVICE"
                    | "TURING_SYSTEMD_USER_SERVICE"
            ) {
                cmd.env(key, value);
            }
        }
        cmd
    };
    command
        .arg("-euc")
        .arg(INSTALL_AND_TEST_SCRIPT)
        .arg("--")
        .arg(&request.root)
        .arg(&request.staged_dir)
        .arg(&request.folder_name);
    command
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ScriptMarkers {
    method: Option<String>,
    service: Option<String>,
    installed_theme: Option<String>,
}

/// Parses structured `TURING_*` marker lines emitted on `stdout` by the install script.
/// - `stdout`: captured standard output from the install script.
fn parse_script_markers(stdout: &str) -> ScriptMarkers {
    let mut markers = ScriptMarkers::default();
    for line in stdout.lines() {
        let trimmed = line.trim();
        // Record the non-empty apply method reported by the script.
        if let Some(val) = trimmed.strip_prefix("TURING_METHOD=") {
            markers.method = (!val.is_empty()).then(|| val.to_owned());
        }
        // Record the non-empty restarted service name reported by the script.
        else if let Some(val) = trimmed.strip_prefix("TURING_SERVICE=") {
            markers.service = (!val.is_empty()).then(|| val.to_owned());
        }
        // Record the non-empty installed theme folder name reported by the script.
        else if let Some(val) = trimmed.strip_prefix("TURING_INSTALLED_THEME=") {
            markers.installed_theme = (!val.is_empty()).then(|| val.to_owned());
        }
    }
    markers
}

/// Converts the script exit status and output into a localized success message or `LaunchError`.
/// - `code`: optional process exit code (`None` when terminated by a signal).
/// - `stdout`: captured standard output containing optional marker lines.
/// - `stderr`: captured standard error output for failure diagnostics.
/// - `folder_name`: fallback theme folder name when no `TURING_INSTALLED_THEME` marker is present.
fn classify_exit(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    folder_name: &str,
) -> Result<String, LaunchError> {
    match code {
        // Translate successful exit into a message matching the reported apply method.
        Some(0) => {
            let markers = parse_script_markers(stdout);
            // Choice: fall back to the requested folder name if the script omitted the marker.
            let installed = markers.installed_theme.as_deref().unwrap_or(folder_name);
            match markers.method.as_deref() {
                // Report a service restart for systemd, OpenRC, or user-systemd methods.
                Some("systemd") | Some("openrc") | Some("user-systemd") => {
                    // Include the service name when the script reported one.
                    if let Some(service) = markers.service.as_deref() {
                        Ok(tr!(
                            PythonServiceRestarted,
                            name = installed,
                            service = service
                        ))
                    }
                    // Fall back to the config-updated message when no service name was emitted.
                    else {
                        Ok(tr!(PythonConfigUpdated, name = installed))
                    }
                }
                // Report config-only updates when no driver was started or restarted.
                Some("config-only") => Ok(tr!(PythonConfigUpdated, name = installed)),
                // Default to the generic launched message for direct runs or unknown markers.
                _ => Ok(tr!(PythonLaunched, name = installed)),
            }
        }
        // Exit code 66 signals a missing target path.
        Some(66) => Err(LaunchError::simple(tr!(PythonMissingPath))),
        // Exit code 126 indicates the user cancelled privilege elevation.
        Some(126) => Err(LaunchError::simple(tr!(PythonElevationCancelled))),
        // Exit code 127 indicates privilege elevation failed to run the command.
        Some(127) => Err(LaunchError::simple(tr!(PythonElevationFailed))),
        // Build a detailed error for any other exit code or signal termination.
        other => {
            // Choice: prefer non-empty `stderr` over `stdout` for failure diagnostics.
            let raw = if !stderr.trim().is_empty() {
                stderr.trim()
            }
            // Fall back to `stdout` when `stderr` is empty.
            else {
                stdout.trim()
            };
            // Choice: surface the last non-empty output line as the concise error summary.
            let detail = raw
                .lines()
                .rev()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| match other {
                    // Include the numeric exit code when available.
                    Some(c) => format!("exit code {c}"),
                    // Report signal termination when no exit code exists.
                    None => "terminated by signal".to_owned(),
                });
            // Attach full output only when it provides more context than the single summary line.
            let details = (!raw.is_empty() && raw != detail).then(|| raw.to_owned());
            Err(LaunchError {
                message: tr!(PythonLaunchError, error = detail),
                details,
            })
        }
    }
}

/// Installs the staged theme into the target root and launches or restarts the Python driver.
/// - `request`: installation request specifying root, staged directory, and folder name.
/// - `_staging_guard`: temporary directory guard that keeps staged files alive until completion.
pub fn run_install_and_test(
    request: InstallRequest,
    _staging_guard: tempfile::TempDir,
) -> Result<String, LaunchError> {
    let elevate = !is_running_as_root();
    let systemd = discover_from_systemd(&request.root);
    // Choice: grant temporary `xhost` access only when elevating without a discovered systemd service.
    let _xhost_guard = XhostRootGuard::acquire(elevate && systemd.service_name.is_none());
    let mut command = build_command_with_discovery(&request, elevate, &systemd);
    match command.output() {
        // Inspect script output and perform any deferred user-systemd restart.
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            // Check for deferred restart markers only after the install script succeeds.
            if output.status.code() == Some(0) {
                let markers = parse_script_markers(&stdout);
                // Choice: restart user systemd units outside `pkexec` so the user session bus is reachable.
                if markers.method.as_deref() == Some("user-systemd")
                    && let Some(svc) = markers.service.as_deref()
                {
                    let installed = markers
                        .installed_theme
                        .as_deref()
                        .unwrap_or(&request.folder_name);
                    return match Command::new("systemctl")
                        .args(["--user", "restart", "--", svc])
                        .output()
                    {
                        // Report success when `systemctl --user restart` exits cleanly.
                        Ok(restart_out) if restart_out.status.success() => Ok(tr!(
                            PythonServiceRestarted,
                            name = installed,
                            service = svc
                        )),
                        // Log and classify non-zero exit statuses from `systemctl --user restart`.
                        Ok(restart_out) => {
                            let r_out = String::from_utf8_lossy(&restart_out.stdout);
                            let r_err = String::from_utf8_lossy(&restart_out.stderr);
                            // Log `stderr` when present to aid debugging failed user service restarts.
                            if !r_err.trim().is_empty() {
                                eprintln!(
                                    "systemctl --user restart {svc} failed:\n{}",
                                    r_err.trim()
                                );
                            }
                            classify_exit(restart_out.status.code(), &r_out, &r_err, installed)
                        }
                        // Return a launch error when `systemctl` cannot be spawned.
                        Err(error) => {
                            Err(LaunchError::simple(tr!(PythonLaunchError, error = error)))
                        }
                    };
                }
            }
            let result = classify_exit(output.status.code(), &stdout, &stderr, &request.folder_name);
            // Log full `stderr` on failure to preserve diagnostic details.
            if result.is_err() && !stderr.trim().is_empty() {
                eprintln!("turing install/restart failed:\n{}", stderr.trim());
            }
            result
        }
        // Map missing `pkexec` during elevated execution to the elevation-unavailable error.
        Err(error) if elevate && error.kind() == io::ErrorKind::NotFound => {
            Err(LaunchError::simple(tr!(PythonElevationUnavailable)))
        }
        // Report any other command spawn failure.
        Err(error) => Err(LaunchError::simple(tr!(PythonLaunchError, error = error))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn parses_effective_uid_from_proc_status() {
        assert_eq!(parse_effective_uid("Name:\tapp\nUid:\t0\t0\t0\t0\n"), Some(0));
        assert_eq!(
            parse_effective_uid("Name:\tapp\nUid:\t1000\t1000\t1000\t1000\n"),
            Some(1000)
        );
        assert_eq!(
            parse_effective_uid("Name:\tapp\nUid:\t1000\t0\t1000\t1000\n"),
            Some(0)
        );
        assert_eq!(parse_effective_uid("Name:\tapp\n"), None);
    }

    #[test]
    fn builds_pkexec_command_with_display_env_and_safe_args() {
        let request = InstallRequest {
            root: PathBuf::from("/opt/turing 'python' dir"),
            staged_dir: PathBuf::from("/tmp/export 'dir'"),
            folder_name: "Mon Thème 'test'".into(),
        };
        let env_pairs = vec![
            ("DISPLAY".into(), ":0".into()),
            ("XAUTHORITY".into(), "/home/user/.Xauthority".into()),
            ("WAYLAND_DISPLAY".into(), "wayland-0".into()),
            ("XDG_RUNTIME_DIR".into(), "/run/user/1000".into()),
        ];
        let cmd = build_command_with_env(&request, true, &env_pairs);
        assert_eq!(cmd.get_program(), OsStr::new("pkexec"));
        let args: Vec<&str> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args[0], "env");
        assert!(args.contains(&"DISPLAY=:0"));
        assert!(args.contains(&"XAUTHORITY=/home/user/.Xauthority"));
        assert!(args.contains(&"WAYLAND_DISPLAY=wayland-0"));
        assert!(args.contains(&"XDG_RUNTIME_DIR=/run/user/1000"));
        let sep = args.iter().position(|&a| a == "--").unwrap();
        assert_eq!(&args[sep - 3..sep], &["/bin/sh", "-euc", INSTALL_AND_TEST_SCRIPT]);
        assert_eq!(
            &args[sep + 1..],
            &[
                "/opt/turing 'python' dir",
                "/tmp/export 'dir'",
                "Mon Thème 'test'"
            ]
        );
    }

    #[test]
    fn classifies_polkit_and_script_exit_codes() {
        assert!(classify_exit(Some(0), "", "", "Demo").is_ok());
        assert_eq!(
            classify_exit(Some(66), "", "", "Demo").unwrap_err(),
            LaunchError::simple(tr!(PythonMissingPath))
        );
        assert_eq!(
            classify_exit(Some(126), "", "", "Demo").unwrap_err(),
            LaunchError::simple(tr!(PythonElevationCancelled))
        );
        assert_eq!(
            classify_exit(Some(127), "", "", "Demo").unwrap_err(),
            LaunchError::simple(tr!(PythonElevationFailed))
        );

        let traceback = "Traceback (most recent call last):\n  File \"theme-editor.py\", line 12\n_tkinter.TclError: couldn't connect to display \":0\"\n";
        let err = classify_exit(Some(1), "", traceback, "Demo").unwrap_err();
        assert!(
            err.message
                .contains("_tkinter.TclError: couldn't connect to display \":0\""),
            "unexpected error: {}",
            err.message
        );
        assert!(
            !err.message.contains("Traceback (most recent call last):"),
            "should show last exception line instead of traceback header: {}",
            err.message
        );
        assert_eq!(err.details.as_deref(), Some(traceback.trim()));

        let stdout_err = classify_exit(Some(2), "first line\nfinal stdout error\n", "", "Demo")
            .unwrap_err();
        assert!(stdout_err.message.contains("final stdout error"));
        assert_eq!(
            stdout_err.details.as_deref(),
            Some("first line\nfinal stdout error")
        );

        let systemd_ok = classify_exit(
            Some(0),
            "TURING_INSTALLED_THEME=Mon Thème\nTURING_METHOD=systemd\nTURING_SERVICE=turing.service\n",
            "",
            "Fallback",
        )
        .unwrap();
        assert_eq!(
            systemd_ok,
            tr!(
                PythonServiceRestarted,
                name = "Mon Thème",
                service = "turing.service"
            )
        );

        let config_only_ok = classify_exit(
            Some(0),
            "TURING_INSTALLED_THEME=Cyber\nTURING_METHOD=config-only\n",
            "",
            "Fallback",
        )
        .unwrap();
        assert_eq!(config_only_ok, tr!(PythonConfigUpdated, name = "Cyber"));

        let editor_ok = classify_exit(
            Some(0),
            "TURING_INSTALLED_THEME=EditorTheme\nTURING_METHOD=editor\n",
            "",
            "Fallback",
        )
        .unwrap();
        assert_eq!(editor_ok, tr!(PythonLaunched, name = "EditorTheme"));
    }

    #[test]
    fn parses_xhost_local_root_access() {
        assert!(xhost_allows_local_root(
            "access control enabled, only authorized clients can connect\nSI:localuser:root\n"
        ));
        assert!(xhost_allows_local_root("  si:localuser:root  \n"));
        assert!(xhost_allows_local_root(
            "access control disabled, clients can connect from any host\n"
        ));
        assert!(!xhost_allows_local_root(
            "access control enabled, only authorized clients can connect\nSI:localuser:cmagnani\n"
        ));
    }

    #[test]
    fn install_script_copies_deduplicates_and_launches_editor() {
        let root_tmp = tempfile::tempdir().unwrap();
        let root = root_tmp.path();
        let themes = root.join("res").join("themes");
        fs::create_dir_all(&themes).unwrap();
        // Pre-populate an unmanaged theme to ensure upstream folders are never overwritten.
        fs::create_dir_all(themes.join("Mon Thème")).unwrap();
        fs::write(themes.join("Mon Thème").join("theme.yaml"), "upstream: true\n").unwrap();

        // Fake theme-editor.py records cwd, arg, and verifies theme.yaml inside the copied theme.
        fs::write(
            root.join("theme-editor.py"),
            r#"import os, sys
from pathlib import Path
name = sys.argv[1]
cwd = Path.cwd()
assert (cwd / "res" / "themes" / name / "theme.yaml").is_file()
Path(cwd / "launch.log").write_text(f"{cwd}|{name}\n", encoding="utf-8")
"#,
        )
        .unwrap();

        let stage_tmp = tempfile::tempdir().unwrap();
        let staged = stage_tmp.path().join("Mon Thème");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("theme.yaml"), "display:\n  DISPLAY_SIZE: '3.5\"'\n").unwrap();

        let req = InstallRequest {
            root: root.to_path_buf(),
            staged_dir: staged.clone(),
            folder_name: "Mon Thème".into(),
        };

        let out1 = build_command(&req, false).output().unwrap();
        assert!(out1.status.success(), "stderr: {}", String::from_utf8_lossy(&out1.stderr));
        assert!(themes.join("Mon Thème-2").join("theme.yaml").is_file());
        assert_eq!(
            fs::read_to_string(themes.join("Mon Thème").join("theme.yaml")).unwrap(),
            "upstream: true\n"
        );
        let log1 = fs::read_to_string(root.join("launch.log")).unwrap();
        assert_eq!(log1.trim(), format!("{}|Mon Thème-2", root.display()));
        assert!(
            fs::read_to_string(root.join("config.yaml"))
                .unwrap()
                .contains("THEME: 'Mon Thème-2'")
        );

        // Fresh theme name is managed in place on subsequent installs.
        let fresh_req = InstallRequest {
            root: root.to_path_buf(),
            staged_dir: staged,
            folder_name: "FreshTheme".into(),
        };
        let out2 = build_command(&fresh_req, false).output().unwrap();
        assert!(out2.status.success(), "stderr: {}", String::from_utf8_lossy(&out2.stderr));
        assert!(themes.join("FreshTheme").join(".turing-screen-design-managed").is_file());
        let out3 = build_command(&fresh_req, false).output().unwrap();
        assert!(out3.status.success(), "stderr: {}", String::from_utf8_lossy(&out3.stderr));
        assert!(!themes.join("FreshTheme-2").exists());
        assert!(
            fs::read_to_string(root.join("config.yaml"))
                .unwrap()
                .contains("THEME: FreshTheme")
        );
    }

    #[test]
    fn install_script_updates_config_yaml_and_restarts_systemd_service() {
        use std::os::unix::fs::PermissionsExt;

        let root_tmp = tempfile::tempdir().unwrap();
        let root = root_tmp.path();
        let themes = root.join("res").join("themes");
        fs::create_dir_all(&themes).unwrap();
        fs::write(root.join("main.py"), "# stub\n").unwrap();
        fs::write(
            root.join("config.yaml"),
            "# Global configuration\ndisplay:\n  REVISION: \"A\"\n  COM_PORT: \"AUTO\"\n\nconfig:\n  THEME: StaleDuplicate\n  COM_PORT: AUTO\n\n# Theme selection\n  THEME: \"3.5inchTheme2\" # active theme\n  HW_SENSORS: AUTO\n",
        )
        .unwrap();

        let bin_tmp = tempfile::tempdir().unwrap();
        let log_file = bin_tmp.path().join("systemctl.log");
        let fake_systemctl = bin_tmp.path().join("systemctl");
        fs::write(
            &fake_systemctl,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
                log_file.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&fake_systemctl, fs::Permissions::from_mode(0o755)).unwrap();

        let path_env = format!(
            "{}:{}",
            bin_tmp.path().display(),
            env::var("PATH").unwrap_or_default()
        );

        let stage_tmp = tempfile::tempdir().unwrap();
        let staged = stage_tmp.path().join("Mon Thème");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("theme.yaml"), "version: 1\n").unwrap();

        let req = InstallRequest {
            root: root.to_path_buf(),
            staged_dir: staged.clone(),
            folder_name: "Mon Thème".into(),
        };
        let env_pairs = vec![(
            "TURING_SYSTEMD_SERVICE".to_owned(),
            "turing-smart-screen.service".to_owned(),
        )];

        let out1 = build_command_with_env(&req, false, &env_pairs)
            .env("PATH", &path_env)
            .output()
            .unwrap();
        assert!(out1.status.success(), "stderr: {}", String::from_utf8_lossy(&out1.stderr));

        let stdout1 = String::from_utf8_lossy(&out1.stdout);
        let msg1 = classify_exit(out1.status.code(), &stdout1, "", &req.folder_name).unwrap();
        assert_eq!(
            msg1,
            tr!(
                PythonServiceRestarted,
                name = "Mon Thème",
                service = "turing-smart-screen.service"
            )
        );
        assert!(
            themes
                .join("Mon Thème")
                .join(".turing-screen-design-managed")
                .is_file()
        );
        let cfg_text = fs::read_to_string(root.join("config.yaml")).unwrap();
        assert_eq!(cfg_text.matches("THEME:").count(), 1, "config:\n{cfg_text}");
        assert_eq!(
            cfg_text,
            "# Global configuration\ndisplay:\n  REVISION: \"A\"\n  COM_PORT: \"AUTO\"\n\nconfig:\n  COM_PORT: AUTO\n\n# Theme selection\n  THEME: 'Mon Thème' # active theme\n  HW_SENSORS: AUTO\n"
        );
        assert_eq!(
            fs::read_to_string(&log_file).unwrap().trim(),
            "restart -- turing-smart-screen.service"
        );

        // Second install updates the managed theme in place and restarts again.
        fs::write(staged.join("theme.yaml"), "version: 2\n").unwrap();
        let out2 = build_command_with_env(&req, false, &env_pairs)
            .env("PATH", &path_env)
            .output()
            .unwrap();
        assert!(out2.status.success(), "stderr: {}", String::from_utf8_lossy(&out2.stderr));
        assert!(!themes.join("Mon Thème-2").exists());
        assert_eq!(
            fs::read_to_string(themes.join("Mon Thème").join("theme.yaml")).unwrap(),
            "version: 2\n"
        );
        assert_eq!(fs::read_to_string(&log_file).unwrap().lines().count(), 2);
    }

    #[test]
    fn discovers_python_from_systemd_units() {
        let target = Path::new("/opt/turing-smart-screen-python");

        let tmp = tempfile::tempdir().unwrap();
        let sys_dir = tmp.path();
        fs::write(
            sys_dir.join("aaa-unrelated.service"),
            "[Service]\nWorkingDirectory=/opt/other\nExecStart=/opt/other/venv/bin/python3 app.py\n",
        )
        .unwrap();
        fs::write(
            sys_dir.join("bbb-wrong-prefix.service"),
            "[Service]\nWorkingDirectory=/opt/turing-smart-screen-python-old\nExecStart=/opt/old/bin/python3 main.py\n",
        )
        .unwrap();
        fs::write(
            sys_dir.join("turing.service"),
            "[Service]\nWorkingDirectory=/opt/turing-smart-screen-python\nExecStart=-/root/turing-venv/bin/python3 main.py\n",
        )
        .unwrap();
        let found = discover_from_systemd_dirs(target, &[(sys_dir.to_path_buf(), false)]);
        assert_eq!(found.service_name.as_deref(), Some("turing.service"));
        assert!(!found.is_user_service);
        assert_eq!(
            found.command,
            Some(PythonCommand::Binary(PathBuf::from(
                "/root/turing-venv/bin/python3"
            )))
        );

        let found_user = discover_from_systemd_dirs(target, &[(sys_dir.to_path_buf(), true)]);
        assert_eq!(found_user.service_name.as_deref(), Some("turing.service"));
        assert!(found_user.is_user_service);

        let dropin_dir = sys_dir.join("turing.service.d");
        fs::create_dir_all(&dropin_dir).unwrap();
        fs::write(
            dropin_dir.join("override.conf"),
            "[Service]\nExecStart=\nExecStart=/home/user/.local/bin/uv run main.py\n",
        )
        .unwrap();
        let found_uv = discover_from_systemd_dirs(target, &[(sys_dir.to_path_buf(), false)]);
        assert_eq!(found_uv.service_name.as_deref(), Some("turing.service"));
        assert_eq!(
            found_uv.command,
            Some(PythonCommand::UvRun(PathBuf::from(
                "/home/user/.local/bin/uv"
            )))
        );

        let poetry_unit = "[Service]\nWorkingDirectory=/opt/turing-smart-screen-python\nExecStart=/root/.local/bin/poetry run python main.py\n";
        let poetry = parse_systemd_unit(poetry_unit, &["/opt/turing-smart-screen-python".into()])
            .unwrap();
        assert_eq!(
            poetry.command,
            Some(PythonCommand::PoetryRun(PathBuf::from(
                "/root/.local/bin/poetry"
            )))
        );

        let shell_unit = "[Service]\nWorkingDirectory=/opt/turing-smart-screen-python\nExecStart=/bin/bash -c \"source /opt/myvenv/bin/activate && python main.py\"\n";
        let shell = parse_systemd_unit(shell_unit, &["/opt/turing-smart-screen-python".into()])
            .unwrap();
        assert_eq!(
            shell.command,
            Some(PythonCommand::VenvDir(PathBuf::from("/opt/myvenv")))
        );

        let env_unit = "[Service]\nEnvironment=\"VIRTUAL_ENV=/opt/env2\" \"PYTHONPATH=/opt/extra\"\nExecStart=python3 /opt/turing-smart-screen-python/main.py\n";
        let env_found =
            parse_systemd_unit(env_unit, &["/opt/turing-smart-screen-python".into()]).unwrap();
        assert_eq!(
            env_found.command,
            Some(PythonCommand::VenvDir(PathBuf::from("/opt/env2")))
        );
        assert_eq!(env_found.pythonpath.as_deref(), Some("/opt/extra"));
    }

    #[test]
    fn install_script_uses_custom_pyvenv_and_python_hint() {
        use std::os::unix::fs::PermissionsExt;

        let root_tmp = tempfile::tempdir().unwrap();
        let root = root_tmp.path();
        fs::create_dir_all(root.join("res").join("themes")).unwrap();
        fs::write(root.join("theme-editor.py"), "# stub\n").unwrap();

        let venv_bin = root.join("my_custom_env").join("bin");
        fs::create_dir_all(&venv_bin).unwrap();
        fs::write(root.join("my_custom_env").join("pyvenv.cfg"), "home = /usr/bin\n").unwrap();
        let venv_python = venv_bin.join("python");
        fs::write(
            &venv_python,
            "#!/bin/sh\nprintf 'venv:%s|%s\\n' \"$1\" \"$2\" > used.log\n",
        )
        .unwrap();
        fs::set_permissions(&venv_python, fs::Permissions::from_mode(0o755)).unwrap();

        let hint_tmp = tempfile::tempdir().unwrap();
        let hint_python = hint_tmp.path().join("custom-py");
        fs::write(
            &hint_python,
            "#!/bin/sh\nprintf 'hint:%s|%s\\n' \"$1\" \"$2\" > used.log\n",
        )
        .unwrap();
        fs::set_permissions(&hint_python, fs::Permissions::from_mode(0o755)).unwrap();

        let stage_tmp = tempfile::tempdir().unwrap();
        let staged = stage_tmp.path().join("Demo");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("theme.yaml"), "display: {}\n").unwrap();

        let req = InstallRequest {
            root: root.to_path_buf(),
            staged_dir: staged,
            folder_name: "Demo".into(),
        };

        let out_venv = build_command(&req, false).output().unwrap();
        assert!(
            out_venv.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out_venv.stderr)
        );
        assert_eq!(
            fs::read_to_string(root.join("used.log")).unwrap().trim(),
            "venv:theme-editor.py|Demo"
        );

        let env_pairs = vec![
            ("TURING_PYTHON_MODE".to_owned(), "bin".to_owned()),
            (
                "TURING_PYTHON_BIN".to_owned(),
                hint_python.to_string_lossy().into_owned(),
            ),
        ];
        let out_hint = build_command_with_env(&req, false, &env_pairs)
            .output()
            .unwrap();
        assert!(
            out_hint.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out_hint.stderr)
        );
        assert_eq!(
            fs::read_to_string(root.join("used.log")).unwrap().trim(),
            "hint:theme-editor.py|Demo"
        );
    }
}
