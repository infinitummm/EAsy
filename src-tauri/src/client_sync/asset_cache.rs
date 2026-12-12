//! On-demand asset & preview fetcher with SHA-1/size cache validation against the upstream manifest.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::sync::RwLock;

use super::catalog::{form_parent_skin_id, resolve_archive, CLASSIC_SKIN_OFFSET};
use super::config::{classic_dir, log_sync, skins_dir, state_dir};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/Alban1911/LeagueSkins/manifest/manifest.json";
const RAW_BASE: &str = "https://raw.githubusercontent.com/Alban1911/LeagueSkins";
const MANIFEST_TTL: Duration = Duration::from_secs(6 * 3600);

#[derive(Debug, Clone)]
struct ManifestEntry {
    path: String,
    sha1: String,
    size: u64,
}

#[derive(Debug, Default)]
struct CachedManifest {
    loaded: bool,
    loaded_at: Option<Instant>,
    commit: Option<String>,
    /// Lookup by lowercase filename -> manifest entries
    by_filename: HashMap<String, Vec<ManifestEntry>>,
}

static MANIFEST: OnceLock<Arc<RwLock<CachedManifest>>> = OnceLock::new();
static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

fn manifest_state() -> Arc<RwLock<CachedManifest>> {
    MANIFEST
        .get_or_init(|| Arc::new(RwLock::new(CachedManifest::default())))
        .clone()
}

fn http_client() -> &'static Client {
    HTTP_CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent("EAsy/2.2.2")
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(2)
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn parse_manifest_json(raw: &[u8]) -> Option<CachedManifest> {
    let v: Value = serde_json::from_slice(raw).ok()?;
    let commit = v.get("commit").and_then(|c| c.as_str()).map(|s| s.to_string());
    let files = v.get("files").and_then(|f| f.as_array())?;

    let mut by_filename: HashMap<String, Vec<ManifestEntry>> = HashMap::new();
    for entry in files {
        let Some(path) = entry.get(0).and_then(|p| p.as_str()) else {
            continue;
        };
        if !(path.starts_with("skins/") || path.starts_with("classic/")) {
            continue;
        }
        let sha1 = entry
            .get(1)
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let size = entry.get(2).and_then(|n| n.as_u64()).unwrap_or(0);
        if let Some(fname) = path.rsplit('/').next() {
            by_filename
                .entry(fname.to_ascii_lowercase())
                .or_default()
                .push(ManifestEntry {
                    path: path.to_string(),
                    sha1,
                    size,
                });
        }
    }
    Some(CachedManifest {
        loaded: true,
        loaded_at: Some(Instant::now()),
        commit,
        by_filename,
    })
}

/// Checks if a locally cached archive matches the manifest's size and SHA-1 digest.
pub fn file_matches_manifest(path: &Path, expected_sha1: &str, expected_size: u64) -> bool {
    if expected_size == 0 || expected_sha1.is_empty() {
        return path.is_file();
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() != expected_size {
        return false;
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let mut hasher = Sha1::new();
    hasher.update(&bytes);
    let actual_sha1 = hex::encode(hasher.finalize());
    actual_sha1.eq_ignore_ascii_case(expected_sha1)
}

/// Ensures `manifest.json` is loaded in memory (refreshes every 6h or on cold start).
pub async fn ensure_manifest_loaded() {
    let st = manifest_state();
    {
        let guard = st.read().await;
        if guard.loaded
            && guard
                .loaded_at
                .map(|t| t.elapsed() < MANIFEST_TTL)
                .unwrap_or(false)
        {
            return;
        }
    }

    let cache_file = state_dir().join("skins_manifest.json");
    let fetched = match http_client().get(MANIFEST_URL).send().await {
        Ok(resp) if resp.status().is_success() => resp.bytes().await.ok().map(|b| b.to_vec()),
        _ => None,
    };

    let bytes = if let Some(b) = fetched {
        if let Some(parent) = cache_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&cache_file, &b);
        Some(b)
    } else {
        fs::read(&cache_file).ok()
    };

    if let Some(raw) = bytes {
        if let Some(parsed) = parse_manifest_json(&raw) {
            let mut guard = st.write().await;
            *guard = parsed;
        }
    }
}

fn repo_path_to_local(repo_path: &str) -> Option<PathBuf> {
    if let Some(rel) = repo_path.strip_prefix("skins/") {
        if rel.contains("..") || rel.contains(':') {
            return None;
        }
        return Some(skins_dir().join(rel));
    }
    if let Some(rel) = repo_path.strip_prefix("classic/") {
        if rel.contains("..") || rel.contains(':') {
            return None;
        }
        return Some(classic_dir().join(rel));
    }
    None
}

async fn download_repo_file(
    repo_path: &str,
    commit: Option<&str>,
    dest: &Path,
    force_overwrite: bool,
) -> bool {
    if !force_overwrite && dest.is_file() {
        return true;
    }
    let mut urls = Vec::with_capacity(2);
    if let Some(c) = commit {
        urls.push(format!("{RAW_BASE}/{c}/{repo_path}"));
    }
    urls.push(format!("{RAW_BASE}/main/{repo_path}"));

    for url in urls {
        let Ok(resp) = http_client().get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        if bytes.len() < 32 {
            continue;
        }
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = dest.with_extension("dl.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            if dest.exists() {
                let _ = fs::remove_file(dest);
            }
            if fs::rename(&tmp, dest).is_ok() {
                return true;
            }
        }
        let _ = fs::remove_file(&tmp);
    }
    false
}

/// Resolves an archive locally (verifying SHA-1/size against manifest) or fetches it on demand.
pub async fn ensure_archive(
    champion_id: u32,
    skin_id: u32,
    is_classic: bool,
) -> Option<PathBuf> {
    ensure_manifest_loaded().await;

    let (manifest_loaded, commit, candidates) = {
        let st = manifest_state();
        let guard = st.read().await;
        let lookup_id = if is_classic {
            skin_id.checked_sub(CLASSIC_SKIN_OFFSET).unwrap_or(skin_id)
        } else {
            skin_id
        };
        let prefix = if is_classic {
            format!("classic/{champion_id}/")
        } else {
            format!("skins/{champion_id}/")
        };

        let mut list: Vec<ManifestEntry> = Vec::new();
        for ext in ["fantome", "zip"] {
            let fname = format!("{lookup_id}.{ext}");
            if let Some(entries) = guard.by_filename.get(&fname) {
                for entry in entries {
                    if entry.path.starts_with(&prefix) {
                        list.push(entry.clone());
                    }
                }
            }
        }
        if list.is_empty() {
            if let Some(parent) = form_parent_skin_id(lookup_id) {
                list.push(ManifestEntry {
                    path: format!("{prefix}{parent}/{lookup_id}/{lookup_id}.fantome"),
                    sha1: String::new(),
                    size: 0,
                });
                list.push(ManifestEntry {
                    path: format!("{prefix}{parent}/{lookup_id}/{lookup_id}.zip"),
                    sha1: String::new(),
                    size: 0,
                });
            } else {
                list.push(ManifestEntry {
                    path: format!("{prefix}{lookup_id}/{lookup_id}.fantome"),
                    sha1: String::new(),
                    size: 0,
                });
                list.push(ManifestEntry {
                    path: format!("{prefix}{lookup_id}/{lookup_id}.zip"),
                    sha1: String::new(),
                    size: 0,
                });
            }
        }
        (guard.loaded, guard.commit.clone(), list)
    };

    if !manifest_loaded {
        if let Some(local) = resolve_archive(champion_id, skin_id, is_classic) {
            return Some(local);
        }
    }

    for entry in candidates {
        let Some(dest) = repo_path_to_local(&entry.path) else {
            continue;
        };
        if dest.is_file() {
            if entry.sha1.is_empty() || entry.size == 0 || file_matches_manifest(&dest, &entry.sha1, entry.size) {
                return Some(dest);
            }
            log_sync(&format!(
                "Stale cached archive detected for {} (expected sha1={} size={}); re-downloading",
                dest.display(),
                entry.sha1,
                entry.size
            ));
            if download_repo_file(&entry.path, commit.as_deref(), &dest, true).await {
                return Some(dest);
            }
            // Keep existing file if remote re-download failed offline
            return Some(dest);
        }
        if download_repo_file(&entry.path, commit.as_deref(), &dest, false).await {
            return Some(dest);
        }
    }

    resolve_archive(champion_id, skin_id, is_classic)
}

/// Fetches a preview PNG on-demand if not cached yet.
pub async fn ensure_preview_png(
    champion_id: &str,
    skin_id: &str,
    chroma_id: &str,
) -> Option<PathBuf> {
    let repo_path = if chroma_id == skin_id {
        format!("skins/{champion_id}/{skin_id}/{skin_id}.png")
    } else {
        format!("skins/{champion_id}/{skin_id}/{chroma_id}/{chroma_id}.png")
    };
    let dest = repo_path_to_local(&repo_path)?;
    if dest.is_file() {
        return Some(dest);
    }
    let st = manifest_state();
    let commit = st.read().await.commit.clone();
    if download_repo_file(&repo_path, commit.as_deref(), &dest, false).await {
        return Some(dest);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_matches_manifest_sha1() {
        let tmp_dir = std::env::temp_dir().join(format!("easy_sha1_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let file = tmp_dir.join("sample.fantome");
        let content = b"easy-cache-sample-payload";
        fs::write(&file, content).unwrap();

        let mut h = Sha1::new();
        h.update(content);
        let expected = hex::encode(h.finalize());

        assert!(file_matches_manifest(&file, &expected, content.len() as u64));
        assert!(!file_matches_manifest(&file, &expected, (content.len() + 1) as u64));
        assert!(!file_matches_manifest(&file, "0000000000000000000000000000000000000000", content.len() as u64));

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
