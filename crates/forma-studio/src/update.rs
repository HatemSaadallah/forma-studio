//! Release update check and self-update for `forma-studio`.
//!
//! * `preview` runs [`spawn_background_check`]: a non-blocking query of the GitHub
//!   Releases "latest" API (short timeout, cached for 24h, silent when offline).
//!   The result is printed on the CLI and served to the UI via `/api/update`.
//! * `forma-studio update [--check]` downloads the release archive for this
//!   OS/arch, verifies it against `SHA256SUMS.txt`, and swaps the installed
//!   binaries in place (on Windows the running exe is renamed to `*.old` first and
//!   removed on the next start by [`cleanup_old_binaries`]).
//!
//! Opt out with `FORMA_STUDIO_NO_UPDATE_CHECK=1` or `--no-update-check`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// GitHub repository that publishes Forma Studio releases.
pub const DEFAULT_REPO: &str = "HatemSaadallah/forma-studio";
/// Release tags look like `studio-v0.5.0`.
pub const TAG_PREFIX: &str = "studio-v";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const BACKGROUND_TIMEOUT: Duration = Duration::from_secs(4);
const BINARIES: [&str; 3] = ["forma-studio", "forma", "forma-mcp"];
const SUMS_FILE: &str = "SHA256SUMS.txt";

fn repo() -> String {
    std::env::var("FORMA_STUDIO_UPDATE_REPO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

fn user_agent() -> String {
    format!("forma-studio/{CURRENT_VERSION} (update-check)")
}

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                // A release ranks above any of its pre-releases.
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => cmp_prerelease(a, b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_prerelease(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Parses `0.5.0`, `v0.5.0`, `studio-v0.5.0`, `0.6.0-rc.1`, `0.5.0+build`.
pub fn parse_version(s: &str) -> Option<Version> {
    let s = s.trim();
    let s = s
        .strip_prefix(TAG_PREFIX)
        .or_else(|| s.strip_prefix('v'))
        .unwrap_or(s);
    let s = s.split('+').next()?;
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
        Some(_) => return None,
        None => (s, None),
    };
    let mut nums = core.split('.');
    let major = nums.next()?.parse().ok()?;
    let minor = nums.next()?.parse().ok()?;
    let patch = nums.next()?.parse().ok()?;
    if nums.next().is_some() {
        return None;
    }
    Some(Version { major, minor, patch, pre })
}

/// True when `latest` is a strictly newer version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Release assets
// ---------------------------------------------------------------------------

/// Archive name produced by `.github/workflows/studio-release.yml` for an OS/arch
/// pair (values of `std::env::consts::{OS, ARCH}`).
pub fn asset_name_for(version: &str, os: &str, arch: &str) -> Option<String> {
    let suffix = match (os, arch) {
        ("windows", "x86_64") => "windows-x86_64.zip",
        ("macos", "aarch64") => "macos-aarch64.tar.gz",
        ("macos", "x86_64") => "macos-x86_64.tar.gz",
        ("linux", "x86_64") => "linux-x86_64.tar.gz",
        _ => return None,
    };
    Some(format!("forma-studio-{version}-{suffix}"))
}

pub fn current_asset_name(version: &str) -> Option<String> {
    asset_name_for(version, std::env::consts::OS, std::env::consts::ARCH)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestRelease {
    pub tag: String,
    pub version: String,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

impl LatestRelease {
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Extracts the fields we need from a GitHub `releases/latest` response.
pub fn parse_release_json(v: &Value) -> Option<LatestRelease> {
    if v.get("draft").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let tag = v.get("tag_name")?.as_str()?.to_string();
    let parsed = parse_version(&tag)?;
    let version = match &parsed.pre {
        Some(p) => format!("{}.{}.{}-{p}", parsed.major, parsed.minor, parsed.patch),
        None => format!("{}.{}.{}", parsed.major, parsed.minor, parsed.patch),
    };
    let html_url = v
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let assets = v
        .get("assets")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    Some(ReleaseAsset {
                        name: a.get("name")?.as_str()?.to_string(),
                        url: a.get("browser_download_url")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(LatestRelease { tag, version, html_url, assets })
}

/// Finds the hex digest for `name` in a `sha256sum`-style listing.
pub fn expected_sha256(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

// ---------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------

fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

pub fn fetch_latest(timeout: Duration) -> Result<LatestRelease, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let mut resp = http_agent(timeout)
        .get(&url)
        .header("User-Agent", &user_agent())
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => format!("no published release found for {}", repo()),
            e => format!("release lookup failed: {e}"),
        })?;
    let v: Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| format!("bad release JSON: {e}"))?;
    parse_release_json(&v).ok_or_else(|| "latest release has no usable version tag".to_string())
}

fn download(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut resp = http_agent(timeout)
        .get(url)
        .header("User-Agent", &user_agent())
        .call()
        .map_err(|e| format!("download {url} failed: {e}"))?;
    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut buf)
        .map_err(|e| format!("read {url}: {e}"))?;
    Ok(buf)
}

// ---------------------------------------------------------------------------
// 24h cache
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheFile {
    checked_at: u64,
    repo: String,
    latest: Option<LatestRelease>,
}

pub fn cache_dir() -> Option<PathBuf> {
    let env_dir = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = env_dir("FORMA_STUDIO_CACHE_DIR") {
        return Some(d);
    }
    if cfg!(windows) {
        env_dir("LOCALAPPDATA").map(|d| d.join("FormaStudio"))
    } else if cfg!(target_os = "macos") {
        env_dir("HOME").map(|h| h.join("Library/Caches/forma-studio"))
    } else {
        env_dir("XDG_CACHE_HOME")
            .or_else(|| env_dir("HOME").map(|h| h.join(".cache")))
            .map(|d| d.join("forma-studio"))
    }
}

fn cache_path() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("update-check.json"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_cache() -> Option<CacheFile> {
    let raw = fs::read_to_string(cache_path()?).ok()?;
    let c: CacheFile = serde_json::from_str(&raw).ok()?;
    (c.repo == repo()).then_some(c)
}

fn write_cache(latest: &LatestRelease) {
    let Some(path) = cache_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let c = CacheFile { checked_at: now_secs(), repo: repo(), latest: Some(latest.clone()) };
    if let Ok(s) = serde_json::to_string_pretty(&c) {
        let _ = fs::write(path, s);
    }
}

pub fn cache_is_fresh(checked_at: u64, now: u64) -> bool {
    checked_at <= now && now - checked_at < CHECK_INTERVAL_SECS
}

/// Latest release, hitting the network at most once per 24h. Silent on failure.
fn latest_cached(timeout: Duration) -> Option<LatestRelease> {
    let cached = read_cache();
    if let Some(c) = &cached {
        if cache_is_fresh(c.checked_at, now_secs()) {
            return c.latest.clone();
        }
    }
    match fetch_latest(timeout) {
        Ok(rel) => {
            write_cache(&rel);
            Some(rel)
        }
        Err(_) => cached.and_then(|c| c.latest),
    }
}

// ---------------------------------------------------------------------------
// Background check + shared status for /api/update
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct UpdateStatus {
    /// `idle` | `disabled` | `checking` | `done`
    pub state: String,
    pub current: String,
    pub latest: Option<String>,
    pub update_available: bool,
    pub url: Option<String>,
    pub command: String,
}

fn status_cell() -> &'static Mutex<UpdateStatus> {
    static STATUS: OnceLock<Mutex<UpdateStatus>> = OnceLock::new();
    STATUS.get_or_init(|| {
        Mutex::new(UpdateStatus {
            state: "idle".into(),
            current: CURRENT_VERSION.into(),
            latest: None,
            update_available: false,
            url: None,
            command: "forma-studio update".into(),
        })
    })
}

fn set_status(f: impl FnOnce(&mut UpdateStatus)) {
    if let Ok(mut s) = status_cell().lock() {
        f(&mut s);
    }
}

pub fn status_json() -> Value {
    status_cell()
        .lock()
        .map(|s| serde_json::to_value(&*s).unwrap_or_else(|_| json!({})))
        .unwrap_or_else(|_| json!({ "current": CURRENT_VERSION }))
}

pub fn disabled_by_env() -> bool {
    std::env::var("FORMA_STUDIO_NO_UPDATE_CHECK")
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            !(v.is_empty() || v == "0" || v == "false" || v == "no")
        })
        .unwrap_or(false)
}

/// Starts the non-blocking launch-time check. Prints a one-line notice when a
/// newer release exists; never prints anything when offline.
pub fn spawn_background_check(enabled: bool) {
    if !enabled || disabled_by_env() {
        set_status(|s| s.state = "disabled".into());
        return;
    }
    set_status(|s| s.state = "checking".into());
    std::thread::spawn(|| {
        let latest = latest_cached(BACKGROUND_TIMEOUT);
        let newer = latest
            .as_ref()
            .filter(|r| is_newer(&r.version, CURRENT_VERSION))
            .cloned();
        set_status(|s| {
            s.state = "done".into();
            s.latest = latest.as_ref().map(|r| r.version.clone());
            s.update_available = newer.is_some();
            s.url = latest.as_ref().map(|r| r.html_url.clone());
        });
        if let Some(rel) = newer {
            eprintln!(
                "\nUpdate available: forma-studio {CURRENT_VERSION} -> {} ({})\nRun `forma-studio update` to install it.\n",
                rel.version, rel.html_url
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Self-update
// ---------------------------------------------------------------------------

fn exe_suffix() -> &'static str {
    std::env::consts::EXE_SUFFIX
}

/// Removes `*.old` binaries left behind by a previous Windows self-update.
pub fn cleanup_old_binaries() {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
    else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".old") && BINARIES.iter().any(|b| name.starts_with(&format!("{b}{}", exe_suffix()))) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), String> {
    use std::process::Command;
    let mut attempts: Vec<Command> = Vec::new();
    if cfg!(windows) {
        // bsdtar ships with Windows 10+ and reads .zip; Git Bash's GNU tar does not.
        let sys_tar = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join("System32").join("tar.exe"))
            .unwrap_or_else(|| PathBuf::from("tar"));
        let mut c = Command::new(sys_tar);
        c.arg("-xf").arg(archive).arg("-C").arg(dest);
        attempts.push(c);
        let mut ps = Command::new("powershell");
        ps.args(["-NoProfile", "-NonInteractive", "-Command"]).arg(format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            archive.display(),
            dest.display()
        ));
        attempts.push(ps);
    } else {
        let mut c = Command::new("tar");
        c.arg("-xzf").arg(archive).arg("-C").arg(dest);
        attempts.push(c);
    }
    let mut last = String::from("no extractor available");
    for mut cmd in attempts {
        match cmd.output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => last = String::from_utf8_lossy(&o.stderr).trim().to_string(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("could not extract {}: {last}", archive.display()))
}

fn find_extracted(root: &Path, file: &str) -> Option<PathBuf> {
    let direct = root.join(file);
    if direct.is_file() {
        return Some(direct);
    }
    fs::read_dir(root).ok()?.flatten().find_map(|e| {
        let p = e.path().join(file);
        (e.path().is_dir() && p.is_file()).then_some(p)
    })
}

fn permission_hint(dir: &Path, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "cannot write to {} ({e}). If Forma Studio was installed by a system package \
             (.deb/.rpm/pacman/.pkg/Homebrew), upgrade with that package manager instead.",
            dir.display()
        )
    } else {
        format!("cannot replace binary in {}: {e}", dir.display())
    }
}

/// Atomically swaps `dst` for `src`. On Windows the (possibly running) `dst` is
/// renamed to `dst.old` first, since a running exe can be renamed but not overwritten.
fn replace_binary(src: &Path, dst: &Path) -> Result<(), String> {
    let dir = dst.parent().unwrap_or(Path::new("."));
    if cfg!(windows) {
        let mut old = PathBuf::from(format!("{}.old", dst.display()));
        if old.exists() && fs::remove_file(&old).is_err() {
            old = PathBuf::from(format!("{}.{}.old", dst.display(), std::process::id()));
        }
        let had_dst = dst.exists();
        if had_dst {
            fs::rename(dst, &old).map_err(|e| permission_hint(dir, &e))?;
        }
        if let Err(e) = fs::copy(src, dst) {
            if had_dst {
                let _ = fs::rename(&old, dst);
            }
            return Err(permission_hint(dir, &e));
        }
        Ok(())
    } else {
        let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let staged = dir.join(format!(".{name}.update"));
        fs::copy(src, &staged).map_err(|e| permission_hint(dir, &e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&staged, fs::Permissions::from_mode(0o755));
        }
        fs::rename(&staged, dst).map_err(|e| {
            let _ = fs::remove_file(&staged);
            permission_hint(dir, &e)
        })
    }
}

/// `forma-studio update [--check]`.
pub fn run_update(check_only: bool) -> Result<(), String> {
    println!("Installed: forma-studio {CURRENT_VERSION}");
    let latest = fetch_latest(Duration::from_secs(15))?;
    write_cache(&latest);
    println!("Latest release: {} ({})", latest.version, latest.tag);
    if !is_newer(&latest.version, CURRENT_VERSION) {
        println!("forma-studio is up to date.");
        return Ok(());
    }
    if check_only {
        println!("Update available: {CURRENT_VERSION} -> {}", latest.version);
        println!("Release notes: {}", latest.html_url);
        println!("Run `forma-studio update` to install it.");
        return Ok(());
    }

    let asset_name = current_asset_name(&latest.version).ok_or_else(|| {
        format!(
            "no prebuilt package for {}-{}; build from source or use your package manager",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let asset = latest
        .asset(&asset_name)
        .ok_or_else(|| format!("release {} has no asset {asset_name}", latest.tag))?;
    let sums_asset = latest
        .asset(SUMS_FILE)
        .ok_or_else(|| format!("release {} has no {SUMS_FILE}; refusing to install unverified binaries", latest.tag))?;

    let sums = String::from_utf8_lossy(&download(&sums_asset.url, Duration::from_secs(30))?).into_owned();
    let expected = expected_sha256(&sums, &asset_name)
        .ok_or_else(|| format!("{SUMS_FILE} has no entry for {asset_name}"))?;
    println!("Downloading {asset_name}...");
    let bytes = download(&asset.url, Duration::from_secs(600))?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(format!(
            "checksum mismatch for {asset_name}: expected {expected}, got {actual}; nothing was installed"
        ));
    }
    println!("Checksum OK (sha256 {})", &actual[..16]);

    let work = std::env::temp_dir().join(format!("forma-studio-update-{}-{}", std::process::id(), now_secs()));
    let unpack = work.join("unpacked");
    fs::create_dir_all(&unpack).map_err(|e| format!("create {}: {e}", unpack.display()))?;
    let archive = work.join(&asset_name);
    fs::write(&archive, &bytes).map_err(|e| format!("write {}: {e}", archive.display()))?;
    let result = install_from(&unpack, &archive);
    let _ = fs::remove_dir_all(&work);
    let installed = result?;

    println!("Updated forma-studio {CURRENT_VERSION} -> {}", latest.version);
    for p in installed {
        let shown = p.display().to_string();
        println!("  replaced {}", shown.strip_prefix(r"\\?\").unwrap_or(&shown));
    }
    Ok(())
}

fn install_from(unpack: &Path, archive: &Path) -> Result<Vec<PathBuf>, String> {
    extract_archive(archive, unpack)?;
    let exe = std::env::current_exe().map_err(|e| format!("locate current exe: {e}"))?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let bin_dir = exe.parent().ok_or("current exe has no parent dir")?.to_path_buf();

    let studio_src = find_extracted(unpack, &format!("forma-studio{}", exe_suffix()))
        .ok_or("archive does not contain forma-studio")?;
    let mut installed = Vec::new();
    // Companion binaries first (only if installed next to forma-studio), then ourselves.
    for name in ["forma", "forma-mcp"] {
        let file = format!("{name}{}", exe_suffix());
        let dst = bin_dir.join(&file);
        if let (true, Some(src)) = (dst.exists(), find_extracted(unpack, &file)) {
            replace_binary(&src, &dst)?;
            installed.push(dst);
        }
    }
    replace_binary(&studio_src, &exe)?;
    installed.push(exe);
    Ok(installed)
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), kept local to avoid a crypto dependency for one digest.
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_and_plain_versions() {
        let v = parse_version("studio-v0.5.0").unwrap();
        assert_eq!((v.major, v.minor, v.patch, v.pre), (0, 5, 0, None));
        assert_eq!(parse_version("v1.2.3"), parse_version("1.2.3"));
        assert_eq!(parse_version("0.6.0-rc.1").unwrap().pre.as_deref(), Some("rc.1"));
        assert_eq!(parse_version("0.5.0+build.7"), parse_version("0.5.0"));
        for bad in ["", "0.5", "x.y.z", "1.2.3.4", "0.5.0-", "studio-0.5.0"] {
            assert!(parse_version(bad).is_none(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn version_comparison_follows_semver() {
        assert!(is_newer("0.5.1", "0.5.0"));
        assert!(is_newer("studio-v0.6.0", "0.5.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("0.10.0", "0.9.0"), "numeric, not lexical");
        assert!(!is_newer("0.5.0", "0.5.0"));
        assert!(!is_newer("0.4.2", "0.5.0"));
        assert!(is_newer("0.6.0", "0.6.0-rc.2"), "release beats its pre-release");
        assert!(!is_newer("0.6.0-rc.2", "0.6.0"));
        assert!(is_newer("0.6.0-rc.10", "0.6.0-rc.2"));
        assert!(is_newer("0.6.0-rc.1", "0.6.0-beta.3"));
        assert!(!is_newer("garbage", "0.5.0"));
        assert!(!is_newer(CURRENT_VERSION, CURRENT_VERSION));
    }

    #[test]
    fn selects_release_asset_for_each_platform() {
        let v = "0.5.0";
        assert_eq!(asset_name_for(v, "windows", "x86_64").as_deref(), Some("forma-studio-0.5.0-windows-x86_64.zip"));
        assert_eq!(asset_name_for(v, "macos", "aarch64").as_deref(), Some("forma-studio-0.5.0-macos-aarch64.tar.gz"));
        assert_eq!(asset_name_for(v, "macos", "x86_64").as_deref(), Some("forma-studio-0.5.0-macos-x86_64.tar.gz"));
        assert_eq!(asset_name_for(v, "linux", "x86_64").as_deref(), Some("forma-studio-0.5.0-linux-x86_64.tar.gz"));
        assert_eq!(asset_name_for(v, "linux", "aarch64"), None);
        assert_eq!(asset_name_for(v, "windows", "aarch64"), None);
        assert_eq!(asset_name_for(v, "freebsd", "x86_64"), None);
    }

    #[test]
    fn release_workflow_produces_the_assets_the_updater_expects() {
        let wf = include_str!("../../../.github/workflows/studio-release.yml");
        for suffix in ["windows-x86_64.zip", "macos-aarch64.tar.gz", "macos-x86_64.tar.gz", "linux-x86_64.tar.gz"] {
            assert!(wf.contains(&format!("}}-{suffix}")), "workflow must build forma-studio-<ver>-{suffix}");
        }
        assert!(wf.contains(SUMS_FILE));
        assert!(wf.contains(TAG_PREFIX));
    }

    #[test]
    fn parses_github_latest_release_payload() {
        let v = json!({
            "tag_name": "studio-v0.6.0",
            "html_url": "https://github.com/HatemSaadallah/forma-studio/releases/tag/studio-v0.6.0",
            "draft": false,
            "assets": [
                {"name": "forma-studio-0.6.0-windows-x86_64.zip", "browser_download_url": "https://example.invalid/a.zip"},
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.invalid/sums"},
                {"name": "broken"}
            ]
        });
        let rel = parse_release_json(&v).unwrap();
        assert_eq!(rel.version, "0.6.0");
        assert_eq!(rel.tag, "studio-v0.6.0");
        assert_eq!(rel.assets.len(), 2);
        assert!(rel.asset("SHA256SUMS.txt").is_some());
        assert!(parse_release_json(&json!({"tag_name": "nightly"})).is_none());
        assert!(parse_release_json(&json!({"tag_name": "studio-v1.0.0", "draft": true})).is_none());
    }

    #[test]
    fn reads_checksums_listing() {
        let h = "a".repeat(64);
        let sums = format!("{h}  forma-studio-0.5.0-linux-x86_64.tar.gz\n{}  *forma-studio-0.5.0-windows-x86_64.zip\n", "B".repeat(64));
        assert_eq!(expected_sha256(&sums, "forma-studio-0.5.0-linux-x86_64.tar.gz"), Some(h));
        assert_eq!(expected_sha256(&sums, "forma-studio-0.5.0-windows-x86_64.zip"), Some("b".repeat(64)));
        assert_eq!(expected_sha256(&sums, "missing.zip"), None);
        assert_eq!(expected_sha256("zz  x.zip", "x.zip"), None);
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn cache_freshness_window_is_24h() {
        assert!(cache_is_fresh(1_000, 1_000));
        assert!(cache_is_fresh(1_000, 1_000 + CHECK_INTERVAL_SECS - 1));
        assert!(!cache_is_fresh(1_000, 1_000 + CHECK_INTERVAL_SECS));
        assert!(!cache_is_fresh(5_000, 1_000), "clock went backwards: re-check");
    }

    #[test]
    fn replace_binary_swaps_file_and_cleans_staging() {
        let dir = std::env::temp_dir().join(format!("forma_update_test_{}_{}", std::process::id(), now_secs()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("new-bin");
        let dst = dir.join(format!("forma-studio{}", exe_suffix()));
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        replace_binary(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        if cfg!(windows) {
            assert_eq!(fs::read(format!("{}.old", dst.display())).unwrap(), b"old");
        }
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".update"))
            .collect();
        assert!(leftovers.is_empty(), "staging files left behind: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
