//! Silent client loader manager with runtime bootstrap, 24h auto-update,
//! and dynamic WAD donor slot synchronization.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use walkdir::WalkDir;
use zip::ZipArchive;

use super::config::{
    config_file_path, core_config_file_path, log_sync, runtime_dir, runtime_sha_path,
    user_data_dir, wad_donors_path, IniDoc,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const IFEO_KEY: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\LeagueClientUx.exe";

const DISABLED_LIGHTWEIGHT_PLUGINS: &[&str] = &["ROSE-PartyMode", "ROSE-Jade"];
const UPSTREAM_COMMIT_URL: &str = "https://api.github.com/repos/Alban1911/Rose/commits/main";
const UPSTREAM_ZIP_URL: &str = "https://github.com/Alban1911/Rose/archive/refs/heads/main.zip";
const RUNTIME_CHECK_INTERVAL_SECS: u64 = 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WadDonors {
    pub global_borrow_slots: Vec<String>,
    pub map11_donors: Vec<(String, String)>,
    pub map12_donors: Vec<(String, String)>,
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_client_ux_running() -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", "IMAGENAME eq LeagueClientUx.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            let txt = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            return txt.contains("leagueclientux.exe");
        }
    }
    false
}

pub fn parse_wad_donors_from_py(src: &str) -> Option<WadDonors> {
    let re_borrow = Regex::new(r#"(?s)GLOBAL_BORROW_SLOTS\s*=\s*\[(.*?)\]"#).ok()?;
    let re_str = Regex::new(r#""([^"]+)""#).ok()?;
    let borrow_block = re_borrow.captures(src)?.get(1)?.as_str();
    let global_borrow_slots: Vec<String> = re_str
        .captures_iter(borrow_block)
        .map(|c| c[1].to_string())
        .collect();
    if global_borrow_slots.is_empty() {
        return None;
    }

    let mut map11_donors = Vec::new();
    let mut map12_donors = Vec::new();
    if let Ok(re_map_block) = Regex::new(r"(?s)MAP_EVENTS_DONORS\s*=\s*\{(.*?)\n\}") {
        if let Some(m) = re_map_block.captures(src).and_then(|c| c.get(1)) {
            let map_body = m.as_str();
            let re_pair = Regex::new(r#"\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)"#).ok()?;
            if let Ok(re_11) = Regex::new(r"(?s)\b11\s*:\s*\[(.*?)\]") {
                if let Some(b11) = re_11.captures(map_body).and_then(|c| c.get(1)) {
                    for c in re_pair.captures_iter(b11.as_str()) {
                        map11_donors.push((c[1].to_string(), c[2].to_string()));
                    }
                }
            }
            if let Ok(re_12) = Regex::new(r"(?s)\b12\s*:\s*\[(.*?)\]") {
                if let Some(b12) = re_12.captures(map_body).and_then(|c| c.get(1)) {
                    for c in re_pair.captures_iter(b12.as_str()) {
                        map12_donors.push((c[1].to_string(), c[2].to_string()));
                    }
                }
            }
        }
    }

    Some(WadDonors {
        global_borrow_slots,
        map11_donors,
        map12_donors,
    })
}

fn copy_dir_preserving_datastore(src: &Path, dst: &Path) {
    let _ = fs::create_dir_all(dst);
    for entry in WalkDir::new(src).into_iter().filter_map(Result::ok) {
        let rel = match entry.path().strip_prefix(src) {
            Ok(r) if !r.as_os_str().is_empty() => r,
            _ => continue,
        };
        if rel.file_name().and_then(|s| s.to_str()) == Some("datastore") {
            let target = dst.join(rel);
            if target.exists() {
                continue;
            }
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            let _ = fs::create_dir_all(&target);
        } else {
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::copy(entry.path(), &target);
        }
    }
}

fn disable_unused_plugins(loader_dir: &Path) {
    let plugins_dir = loader_dir.join("plugins");
    for name in DISABLED_LIGHTWEIGHT_PLUGINS {
        let pdir = plugins_dir.join(name);
        let enabled = pdir.join("index.js");
        let disabled = pdir.join("index.js_");
        if enabled.is_file() {
            if disabled.exists() {
                let _ = fs::remove_file(&enabled);
            } else {
                let _ = fs::rename(&enabled, &disabled);
            }
        }
    }
}

fn write_loader_config(path: &Path, disabled: &str, loader_dir: &Path) -> Result<(), String> {
    let mut doc = IniDoc::load(path);
    doc.set("General", "disabled", disabled);
    doc.set("General", "loaderpath", &loader_dir.to_string_lossy());
    doc.save_windows_ini(path)
}

pub fn ensure_loader_config(loader_dir: &Path) {
    let cfg = config_file_path();
    let core_cfg = core_config_file_path();
    if let Err(e) = write_loader_config(&cfg, "0", loader_dir) {
        log_sync(&format!("Failed writing engine config {}: {e}", cfg.display()));
    }
    match write_loader_config(&core_cfg, "0", loader_dir) {
        Ok(()) => log_sync(&format!(
            "Wrote core config {} (loaderpath={})",
            core_cfg.display(),
            loader_dir.display()
        )),
        Err(e) => log_sync(&format!(
            "Failed writing core config {}: {e}",
            core_cfg.display()
        )),
    }
    std::env::set_var("ROSE_CONFIG_PATH", &core_cfg);
}

fn runtime_is_complete(loader_dir: &Path) -> bool {
    if !loader_dir.join("core.dll").is_file() || !loader_dir.join("assets").is_dir() {
        return false;
    }
    let Ok(entries) = fs::read_dir(loader_dir.join("plugins")) else {
        return false;
    };
    entries.flatten().any(|e| e.path().is_dir())
}

fn read_runtime_sha_stamp() -> (String, u64) {
    let Ok(raw) = fs::read_to_string(runtime_sha_path()) else {
        return (String::new(), 0);
    };
    let mut parts = raw.trim().splitn(2, '|');
    let sha = parts.next().unwrap_or("").trim().to_string();
    let ts = parts
        .next()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    (sha, ts)
}

fn write_runtime_sha_stamp(sha: &str, ts: u64) {
    let path = runtime_sha_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&path, format!("{sha}|{ts}"));
}

fn safe_rel_join(base: &Path, rel: &str) -> Option<PathBuf> {
    let cleaned = rel.trim().trim_start_matches('/').replace('\\', "/");
    if cleaned.is_empty() || cleaned.contains("..") || cleaned.contains(':') {
        return None;
    }
    let mut out = base.to_path_buf();
    for seg in cleaned.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        out.push(seg);
    }
    Some(out)
}

fn extract_runtime_zip(zip_bytes: &[u8], runtime: &Path) -> Result<bool, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("zip open failed: {e}"))?;
    let mut extracted_core = false;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let Some((_, rest)) = name.split_once('/') else {
            continue;
        };

        if rest == "Pengu Loader/core.dll" {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            if let Some(p) = runtime.join("core.dll").parent() {
                let _ = fs::create_dir_all(p);
            }
            let target = runtime.join("core.dll");
            let tmp = runtime.join("core.dll.tmp");
            if fs::write(&tmp, &buf).is_ok() {
                let _ = fs::remove_file(&target);
                if fs::rename(&tmp, &target).is_ok() {
                    extracted_core = true;
                } else {
                    let _ = fs::remove_file(&tmp);
                }
            }
        } else if let Some(rel) = rest.strip_prefix("Pengu Loader/plugins/") {
            if rel.starts_with("ROSE-PartyMode/") || rel.starts_with("ROSE-Jade/") {
                continue;
            }
            let Some(target) = safe_rel_join(&runtime.join("plugins"), rel) else {
                continue;
            };
            if target.file_name().and_then(|s| s.to_str()) == Some("datastore") && target.exists() {
                continue;
            }
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            let mut buf = Vec::new();
            if entry.read_to_end(&mut buf).is_ok() {
                let _ = fs::write(&target, &buf);
            }
        } else if let Some(rel) = rest.strip_prefix("assets/") {
            if rel.starts_with("diagnostics/") {
                continue;
            }
            let Some(target) = safe_rel_join(&runtime.join("assets"), rel) else {
                continue;
            };
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            let mut buf = Vec::new();
            if entry.read_to_end(&mut buf).is_ok() {
                let _ = fs::write(&target, &buf);
            }
        } else if rest == "injection/wadalign/build.py" {
            let mut src = String::new();
            if entry.read_to_string(&mut src).is_ok() {
                if let Some(donors) = parse_wad_donors_from_py(&src) {
                    let dpath = wad_donors_path();
                    if let Some(p) = dpath.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    if let Ok(json_bytes) = serde_json::to_vec_pretty(&donors) {
                        let _ = fs::write(&dpath, json_bytes);
                        log_sync(&format!(
                            "Synced dynamic WAD donors ({} global, {} map11, {} map12)",
                            donors.global_borrow_slots.len(),
                            donors.map11_donors.len(),
                            donors.map12_donors.len()
                        ));
                    }
                }
            }
        }
    }

    Ok(extracted_core)
}

pub fn sync_bundled_runtime(resource_dir: Option<&Path>) -> PathBuf {
    let runtime = runtime_dir();
    if let Some(res) = resource_dir {
        let candidates = [
            res.join("resources").join("runtime"),
            res.join("resources").join("pengu"),
            res.join("pengu"),
        ];
        if let Some(bundled) = candidates
            .into_iter()
            .find(|p| p.join("core.dll").is_file() || p.join("Pengu Loader.exe").is_file())
        {
            copy_dir_preserving_datastore(&bundled, &runtime);
        }
    }
    if !runtime_is_complete(&runtime) {
        let legacy = user_data_dir().join("pengu");
        if legacy.join("core.dll").is_file() {
            copy_dir_preserving_datastore(&legacy, &runtime);
        }
    }
    disable_unused_plugins(&runtime);
    ensure_loader_config(&runtime);
    runtime
}

/// Ensures runtime binaries, JS plugins, UI assets, and WAD donor slots are present
/// and refreshes them silently every 24h when the upstream commit changes and LoL is closed.
pub async fn ensure_runtime_ready(resource_dir: Option<PathBuf>) -> PathBuf {
    let runtime = tokio::task::spawn_blocking(move || sync_bundled_runtime(resource_dir.as_deref()))
        .await
        .unwrap_or_else(|_| runtime_dir());

    let complete = runtime_is_complete(&runtime);
    let (saved_sha, last_checked) = read_runtime_sha_stamp();
    let now = unix_secs();
    let due_for_check = now.saturating_sub(last_checked) >= RUNTIME_CHECK_INTERVAL_SECS;

    if complete && !due_for_check {
        return runtime;
    }

    let ux_running = is_client_ux_running();
    if complete && ux_running {
        log_sync("Runtime update check deferred because LeagueClientUx.exe is running");
        return runtime;
    }

    let Ok(http) = Client::builder()
        .user_agent("EAsy/2.2.2")
        .timeout(Duration::from_secs(12))
        .build()
    else {
        return runtime;
    };

    let remote_sha = match http.get(UPSTREAM_COMMIT_URL).send().await {
        Ok(resp) if resp.status().is_success() => resp
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v.get("sha").and_then(|s| s.as_str()).map(|s| s.to_string())),
        _ => None,
    };

    let needs_download = !complete
        || match remote_sha.as_deref() {
            Some(r) => r != saved_sha && !is_client_ux_running(),
            None => false,
        };

    if !needs_download {
        if let Some(ref r) = remote_sha {
            write_runtime_sha_stamp(r, now);
            log_sync(&format!("Runtime is up-to-date (sha={})", &r[..8.min(r.len())]));
        }
        return runtime;
    }

    log_sync(&format!(
        "Downloading runtime bundle (complete={complete}, remote_sha={:?})...",
        remote_sha
    ));
    if let Ok(resp) = http
        .get(UPSTREAM_ZIP_URL)
        .timeout(Duration::from_secs(60))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(bytes) = resp.bytes().await {
                let bytes_vec = bytes.to_vec();
                let rt_clone = runtime.clone();
                let extracted = tokio::task::spawn_blocking(move || {
                    let res = extract_runtime_zip(&bytes_vec, &rt_clone);
                    disable_unused_plugins(&rt_clone);
                    ensure_loader_config(&rt_clone);
                    res
                })
                .await;
                match extracted {
                    Ok(Ok(true)) => {
                        let sha_to_save = remote_sha.unwrap_or_else(|| "downloaded".to_string());
                        write_runtime_sha_stamp(&sha_to_save, now);
                        log_sync("Runtime bundle extracted and updated successfully");
                    }
                    Ok(Ok(false)) => log_sync("Runtime zip extracted without core.dll"),
                    Ok(Err(e)) => log_sync(&format!("Runtime zip extraction failed: {e}")),
                    Err(e) => log_sync(&format!("Runtime extraction task failed: {e}")),
                }
            }
        }
    }

    runtime
}

fn run_hidden(program: &str, args: &[&str], cwd: Option<&Path>) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("ROSE_CONFIG_PATH", core_config_file_path());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

fn activate_ifeo_native(loader_dir: &Path) -> bool {
    let core_dll = loader_dir.join("core.dll");
    if !core_dll.is_file() {
        log_sync(&format!("IFEO activation skipped: core.dll missing at {}", core_dll.display()));
        return false;
    }
    let debugger_val = format!("rundll32 \"{}\", #6000", core_dll.to_string_lossy());
    let ok = run_hidden(
        "reg",
        &[
            "add",
            IFEO_KEY,
            "/v",
            "Debugger",
            "/t",
            "REG_SZ",
            "/d",
            &debugger_val,
            "/f",
            "/reg:64",
        ],
        None,
    );
    log_sync(&format!("IFEO native activation ok={ok}"));
    ok
}

fn deactivate_ifeo_native() {
    let _ = run_hidden(
        "reg",
        &["delete", IFEO_KEY, "/v", "Debugger", "/f", "/reg:64"],
        None,
    );
}

pub fn activate_silent(loader_dir: &Path, league_client_dir: Option<&Path>) -> bool {
    ensure_loader_config(loader_dir);
    let _ = league_client_dir;
    activate_ifeo_native(loader_dir)
}

pub fn deactivate_silent(loader_dir: &Path) {
    let _ = write_loader_config(&core_config_file_path(), "1", loader_dir);
    let _ = write_loader_config(&config_file_path(), "1", loader_dir);
    deactivate_ifeo_native();
    log_sync("Deactivated client loader hook and set disabled=1");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_wad_donors_from_py() {
        let sample = r#"
GLOBAL_BORROW_SLOTS = [
    "ASSETS/UX/TFT/A.tex",
    "ASSETS/Loot/B.tex",
]

MAP_EVENTS_DONORS = {
    11: [ # Summoner's Rift
        ("Maps/Shipping/Map11.wad.client", "assets/sounds/a.bnk"),
    ],
    12: [ # ARAM
        ("Maps/Shipping/Map12.wad.client", "assets/sounds/b.bnk"),
        ("Maps/Shipping/Map12.wad.client", "assets/sounds/c.bnk"),
    ],
}
"#;
        let parsed = parse_wad_donors_from_py(sample).expect("should parse donors");
        assert_eq!(parsed.global_borrow_slots.len(), 2);
        assert_eq!(parsed.map11_donors.len(), 1);
        assert_eq!(parsed.map12_donors.len(), 2);
    }
}
