use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::AppConfig;

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

pub fn expand_user_path(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if raw == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(raw)
}

/// Resolves a binary name or path, checking `~/.local/bin` even when GUI launchers omit it from `$PATH`.
pub fn resolve_command_path(name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let direct = expand_user_path(trimmed);
    if direct.is_absolute() && direct.is_file() {
        return Some(direct);
    }

    if !trimmed.contains('/') && !trimmed.contains('\\') {
        if let Some(home) = dirs::home_dir() {
            let local_bin = home.join(".local/bin").join(trimmed);
            if local_bin.is_file() {
                return Some(local_bin);
            }
            let cargo_bin = home.join(".cargo/bin").join(trimmed);
            if cargo_bin.is_file() {
                return Some(cargo_bin);
            }
        }
    }

    #[cfg(target_os = "windows")]
    let which_cmd = "where";
    #[cfg(not(target_os = "windows"))]
    let which_cmd = "which";

    let out = Command::new(which_cmd)
        .arg(trimmed)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if first.is_empty() {
        None
    } else {
        Some(PathBuf::from(first))
    }
}

pub fn command_exists(name: &str) -> bool {
    resolve_command_path(name).is_some()
}

/// Extracts `-p <Shell.qml>` or `--path <Shell.qml>` from `ps -eo args` output lines.
pub fn parse_quickshell_entry_from_ps_output(ps_output: &str) -> Option<String> {
    for line in ps_output.lines() {
        let lower = line.to_ascii_lowercase();
        if !(lower.contains("quickshell") || lower.contains("/qs ") || lower.starts_with("qs ")) {
            continue;
        }
        if lower.contains(" ipc ") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let mut i = 0usize;
        while i < tokens.len() {
            let tok = tokens[i];
            if tok == "-p" || tok == "--path" {
                if let Some(next) = tokens.get(i + 1) {
                    let candidate = expand_user_path(next);
                    if candidate.is_file() {
                        return Some(candidate.to_string_lossy().into_owned());
                    }
                }
            } else if let Some(val) = tok
                .strip_prefix("-p=")
                .or_else(|| tok.strip_prefix("--path="))
            {
                let candidate = expand_user_path(val);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
            i += 1;
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn find_quickshell_entry() -> Option<String> {
    if let Ok(out) = Command::new("ps")
        .args(["-eo", "args"])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(found) = parse_quickshell_entry_from_ps_output(&text) {
                return Some(found);
            }
        }
    }

    let candidates = [
        "~/.local/share/serpantinum/current/src/quickshell/Shell.qml",
        "~/.local/share/serpantinum/src/quickshell/Shell.qml",
        "~/.config/quickshell/shell.qml",
        "~/.config/quickshell/Shell.qml",
    ];
    for c in candidates {
        let p = expand_user_path(c);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn is_quickshell_running() -> bool {
    if let Ok(out) = Command::new("ps")
        .args(["-eo", "comm,args"])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let lower = line.to_ascii_lowercase();
                if lower.contains("quickshell") && !lower.contains(" ipc ") {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
pub fn is_quickshell_available() -> bool {
    if resolve_command_path("serpantinum").is_some() {
        return true;
    }
    (command_exists("qs") || command_exists("quickshell"))
        && (is_quickshell_running() || find_quickshell_entry().is_some())
}

#[cfg(not(target_os = "linux"))]
pub fn is_quickshell_available() -> bool {
    false
}

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub id: String,
    pub label: String,
}

pub fn get_available_monitors() -> Vec<MonitorInfo> {
    let mut monitors = vec![MonitorInfo {
        id: "all".to_string(),
        label: "All Monitors".to_string(),
    }];

    #[cfg(target_os = "linux")]
    {
        if let Some(hyprctl) = resolve_command_path("hyprctl") {
            if let Ok(out) = Command::new(hyprctl).args(["monitors", "-j"]).output() {
                if out.status.success() {
                    if let Ok(arr) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) {
                        for m in arr {
                            let name = m["name"].as_str().unwrap_or("");
                            if name.is_empty() {
                                continue;
                            }
                            let w = m["width"].as_u64().unwrap_or(0);
                            let h = m["height"].as_u64().unwrap_or(0);
                            let focused = m["focused"].as_bool().unwrap_or(false);
                            let suffix = if focused { " (focused)" } else { "" };
                            let label = if w > 0 && h > 0 {
                                format!("{name} ({w}x{h}){suffix}")
                            } else {
                                format!("{name}{suffix}")
                            };
                            monitors.push(MonitorInfo {
                                id: name.to_string(),
                                label,
                            });
                        }
                        return monitors;
                    }
                }
            }
        }

        if let Some(xrandr) = resolve_command_path("xrandr") {
            if let Ok(out) = Command::new(xrandr).arg("--query").output() {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    for line in text.lines() {
                        if line.contains(" connected") {
                            if let Some(name) = line.split_whitespace().next() {
                                monitors.push(MonitorInfo {
                                    id: name.to_string(),
                                    label: name.to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    monitors
}

#[derive(Debug, Clone)]
pub struct SetterOption {
    pub id: String,
    pub label: String,
    pub available: bool,
}

pub fn get_available_wallpaper_setters() -> Vec<SetterOption> {
    let mut list = vec![SetterOption {
        id: "auto".to_string(),
        label: "Auto-detect".to_string(),
        available: true,
    }];

    #[cfg(target_os = "linux")]
    {
        let script_exists = expand_user_path("~/.config/hypr/scripts/set-wallpaper.sh").exists();
        list.push(SetterOption {
            id: "set-wallpaper.sh".to_string(),
            label: "set-wallpaper.sh (Hyprland + Matugen)".to_string(),
            available: script_exists,
        });
        list.push(SetterOption {
            id: "quickshell".to_string(),
            label: "Quickshell / Serpantinum".to_string(),
            available: is_quickshell_available(),
        });

        let tools: &[(&str, &str)] = &[
            ("awww", "awww (Wayland)"),
            ("swww", "swww (Wayland)"),
            ("mpvpaper", "mpvpaper (Live Video)"),
            ("waypaper", "waypaper"),
            ("hyprpaper", "hyprpaper"),
            ("swaybg", "swaybg"),
            ("plasma-apply-wallpaperimage", "KDE Plasma"),
            ("gsettings", "GNOME (gsettings)"),
            ("xfconf-query", "XFCE (xfconf-query)"),
            ("feh", "feh (X11)"),
            ("nitrogen", "nitrogen (X11)"),
            ("xwinwrap", "xwinwrap (X11 Video)"),
        ];
        for (id, label) in tools {
            list.push(SetterOption {
                id: (*id).to_string(),
                label: (*label).to_string(),
                available: command_exists(id),
            });
        }
    }

    #[cfg(target_os = "windows")]
    {
        list.push(SetterOption {
            id: "windows_api".to_string(),
            label: "Windows Desktop API".to_string(),
            available: true,
        });
        list.push(SetterOption {
            id: "lively".to_string(),
            label: "Lively Wallpaper".to_string(),
            available: find_lively_exe().is_some(),
        });
    }

    list
}

fn substitute_placeholder(template: &str, file_path: &Path, monitor: &str) -> String {
    let abs = file_path.to_string_lossy();
    let quoted = shell_quote(&abs);
    let mut cmd = template.to_string();
    cmd = cmd.replace("\"{file}\"", &quoted);
    cmd = cmd.replace("'{file}'", &quoted);
    cmd = cmd.replace("{file}", &quoted);

    let mon = if monitor.is_empty() || monitor == "all" {
        String::new()
    } else {
        monitor.to_string()
    };
    cmd = cmd.replace("\"{monitor}\"", &shell_quote(&mon));
    cmd = cmd.replace("'{monitor}'", &shell_quote(&mon));
    cmd = cmd.replace("{monitor}", &shell_quote(&mon));
    cmd
}

#[cfg(target_os = "linux")]
fn run_shell(cmd: &str) -> Result<String, String> {
    let out = Command::new("sh")
        .args(["-c", cmd])
        .output()
        .map_err(|e| format!("Failed to launch command: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!("Command failed ({}): {msg}", out.status))
    }
}

#[cfg(target_os = "linux")]
fn spawn_daemon(cmd: &str) -> Result<(), String> {
    Command::new("sh")
        .args(["-c", cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to spawn daemon: {e}"))
}

#[cfg(target_os = "linux")]
fn ipc_output_has_error(out: &std::process::Output) -> Option<String> {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    if !out.status.success()
        || combined.contains("no running instance")
        || combined.contains("target not found")
        || combined.contains("function not found")
        || combined.contains("could not find")
    {
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exit status {}", out.status)
        };
        Some(detail)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn apply_via_quickshell(abs_path: &Path, monitor: &str) -> Result<String, String> {
    let target_mon = if monitor.is_empty() || monitor == "all" {
        "all"
    } else {
        monitor
    };
    let abs_str = abs_path.to_string_lossy().into_owned();
    let mut errors: Vec<String> = Vec::new();

    // 1. Direct Quickshell IPC with explicit -p <Shell.qml>
    if let (Some(qs_bin), Some(entry)) = (
        resolve_command_path("qs").or_else(|| resolve_command_path("quickshell")),
        find_quickshell_entry(),
    ) {
        match Command::new(&qs_bin)
            .args([
                "ipc",
                "-p",
                &entry,
                "call",
                "wallpaper",
                "setWallpaper",
                target_mon,
                &abs_str,
                "",
            ])
            .output()
        {
            Ok(out) => match ipc_output_has_error(&out) {
                None => return Ok("Wallpaper applied via Quickshell".to_string()),
                Some(err) => errors.push(format!("qs ipc -p: {err}")),
            },
            Err(e) => errors.push(format!("qs ipc -p spawn: {e}")),
        }
    }

    // 2. Serpantinum CLI wrapper (`serpantinum set wallpaper <path> <screen>`)
    if let Some(serp_bin) = resolve_command_path("serpantinum") {
        match Command::new(&serp_bin)
            .args(["set", "wallpaper", &abs_str, target_mon])
            .output()
        {
            Ok(out) => match ipc_output_has_error(&out) {
                None => return Ok("Wallpaper applied via Serpantinum".to_string()),
                Some(err) => errors.push(format!("serpantinum CLI: {err}")),
            },
            Err(e) => errors.push(format!("serpantinum CLI spawn: {e}")),
        }
    }

    // 3. Vanilla Quickshell without -p (default ~/.config/quickshell/shell.qml)
    if let Some(qs_bin) = resolve_command_path("qs").or_else(|| resolve_command_path("quickshell")) {
        for args in [
            vec!["ipc", "call", "wallpaper", "setWallpaper", target_mon, &abs_str, ""],
            vec!["ipc", "call", "wallpaper", "set", &abs_str],
        ] {
            if let Ok(out) = Command::new(&qs_bin).args(&args).output() {
                if ipc_output_has_error(&out).is_none() {
                    return Ok("Wallpaper applied via Quickshell".to_string());
                }
            }
        }
    }

    if errors.is_empty() {
        Err("Quickshell / Serpantinum is not installed or no Shell.qml entry found".to_string())
    } else {
        Err(format!("Quickshell wallpaper apply failed: {}", errors.join(" | ")))
    }
}

#[cfg(target_os = "linux")]
fn desktop_env() -> String {
    let xdg = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let ds = std::env::var("DESKTOP_SESSION").unwrap_or_default();
    let gdm = std::env::var("GDMSESSION").unwrap_or_default();
    format!("{xdg} {ds} {gdm}").to_ascii_lowercase()
}

#[cfg(target_os = "linux")]
fn is_gnome_family(de: &str) -> bool {
    ["gnome", "ubuntu", "cinnamon", "x-cinnamon", "mate", "budgie", "pantheon"]
        .iter()
        .any(|k| de.contains(k))
}

/// Syncs Matugen colors after wallpaper change for non-Quickshell backends.
pub fn trigger_matugen_refresh(file_path: &Path, is_video: bool, setter_used: &str) {
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let rice_cache = home.join(".cache/sedly-rice");
            if rice_cache.is_dir() {
                let _ = std::fs::write(
                    rice_cache.join("current_wallpaper"),
                    file_path.to_string_lossy().as_bytes(),
                );
            }
        }

        // Serpantinum's WallpaperEngine.qml runs Matugen automatically on setWallpaper().
        if matches!(
            setter_used,
            "quickshell" | "qs" | "serpantinum" | "set-wallpaper.sh"
        ) {
            return;
        }

        let path_owned = file_path.to_path_buf();
        std::thread::spawn(move || {
            let mut img_target = path_owned.clone();
            if is_video {
                if let Some(ffmpeg) = resolve_command_path("ffmpeg") {
                    let frame = PathBuf::from("/tmp/komorebi_matugen_frame.jpg");
                    let ok = Command::new(ffmpeg)
                        .args([
                            "-y",
                            "-hide_banner",
                            "-loglevel",
                            "error",
                            "-ss",
                            "00:00:01",
                            "-i",
                            &path_owned.to_string_lossy(),
                            "-frames:v",
                            "1",
                            "-q:v",
                            "2",
                        ])
                        .arg(&frame)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if ok && frame.is_file() {
                        img_target = frame;
                    } else {
                        return;
                    }
                } else {
                    return;
                }
            }

            let img_str = img_target.to_string_lossy().into_owned();
            if is_quickshell_running() {
                if let (Some(qs_bin), Some(entry)) = (
                    resolve_command_path("qs").or_else(|| resolve_command_path("quickshell")),
                    find_quickshell_entry(),
                ) {
                    let _ = Command::new(&qs_bin)
                        .args(["ipc", "-p", &entry, "call", "matugen", "generateImage", &img_str])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    let _ = Command::new(&qs_bin)
                        .args(["ipc", "-p", &entry, "call", "theme", "reloadColors"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            } else if let Some(matugen_bin) = resolve_command_path("matugen") {
                if expand_user_path("~/.config/matugen/config.toml").exists() {
                    let _ = Command::new(matugen_bin)
                        .args(["image", &img_str])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }

            if let Some(hyprctl) = resolve_command_path("hyprctl") {
                let _ = Command::new(hyprctl)
                    .arg("reload")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (file_path, is_video, setter_used);
    }
}

pub fn is_video_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "mp4" | "webm" | "mkv" | "mov" | "avi"))
        .unwrap_or(false)
}

pub fn set_desktop_wallpaper(
    file_path: &Path,
    config: &AppConfig,
    is_video: bool,
    monitor_override: Option<&str>,
) -> Result<String, String> {
    if !file_path.exists() {
        return Err(format!("Wallpaper file not found: {}", file_path.display()));
    }

    let abs_file = std::fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
    let is_video = is_video || is_video_path(&abs_file);
    let monitor = monitor_override.unwrap_or(&config.wallpaper_monitor);
    let custom = if is_video {
        config.custom_video_wallpaper_cmd.trim()
    } else {
        config.custom_wallpaper_cmd.trim()
    };

    #[cfg(target_os = "linux")]
    {
        if !custom.is_empty() {
            let cmd = substitute_placeholder(custom, &abs_file, monitor);
            if cmd.starts_with("mpvpaper") || cmd.starts_with("swaybg") || cmd.starts_with("xwinwrap")
            {
                spawn_daemon(&cmd)?;
                return Ok("Custom daemon started".to_string());
            }
            let _ = run_shell(&cmd)?;
            return Ok("Applied with custom command".to_string());
        }

        let is_specific = !monitor.is_empty() && monitor != "all";
        let mut setter = config.wallpaper_setter.as_str();
        if setter.is_empty() || setter == "auto" {
            let script = expand_user_path("~/.config/hypr/scripts/set-wallpaper.sh");
            let de = desktop_env();
            let is_hyprland = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
            let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some() || is_hyprland;
            let qs_running = is_quickshell_running() && is_quickshell_available();

            if script.exists() && !(is_video && is_specific) {
                setter = "set-wallpaper.sh";
            } else if qs_running {
                setter = "quickshell";
            } else if is_video {
                if command_exists("mpvpaper") {
                    setter = "mpvpaper";
                } else if is_quickshell_available() {
                    setter = "quickshell";
                } else if command_exists("xwinwrap") {
                    setter = "xwinwrap";
                } else {
                    return Err(
                        "No live wallpaper backend found (install Quickshell or mpvpaper)"
                            .to_string(),
                    );
                }
            } else if command_exists("awww") {
                setter = "awww";
            } else if command_exists("swww") {
                setter = "swww";
            } else if is_quickshell_available() {
                setter = "quickshell";
            } else if is_hyprland && command_exists("hyprpaper") {
                setter = "hyprpaper";
            } else if command_exists("waypaper") {
                setter = "waypaper";
            } else if is_wayland && command_exists("swaybg") {
                setter = "swaybg";
            } else if (de.contains("kde") || de.contains("plasma"))
                && command_exists("plasma-apply-wallpaperimage")
            {
                setter = "plasma-apply-wallpaperimage";
            } else if is_gnome_family(&de) && command_exists("gsettings") {
                setter = "gsettings";
            } else if de.contains("xfce") && command_exists("xfconf-query") {
                setter = "xfconf-query";
            } else if command_exists("swaybg") {
                setter = "swaybg";
            } else if command_exists("hyprpaper") {
                setter = "hyprpaper";
            } else if command_exists("plasma-apply-wallpaperimage") {
                setter = "plasma-apply-wallpaperimage";
            } else if command_exists("feh") {
                setter = "feh";
            } else if command_exists("nitrogen") {
                setter = "nitrogen";
            } else if command_exists("gsettings") {
                setter = "gsettings";
            } else {
                return Err("No wallpaper backend detected on system".to_string());
            }
        }

        let quoted = shell_quote(&abs_file.to_string_lossy());
        let mon_flag = if !monitor.is_empty() && monitor != "all" {
            format!(" -o {}", shell_quote(monitor))
        } else {
            String::new()
        };

        let result_msg = match setter {
            "set-wallpaper.sh" => {
                let script = expand_user_path("~/.config/hypr/scripts/set-wallpaper.sh");
                if !script.exists() {
                    return Err("set-wallpaper.sh not found".to_string());
                }
                let cmd = format!("{} {quoted}", shell_quote(&script.to_string_lossy()));
                let _ = run_shell(&cmd)?;
                "Wallpaper applied via set-wallpaper.sh".to_string()
            }
            "quickshell" | "qs" | "serpantinum" => apply_via_quickshell(&abs_file, monitor)?,
            "awww" => {
                if is_video {
                    if command_exists("mpvpaper") {
                        let target = if monitor.is_empty() || monitor == "all" {
                            "*"
                        } else {
                            monitor
                        };
                        let _ = run_shell("pkill -x mpvpaper 2>/dev/null || true; awww clear 000000ff 2>/dev/null || true");
                        spawn_daemon(&format!(
                            "mpvpaper -vs -o \"no-audio --loop\" {} {quoted}",
                            shell_quote(target)
                        ))?;
                        return Ok("Live wallpaper started via mpvpaper".to_string());
                    }
                    return Err("awww only supports images/GIFs; mpvpaper not found".to_string());
                }
                let _ = run_shell("pgrep -x awww-daemon >/dev/null || (awww-daemon & sleep 0.4)");
                let cmd = format!(
                    "awww img {quoted}{mon_flag} --transition-type grow --transition-duration 1.0"
                );
                let _ = run_shell(&cmd)?;
                "Wallpaper applied via awww".to_string()
            }
            "swww" => {
                let _ = run_shell("pgrep -x swww-daemon >/dev/null || (swww-daemon & sleep 0.4)");
                let cmd = format!(
                    "swww img {quoted}{mon_flag} --transition-type grow --transition-duration 1.0"
                );
                let _ = run_shell(&cmd)?;
                "Wallpaper applied via swww".to_string()
            }
            "mpvpaper" => {
                let target = if monitor.is_empty() || monitor == "all" {
                    "*"
                } else {
                    monitor
                };
                let _ = run_shell("pkill -x mpvpaper 2>/dev/null || true; awww clear 000000ff 2>/dev/null || true");
                spawn_daemon(&format!(
                    "mpvpaper -vs -o \"no-audio --loop\" {} {quoted}",
                    shell_quote(target)
                ))?;
                "Live wallpaper started via mpvpaper".to_string()
            }
            "waypaper" => {
                let _ = run_shell(&format!("waypaper --wallpaper {quoted}"))?;
                "Wallpaper applied via waypaper".to_string()
            }
            "hyprpaper" => {
                let abs = abs_file.to_string_lossy();
                let target = if monitor.is_empty() || monitor == "all" {
                    String::new()
                } else {
                    monitor.to_string()
                };
                let cmd = format!(
                    "hyprctl hyprpaper preload {} && hyprctl hyprpaper wallpaper {},{}",
                    shell_quote(&abs),
                    shell_quote(&target),
                    shell_quote(&abs)
                );
                let _ = run_shell(&cmd)?;
                "Wallpaper applied via hyprpaper".to_string()
            }
            "swaybg" => {
                let _ = run_shell("pkill -x swaybg 2>/dev/null || true");
                spawn_daemon(&format!("swaybg{mon_flag} -i {quoted} -m fill"))?;
                "Wallpaper applied via swaybg".to_string()
            }
            "plasma-apply-wallpaperimage" => {
                let _ = run_shell(&format!("plasma-apply-wallpaperimage {quoted}"))?;
                "Wallpaper applied via KDE Plasma".to_string()
            }
            "gsettings" => {
                let uri = shell_quote(&format!("file://{}", abs_file.to_string_lossy()));
                let _ = run_shell(&format!(
                    "gsettings set org.gnome.desktop.background picture-uri {uri}; gsettings set org.gnome.desktop.background picture-uri-dark {uri}"
                ))?;
                "Wallpaper applied via GNOME".to_string()
            }
            "xfconf-query" => {
                let _ = run_shell(&format!(
                    "for p in $(xfconf-query -c xfce4-desktop -l | grep last-image); do xfconf-query -c xfce4-desktop -p \"$p\" -s {quoted}; done"
                ))?;
                "Wallpaper applied via XFCE".to_string()
            }
            "feh" => {
                let _ = run_shell(&format!("feh --bg-fill {quoted}"))?;
                "Wallpaper applied via feh".to_string()
            }
            "nitrogen" => {
                let _ = run_shell(&format!("nitrogen --set-zoom-fill --save {quoted}"))?;
                "Wallpaper applied via nitrogen".to_string()
            }
            "xwinwrap" => {
                let _ = run_shell("pkill -x xwinwrap 2>/dev/null || true");
                spawn_daemon(&format!(
                    "xwinwrap -fs -fdt -ni -b -nf -un -o 1.0 -- mpv -wid WID --loop --no-audio {quoted}"
                ))?;
                "Live wallpaper started via xwinwrap".to_string()
            }
            other => return Err(format!("Unsupported wallpaper setter: {other}")),
        };

        trigger_matugen_refresh(&abs_file, is_video, setter);
        Ok(result_msg)
    }

    #[cfg(target_os = "windows")]
    {
        if !custom.is_empty() {
            let cmd = substitute_placeholder(custom, &abs_file, monitor);
            Command::new("cmd")
                .args(["/C", &cmd])
                .status()
                .map_err(|e| format!("Custom command failed: {e}"))?;
            return Ok("Applied with custom command".to_string());
        }
        if is_video {
            if let Some(lively) = find_lively_exe() {
                Command::new(lively)
                    .args(["setwp", "--file", &abs_file.to_string_lossy()])
                    .spawn()
                    .map_err(|e| format!("Lively launch failed: {e}"))?;
                return Ok("Live wallpaper applied via Lively".to_string());
            }
            return Err("Live wallpapers on Windows require Lively Wallpaper or a custom command".to_string());
        }
        set_windows_static_wallpaper(&abs_file)?;
        Ok("Wallpaper applied via Windows API".to_string())
    }
}

#[cfg(target_os = "windows")]
fn find_lively_exe() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("Programs/Lively Wallpaper/Livelycu.exe");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn set_windows_static_wallpaper(path: &Path) -> Result<(), String> {
    let ps = format!(
        "Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public class W {{ [DllImport(\"user32.dll\", CharSet=CharSet.Unicode)] public static extern int SystemParametersInfo(int uAction, int uParam, string lpvParam, int fuWinIni); }}'; [W]::SystemParametersInfo(20, 0, '{}', 3) | Out-Null",
        path.to_string_lossy().replace('\'', "''")
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("PowerShell failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_escapes_single_quotes() {
        assert_eq!(shell_quote("a'b"), "'a'\"'\"'b'");
    }

    #[test]
    fn is_video_path_detects_video_extensions() {
        assert!(is_video_path(Path::new("/tmp/wall.MP4")));
        assert!(is_video_path(Path::new("/tmp/wall.webm")));
        assert!(!is_video_path(Path::new("/tmp/wall.png")));
    }

    #[test]
    fn substitute_placeholder_replaces_file_and_monitor() {
        let cmd = substitute_placeholder(
            "swww img \"{file}\" -o {monitor}",
            Path::new("/tmp/my wall.jpg"),
            "DP-1",
        );
        assert_eq!(cmd, "swww img '/tmp/my wall.jpg' -o 'DP-1'");
    }

    #[test]
    fn parse_quickshell_entry_extracts_existing_file_from_ps_output() {
        let tmp = std::env::temp_dir().join("komorebi_test_shell.qml");
        std::fs::write(&tmp, "// test qml").unwrap();
        let sample_ps = format!(
            "qs ipc -p /nope.qml call wallpaper setWallpaper all x\nquickshell -n -p {}\n",
            tmp.display()
        );
        let parsed = parse_quickshell_entry_from_ps_output(&sample_ps);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(parsed.as_deref(), Some(tmp.to_string_lossy().as_ref()));
    }
}
