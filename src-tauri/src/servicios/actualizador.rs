//! Auto-actualizador directo vía GitHub Releases (`infinitummm/EAsy`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const REPO_LATEST_URL: &str = "https://api.github.com/repos/infinitummm/EAsy/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/infinitummm/EAsy/releases/download/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoActualizacion {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: Option<String>,
}

pub fn parse_semver(v: &str) -> (u64, u64, u64) {
    let clean = v.trim().trim_start_matches(|c: char| c == 'v' || c == 'V');
    let core = clean.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn validate_download_url(url: &str, asset_name: &str) -> Result<String, String> {
    let u = url.trim();
    if !u.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("URL de descarga fuera del repositorio oficial".into());
    }
    let name = asset_name.trim();
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || !name.to_ascii_lowercase().ends_with(".exe")
    {
        return Err("Nombre de instalador inválido".into());
    }
    Ok(name.to_string())
}

pub async fn verificar_actualizacion(http: &reqwest::Client) -> Result<InfoActualizacion, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let resp = http
        .get(REPO_LATEST_URL)
        .header("User-Agent", format!("EAsy/{current}"))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API respondió con estado {}", resp.status()));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta JSON inválida de GitHub Releases: {e}"))?;

    let tag = body
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current);
    let latest_version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let release_url = body
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let release_notes = body
        .get("body")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut chosen: Option<(String, String)> = None;
    if let Some(assets) = body.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let low = name.to_ascii_lowercase();
            if low.ends_with("-setup.exe") && url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
                chosen = Some((url.to_string(), name.to_string()));
                break;
            }
        }
        if chosen.is_none() {
            for a in assets {
                let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let url = a
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if name.to_ascii_lowercase().ends_with(".exe")
                    && url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
                {
                    chosen = Some((url.to_string(), name.to_string()));
                    break;
                }
            }
        }
    }

    let available = is_newer_version(&current, &latest_version) && chosen.is_some();
    let (download_url, asset_name) = match chosen {
        Some((u, n)) => (Some(u), Some(n)),
        None => (None, None),
    };

    Ok(InfoActualizacion {
        available,
        current_version: current,
        latest_version,
        download_url,
        asset_name,
        release_notes,
        release_url,
    })
}

pub async fn descargar_e_instalar_actualizacion(
    http: &reqwest::Client,
    download_url: &str,
    asset_name: &str,
) -> Result<String, String> {
    let clean_name = validate_download_url(download_url, asset_name)?;
    let current = env!("CARGO_PKG_VERSION");
    let resp = http
        .get(download_url)
        .header("User-Agent", format!("EAsy/{current}"))
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|e| format!("Error descargando actualización: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Error HTTP descargando instalador: {}", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Error leyendo instalador descargado: {e}"))?;

    if bytes.len() < 100 * 1024 || &bytes[0..2] != b"MZ" {
        return Err("El archivo descargado no es un ejecutable de Windows válido".into());
    }

    let updates_dir: PathBuf = std::env::temp_dir().join("EAsy_updates");
    fs::create_dir_all(&updates_dir).map_err(|e| e.to_string())?;
    let dest = updates_dir.join(&clean_name);
    let tmp = updates_dir.join(format!("{clean_name}.tmp"));
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;

    Command::new(&dest)
        .spawn()
        .map_err(|e| format!("No se pudo abrir el instalador: {e}"))?;

    Ok(dest.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert_eq!(parse_semver("v2.2.2"), (2, 2, 2));
        assert_eq!(parse_semver("2.10.0-beta.1"), (2, 10, 0));
        assert!(is_newer_version("2.2.2", "2.2.3"));
        assert!(is_newer_version("2.2.2", "v2.3.0"));
        assert!(!is_newer_version("2.2.2", "v2.2.2"));
        assert!(!is_newer_version("2.2.2", "2.1.9"));
    }

    #[test]
    fn test_validate_download_url() {
        assert!(validate_download_url(
            "https://github.com/infinitummm/EAsy/releases/download/v2.2.3/EAsy_2.2.3_x64-setup.exe",
            "EAsy_2.2.3_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_download_url(
            "https://evil.example.com/EAsy_2.2.3_x64-setup.exe",
            "EAsy_2.2.3_x64-setup.exe"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/infinitummm/EAsy/releases/download/v2.2.3/EAsy.exe",
            "../EAsy.exe"
        )
        .is_err());
    }
}
