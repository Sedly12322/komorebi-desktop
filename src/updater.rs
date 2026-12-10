use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_SLUG: &str = "Sedly12322/komorebi-desktop";
pub const RELEASES_URL: &str = "https://github.com/Sedly12322/komorebi-desktop/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    pub url: String,
    pub notes: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub sha256_url: Option<String>,
    pub tarball_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateOutcome {
    InstalledReadyToRestart(String),
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    ExternalInstallerLaunched(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub browser_download_url: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    tarball_url: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct GithubTag {
    #[serde(default)]
    name: String,
    #[serde(default)]
    tarball_url: String,
}

pub fn parse_semver(raw: &str) -> (u32, u32, u32) {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let base = cleaned.split('-').next().unwrap_or(cleaned);
    let mut parts = base.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn extract_cargo_package_version(toml_text: &str) -> Option<String> {
    let mut in_package = false;
    for raw_line in toml_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_package = line == "[package]";
            continue;
        }
        if in_package {
            if let Some(rest) = line.strip_prefix("version") {
                let rest = rest.trim_start();
                if let Some(after_eq) = rest.strip_prefix('=') {
                    let val = after_eq
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'')
                        .trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn select_platform_asset<'a>(
    assets: &'a [ReleaseAsset],
    target_os: &str,
) -> (Option<&'a ReleaseAsset>, Option<&'a ReleaseAsset>) {
    let sha_asset = assets.iter().find(|a| {
        let low = a.name.to_ascii_lowercase();
        low == "sha256sums.txt" || low.ends_with(".sha256")
    });

    let binary_asset = match target_os {
        "linux" => {
            let candidates: Vec<&ReleaseAsset> = assets
                .iter()
                .filter(|a| {
                    let low = a.name.to_ascii_lowercase();
                    !low.ends_with(".sha256")
                        && !low.ends_with(".txt")
                        && !low.ends_with(".sig")
                        && !low.ends_with(".asc")
                        && low.contains("linux")
                        && (low.contains("x86_64") || low.contains("amd64") || low.contains("komorebi"))
                })
                .collect();
            candidates
                .iter()
                .copied()
                .find(|a| !a.name.to_ascii_lowercase().ends_with(".tar.gz"))
                .or_else(|| candidates.first().copied())
        }
        "windows" => {
            let exe = assets.iter().find(|a| {
                let low = a.name.to_ascii_lowercase();
                low.ends_with(".exe")
                    && !low.contains("setup")
                    && !low.contains("installer")
                    && (low.contains("windows") || low.contains("komorebi"))
            });
            exe.or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_ascii_lowercase();
                    low.ends_with(".exe")
                })
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_ascii_lowercase();
                    low.ends_with(".zip") && low.contains("windows")
                })
            })
        }
        _ => None,
    };

    (binary_asset, sha_asset)
}

pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.to_ascii_lowercase();
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let rest: Vec<&str> = parts.collect();
        let is_hex64 = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        if !is_hex64 {
            continue;
        }
        if rest.is_empty() {
            return Some(hash.to_ascii_lowercase());
        }
        for name_part in rest {
            let cleaned = name_part.trim_start_matches('*');
            let base = Path::new(cleaned)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(cleaned)
                .to_ascii_lowercase();
            if base == target {
                return Some(hash.to_ascii_lowercase());
            }
        }
    }
    None
}

fn candidate_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

pub fn check_for_updates(client: &Client) -> Result<UpdateInfo, String> {
    let mut best: Option<UpdateInfo> = None;
    let mut best_ver = parse_semver(APP_VERSION);
    let mut had_success = false;
    let mut last_err = String::new();

    // 1. GitHub Releases list (with fallback to /releases/latest)
    let list_url = format!("https://api.github.com/repos/{REPO_SLUG}/releases?per_page=10");
    let releases: Vec<GithubRelease> = match client
        .get(&list_url)
        .header("Accept", "application/vnd.github+json")
        .send()
    {
        Ok(resp) if resp.status().is_success() => {
            had_success = true;
            resp.json::<Vec<GithubRelease>>()
                .map_err(|e| {
                    last_err = format!("Invalid GitHub releases JSON: {e}");
                    last_err.clone()
                })
                .unwrap_or_default()
        }
        Ok(resp) => {
            last_err = format!("GitHub API HTTP {}", resp.status().as_u16());
            Vec::new()
        }
        Err(e) => {
            last_err = format!("Update check failed: {e}");
            Vec::new()
        }
    };

    let releases = if releases.is_empty() {
        let latest_url = format!("https://api.github.com/repos/{REPO_SLUG}/releases/latest");
        match client
            .get(&latest_url)
            .header("Accept", "application/vnd.github+json")
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                had_success = true;
                resp.json::<GithubRelease>()
                    .map(|r| vec![r])
                    .unwrap_or_default()
            }
            Ok(resp) => {
                if last_err.is_empty() {
                    last_err = format!("GitHub API HTTP {}", resp.status().as_u16());
                }
                Vec::new()
            }
            Err(e) => {
                if last_err.is_empty() {
                    last_err = format!("Update check failed: {e}");
                }
                Vec::new()
            }
        }
    } else {
        releases
    };

    for rel in releases.into_iter().filter(|r| !r.draft) {
        let latest = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
        if latest.is_empty() {
            continue;
        }
        let ver = parse_semver(&latest);
        if ver >= best_ver || best.is_none() {
            let (asset, sha) = select_platform_asset(&rel.assets, candidate_os());
            best_ver = ver.max(best_ver);
            best = Some(UpdateInfo {
                current: APP_VERSION.to_string(),
                latest: latest.clone(),
                has_update: is_newer_version(&latest, APP_VERSION),
                url: if rel.html_url.is_empty() {
                    RELEASES_URL.to_string()
                } else {
                    rel.html_url
                },
                notes: rel.body,
                asset_url: asset.map(|a| a.browser_download_url.clone()),
                asset_name: asset.map(|a| a.name.clone()),
                sha256_url: sha.map(|s| s.browser_download_url.clone()),
                tarball_url: if rel.tarball_url.is_empty() {
                    None
                } else {
                    Some(rel.tarball_url)
                },
            });
        }
    }

    // 2. GitHub Tags (in case a tag exists without release notes yet)
    let tags_url = format!("https://api.github.com/repos/{REPO_SLUG}/tags?per_page=10");
    if let Ok(resp) = client
        .get(&tags_url)
        .header("Accept", "application/vnd.github+json")
        .send()
    {
        if resp.status().is_success() {
            had_success = true;
            if let Ok(tags) = resp.json::<Vec<GithubTag>>() {
                for tag in tags {
                    let clean = tag.name.trim().trim_start_matches(['v', 'V']).to_string();
                    if clean.is_empty() {
                        continue;
                    }
                    let ver = parse_semver(&clean);
                    if ver > best_ver {
                        best_ver = ver;
                        best = Some(UpdateInfo {
                            current: APP_VERSION.to_string(),
                            latest: clean.clone(),
                            has_update: is_newer_version(&clean, APP_VERSION),
                            url: format!("https://github.com/{REPO_SLUG}/releases/tag/{}", tag.name),
                            notes: String::new(),
                            asset_url: None,
                            asset_name: None,
                            sha256_url: None,
                            tarball_url: if tag.tarball_url.is_empty() {
                                None
                            } else {
                                Some(tag.tarball_url)
                            },
                        });
                    }
                }
            }
        }
    }

    // 3. Branch Cargo.toml fallback (`rust-rewrite`, `main`)
    for branch in ["rust-rewrite", "main"] {
        let raw_url = format!("https://raw.githubusercontent.com/{REPO_SLUG}/{branch}/Cargo.toml");
        if let Ok(resp) = client.get(&raw_url).send() {
            if resp.status().is_success() {
                had_success = true;
                if let Ok(text) = resp.text() {
                    if let Some(ver_str) = extract_cargo_package_version(&text) {
                        let ver = parse_semver(&ver_str);
                        if ver > best_ver {
                            best_ver = ver;
                            best = Some(UpdateInfo {
                                current: APP_VERSION.to_string(),
                                latest: ver_str.clone(),
                                has_update: is_newer_version(&ver_str, APP_VERSION),
                                url: format!("https://github.com/{REPO_SLUG}/tree/{branch}"),
                                notes: format!("Source update from branch {branch}"),
                                asset_url: None,
                                asset_name: None,
                                sha256_url: None,
                                tarball_url: Some(format!(
                                    "https://api.github.com/repos/{REPO_SLUG}/tarball/{branch}"
                                )),
                            });
                        }
                    }
                }
            }
        }
    }

    if let Some(info) = best {
        Ok(info)
    } else if had_success {
        Ok(UpdateInfo {
            current: APP_VERSION.to_string(),
            latest: APP_VERSION.to_string(),
            has_update: false,
            url: RELEASES_URL.to_string(),
            notes: String::new(),
            asset_url: None,
            asset_name: None,
            sha256_url: None,
            tarball_url: None,
        })
    } else if last_err.is_empty() {
        Err("Unable to reach GitHub update endpoint".to_string())
    } else {
        Err(last_err)
    }
}

fn current_exe_cleaned() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let raw = exe.to_string_lossy();
    let trimmed = raw.strip_suffix(" (deleted)").unwrap_or(&raw);
    Some(PathBuf::from(trimmed))
}

fn installed_share_exe() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("komorebi-desktop/komorebi-desktop"))
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".komorebi_write_probe_{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn resolve_target_exe_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(cur) = current_exe_cleaned() {
            let cur_str = cur.to_string_lossy();
            let in_cargo_target = cur_str.contains("/target/debug/") || cur_str.contains("/target/release/");
            let in_usr = cur_str.starts_with("/usr/");
            if !in_cargo_target && !in_usr {
                if let Some(parent) = cur.parent() {
                    if is_dir_writable(parent) {
                        return Ok(cur);
                    }
                }
            }
        }
        if let Some(share_exe) = installed_share_exe() {
            if let Some(parent) = share_exe.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
            }
            return Ok(share_exe);
        }
        current_exe_cleaned().ok_or_else(|| "Cannot determine executable path".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        current_exe_cleaned().ok_or_else(|| "Cannot determine executable path".to_string())
    }
}

fn stream_download_to_file<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    frac_start: f32,
    frac_end: f32,
    mut on_progress: F,
    label: &str,
) -> Result<(), String>
where
    F: FnMut(String, Option<f32>),
{
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating staging dir: {e}"))?;
    }
    let mut resp = client
        .get(url)
        .header("Accept", "application/octet-stream")
        .send()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut out = File::create(dest).map_err(|e| format!("Failed creating temp file: {e}"))?;
    let mut buf = [0u8; 32 * 1024];
    let mut done: u64 = 0;
    let mut last_pct: u64 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(dest);
            return Err("Update cancelled".to_string());
        }
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("Network read error: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Disk write error: {e}"))?;
        done += n as u64;

        if total > 0 {
            let pct = (done.saturating_mul(100)) / total;
            if pct >= last_pct + 2 || done == total {
                last_pct = pct;
                let frac = frac_start + (frac_end - frac_start) * (done as f32 / total as f32);
                on_progress(format!("{label} ({pct}%)"), Some(frac));
            }
        }
    }
    out.flush().map_err(|e| format!("Flush error: {e}"))?;
    Ok(())
}

fn verify_sha256_if_available(
    client: &Client,
    sha_url: Option<&str>,
    asset_name: Option<&str>,
    file_path: &Path,
) -> Result<(), String> {
    let (Some(url), Some(name)) = (sha_url, asset_name) else {
        return Ok(());
    };
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Failed to fetch SHA-256 checksums: {e}"))?;
    if !resp.status().is_success() {
        return Ok(());
    }
    let text = resp
        .text()
        .map_err(|e| format!("Invalid checksum text: {e}"))?;
    let Some(expected) = parse_sha256_for_asset(&text, name) else {
        return Ok(());
    };

    let mut f = File::open(file_path).map_err(|e| format!("Failed to hash download: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Hash read error: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = hex::encode(hasher.finalize());
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch for {name} (expected {expected}, got {actual})"
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn ensure_local_bin_symlinks(target_exe: &Path) {
    if let Some(home) = dirs::home_dir() {
        let bin_dir = home.join(".local/bin");
        let _ = fs::create_dir_all(&bin_dir);
        for name in ["komorebi-desktop", "komorebi"] {
            let link = bin_dir.join(name);
            let _ = fs::remove_file(&link);
            let _ = std::os::unix::fs::symlink(target_exe, &link);
        }
    }
}

#[cfg(target_os = "linux")]
fn atomic_install_linux_binary(new_bin: &Path, target_exe: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let parent = target_exe
        .parent()
        .ok_or_else(|| "Target executable has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
    let staged = parent.join(format!(".komorebi-desktop.update.{}.tmp", std::process::id()));
    fs::copy(new_bin, &staged).map_err(|e| format!("Staging binary copy failed: {e}"))?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod +x failed: {e}"))?;
    fs::rename(&staged, target_exe).map_err(|e| {
        let _ = fs::remove_file(&staged);
        format!("Atomic binary swap failed: {e}")
    })?;

    if let Some(share_exe) = installed_share_exe() {
        if share_exe != target_exe && share_exe.parent().map(|p| p.exists()).unwrap_or(false) {
            let staged_share = share_exe
                .parent()
                .unwrap()
                .join(format!(".komorebi-desktop.share.{}.tmp", std::process::id()));
            if fs::copy(target_exe, &staged_share).is_ok() {
                let _ = fs::set_permissions(&staged_share, fs::Permissions::from_mode(0o755));
                let _ = fs::rename(&staged_share, &share_exe);
            }
        }
        ensure_local_bin_symlinks(&share_exe);
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_dir_recursive(src: &Path, dst: &Path) {
    if fs::create_dir_all(dst).is_err() {
        return;
    }
    if let Ok(entries) = fs::read_dir(src) {
        for entry in entries.flatten() {
            let p = entry.path();
            let target = dst.join(entry.file_name());
            if p.is_dir() {
                copy_dir_recursive(&p, &target);
            } else {
                let _ = fs::copy(&p, &target);
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn find_file_named(root: &Path, target_name: &str, max_depth: usize) -> Option<PathBuf> {
    if max_depth == 0 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_name().to_string_lossy() == target_name && p.is_file() {
            return Some(p);
        }
        if p.is_dir() {
            dirs.push(p);
        }
    }
    for d in dirs {
        if let Some(found) = find_file_named(&d, target_name, max_depth - 1) {
            return Some(found);
        }
    }
    None
}

pub fn perform_update<F>(
    client: &Client,
    info: &UpdateInfo,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<UpdateOutcome, String>
where
    F: FnMut(String, Option<f32>),
{
    let stage_dir = std::env::temp_dir().join(format!("komorebi-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir).map_err(|e| format!("Temp dir error: {e}"))?;

    let result = perform_update_inner(client, info, &stage_dir, cancel, &mut on_progress);
    let _ = fs::remove_dir_all(&stage_dir);
    result
}

fn perform_update_inner<F>(
    client: &Client,
    info: &UpdateInfo,
    stage_dir: &Path,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Result<UpdateOutcome, String>
where
    F: FnMut(String, Option<f32>),
{
    // Path A: Prebuilt platform asset on GitHub Release
    if let (Some(asset_url), Some(asset_name)) = (&info.asset_url, &info.asset_name) {
        on_progress(format!("Downloading {asset_name}..."), Some(0.05));
        let downloaded = stage_dir.join(asset_name);
        stream_download_to_file(
            client,
            asset_url,
            &downloaded,
            cancel,
            0.05,
            0.80,
            &mut *on_progress,
            &format!("Downloading {asset_name}"),
        )?;

        on_progress("Verifying download integrity...".to_string(), Some(0.84));
        verify_sha256_if_available(
            client,
            info.sha256_url.as_deref(),
            Some(asset_name.as_str()),
            &downloaded,
        )?;

        #[cfg(target_os = "linux")]
        {
            on_progress("Installing new binary...".to_string(), Some(0.92));
            let bin_to_install = if asset_name.to_ascii_lowercase().ends_with(".tar.gz") {
                let unpack = stage_dir.join("unpack");
                fs::create_dir_all(&unpack).map_err(|e| format!("Unpack dir error: {e}"))?;
                let out = Command::new("tar")
                    .args(["-xzf"])
                    .arg(&downloaded)
                    .arg("-C")
                    .arg(&unpack)
                    .output()
                    .map_err(|e| format!("Failed running tar: {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "tar extract failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    ));
                }
                find_file_named(&unpack, "komorebi-desktop", 3)
                    .or_else(|| find_file_named(&unpack, "komorebi-desktop-linux-x86_64", 3))
                    .ok_or_else(|| "Binary not found inside release archive".to_string())?
            } else {
                downloaded
            };

            let target = resolve_target_exe_path()?;
            atomic_install_linux_binary(&bin_to_install, &target)?;
            on_progress(format!("Updated to v{}", info.latest), Some(1.0));
            return Ok(UpdateOutcome::InstalledReadyToRestart(format!(
                "Updated to v{}. Ready to restart.",
                info.latest
            )));
        }

        #[cfg(target_os = "windows")]
        {
            let low = asset_name.to_ascii_lowercase();
            if low.contains("setup") || low.contains("installer") {
                on_progress("Launching Windows installer...".to_string(), Some(0.95));
                Command::new(&downloaded)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("Failed launching installer: {e}"))?;
                return Ok(UpdateOutcome::ExternalInstallerLaunched(
                    "Installer launched".to_string(),
                ));
            }

            let target = resolve_target_exe_path()?;
            let new_exe = if low.ends_with(".zip") {
                let unpack = stage_dir.join("unpack");
                fs::create_dir_all(&unpack).map_err(|e| format!("Unpack dir error: {e}"))?;
                let st = Command::new("tar")
                    .args(["-xf"])
                    .arg(&downloaded)
                    .arg("-C")
                    .arg(&unpack)
                    .status()
                    .map_err(|e| format!("Failed extracting zip: {e}"))?;
                if !st.success() {
                    return Err("Zip extraction failed".to_string());
                }
                unpack.join("komorebi-desktop.exe")
            } else {
                downloaded
            };

            if !new_exe.is_file() {
                return Err("Executable missing in update package".to_string());
            }
            let backup = target.with_extension("exe.old");
            let _ = fs::remove_file(&backup);
            fs::rename(&target, &backup)
                .map_err(|e| format!("Could not move running executable: {e}"))?;
            fs::copy(&new_exe, &target).map_err(|e| {
                let _ = fs::rename(&backup, &target);
                format!("Failed copying new executable: {e}")
            })?;
            on_progress(format!("Updated to v{}", info.latest), Some(1.0));
            return Ok(UpdateOutcome::InstalledReadyToRestart(format!(
                "Updated to v{}. Ready to restart.",
                info.latest
            )));
        }
    }

    // Path B: Linux Source Tarball Build Fallback (`cargo build --release`)
    #[cfg(target_os = "linux")]
    {
        let cargo_bin = crate::wallpaper::resolve_command_path("cargo").ok_or_else(|| {
            "No prebuilt Linux asset on release and `cargo` is not installed. Download manually from GitHub Releases."
                .to_string()
        })?;
        let tarball_url = info.tarball_url.clone().unwrap_or_else(|| {
            format!("https://api.github.com/repos/{REPO_SLUG}/tarball/v{}", info.latest)
        });
        let tar_path = stage_dir.join("source.tar.gz");
        on_progress(format!("Downloading v{} source...", info.latest), Some(0.05));
        stream_download_to_file(
            client,
            &tarball_url,
            &tar_path,
            cancel,
            0.05,
            0.30,
            &mut *on_progress,
            &format!("Downloading v{} source", info.latest),
        )?;

        if cancel.load(Ordering::Relaxed) {
            return Err("Update cancelled".to_string());
        }
        on_progress("Extracting source archive...".to_string(), Some(0.35));
        let src_dir = stage_dir.join("src");
        fs::create_dir_all(&src_dir).map_err(|e| format!("Failed create src dir: {e}"))?;
        let tar_out = Command::new("tar")
            .args(["-xzf"])
            .arg(&tar_path)
            .arg("-C")
            .arg(&src_dir)
            .output()
            .map_err(|e| format!("Failed executing tar: {e}"))?;
        if !tar_out.status.success() {
            return Err(format!(
                "Source extract failed: {}",
                String::from_utf8_lossy(&tar_out.stderr)
            ));
        }

        let manifest = find_file_named(&src_dir, "Cargo.toml", 3)
            .ok_or_else(|| "Cargo.toml not found in downloaded source".to_string())?;
        let project_root = manifest
            .parent()
            .ok_or_else(|| "Invalid Cargo.toml path".to_string())?
            .to_path_buf();

        on_progress(
            format!("Compiling v{} with cargo (--release)...", info.latest),
            Some(0.50),
        );
        let build_out = Command::new(&cargo_bin)
            .args(["build", "--release", "--manifest-path"])
            .arg(&manifest)
            .output()
            .map_err(|e| format!("Failed spawning cargo build: {e}"))?;
        if !build_out.status.success() {
            let err_tail: String = String::from_utf8_lossy(&build_out.stderr)
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!("cargo build failed:\n{err_tail}"));
        }

        let built_bin = project_root.join("target/release/komorebi-desktop");
        if !built_bin.is_file() {
            return Err("Compiled binary not found after cargo build".to_string());
        }

        on_progress("Installing compiled binary...".to_string(), Some(0.92));
        let target = resolve_target_exe_path()?;
        atomic_install_linux_binary(&built_bin, &target)?;

        if let Some(share_exe) = installed_share_exe() {
            if let Some(share_dir) = share_exe.parent() {
                let assets_src = project_root.join("assets");
                if assets_src.is_dir() {
                    copy_dir_recursive(&assets_src, &share_dir.join("assets"));
                }
            }
        }

        on_progress(format!("Updated to v{}", info.latest), Some(1.0));
        Ok(UpdateOutcome::InstalledReadyToRestart(format!(
            "Built and installed v{}. Ready to restart.",
            info.latest
        )))
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (client, info, stage_dir, cancel, on_progress);
        Err("No compatible binary asset found for this release. Open GitHub Releases to download manually.".to_string())
    }
}

pub fn cleanup_old_update_artifacts() {
    if let Some(cur) = current_exe_cleaned() {
        let old_win = cur.with_extension("exe.old");
        let _ = fs::remove_file(old_win);
        if let Some(parent) = cur.parent() {
            if let Ok(entries) = fs::read_dir(parent) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let s = name.to_string_lossy();
                    if s.starts_with(".komorebi-desktop.") && s.ends_with(".tmp") {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
}

pub fn restart_application() -> Result<(), String> {
    let exe = resolve_target_exe_path()
        .or_else(|_| current_exe_cleaned().ok_or_else(|| "Missing exe path".to_string()))?;
    let launch_path = if exe.is_file() {
        exe
    } else if let Some(share) = installed_share_exe().filter(|p| p.is_file()) {
        share
    } else {
        return Err("Updated binary not found on disk".to_string());
    };

    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    Command::new(&launch_path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed restarting application: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert_eq!(parse_semver("v3.1.2-beta"), (3, 1, 2));
        assert!(is_newer_version("v3.0.1", "3.0.0"));
        assert!(!is_newer_version("3.0.0", "3.0.0"));
        assert!(!is_newer_version("v2.0.6", "3.0.0"));
    }

    #[test]
    fn extracts_cargo_package_version_only() {
        let toml = r#"
[package]
name = "komorebi-desktop"
version = "3.0.1"
edition = "2021"

[dependencies]
serde = { version = "1.0" }
"#;
        assert_eq!(
            extract_cargo_package_version(toml).as_deref(),
            Some("3.0.1")
        );
    }

    #[test]
    fn selects_platform_assets_and_checksums() {
        let assets = vec![
            ReleaseAsset {
                name: "komorebi-desktop-linux-x86_64".into(),
                browser_download_url: "https://example.com/linux-bin".into(),
            },
            ReleaseAsset {
                name: "komorebi-desktop-windows-x86_64.exe".into(),
                browser_download_url: "https://example.com/win.exe".into(),
            },
            ReleaseAsset {
                name: "SHA256SUMS.txt".into(),
                browser_download_url: "https://example.com/SHA256SUMS.txt".into(),
            },
        ];

        let (lin, sha) = select_platform_asset(&assets, "linux");
        assert_eq!(lin.unwrap().name, "komorebi-desktop-linux-x86_64");
        assert_eq!(sha.unwrap().name, "SHA256SUMS.txt");

        let (win, _) = select_platform_asset(&assets, "windows");
        assert_eq!(win.unwrap().name, "komorebi-desktop-windows-x86_64.exe");
    }

    #[test]
    fn parses_sha256_for_named_asset() {
        let sums = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  komorebi-desktop-linux-x86_64
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210  dist/komorebi-desktop-windows-x86_64.exe
";
        assert_eq!(
            parse_sha256_for_asset(sums, "komorebi-desktop-linux-x86_64").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256_for_asset(sums, "komorebi-desktop-windows-x86_64.exe").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
    }
}
