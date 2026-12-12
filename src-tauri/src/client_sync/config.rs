//! Self-contained INI configuration and `%LOCALAPPDATA%\EAsy\engine` directory layout.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BRIDGE_FIRST_PORT: u16 = 50000;
pub const BRIDGE_PORT_COUNT: u16 = 100;
pub const INJECTION_THRESHOLD_DEFAULT_S: f64 = 0.50;
pub const INJECTION_THRESHOLD_MIN_S: f64 = 0.35;
pub const INJECTION_THRESHOLD_MAX_S: f64 = 2.00;

pub fn clamp_threshold(v: f64) -> f64 {
    if v.is_nan() {
        return INJECTION_THRESHOLD_DEFAULT_S;
    }
    v.clamp(INJECTION_THRESHOLD_MIN_S, INJECTION_THRESHOLD_MAX_S)
}

/// Self-contained data directory inside EAsy's own AppData folder.
pub fn user_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("EAsy").join("engine")
}

pub fn skins_dir() -> PathBuf {
    user_data_dir().join("skins")
}

pub fn classic_dir() -> PathBuf {
    user_data_dir().join("classic")
}

pub fn mods_dir() -> PathBuf {
    user_data_dir().join("mods")
}

pub fn state_dir() -> PathBuf {
    user_data_dir().join("state")
}

pub fn wadpatch_dir() -> PathBuf {
    user_data_dir().join("wadpatch")
}

pub fn runtime_dir() -> PathBuf {
    user_data_dir().join("runtime")
}

pub fn wad_donors_path() -> PathBuf {
    state_dir().join("wad_donors.json")
}

pub fn runtime_sha_path() -> PathBuf {
    state_dir().join("runtime_sha.txt")
}

pub fn config_file_path() -> PathBuf {
    user_data_dir().join("config.ini")
}

/// External INI configuration read by the injected client UX hook.
pub fn core_config_file_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Rose").join("config.ini")
}

pub fn sync_log_path() -> PathBuf {
    user_data_dir().join("sync_engine.log")
}

pub fn init_sync_log() {
    let path = sync_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 512 * 1024 {
            let _ = fs::write(&path, b"");
        }
    }
    log_sync("=== EAsy Client Sync Engine initialized ===");
}

pub fn log_sync(msg: &str) {
    let path = sync_log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

#[derive(Debug, Default, Clone)]
pub struct IniDoc {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl IniDoc {
    pub fn load(path: &Path) -> Self {
        let mut doc = Self::default();
        let Ok(bytes) = fs::read(path) else {
            return doc;
        };
        let raw = if bytes.starts_with(&[0xFF, 0xFE]) {
            let u16s: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u16s)
        } else {
            let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
            String::from_utf8_lossy(slice).into_owned()
        };
        let mut current = String::from("General");
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
                current = trimmed[1..trimmed.len() - 1].trim().to_string();
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                doc.sections
                    .entry(current.clone())
                    .or_default()
                    .insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        doc
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        let sec = self
            .sections
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(section))?
            .1;
        sec.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let sec_key = self
            .sections
            .keys()
            .find(|s| s.eq_ignore_ascii_case(section))
            .cloned()
            .unwrap_or_else(|| section.to_string());
        let map = self.sections.entry(sec_key).or_default();
        if let Some(existing_key) = map.keys().find(|k| k.eq_ignore_ascii_case(key)).cloned() {
            map.insert(existing_key, value.to_string());
        } else {
            map.insert(key.to_string(), value.to_string());
        }
    }

    fn format_ini(&self) -> String {
        let mut out = String::new();
        for (sec, kv) in &self.sections {
            out.push('[');
            out.push_str(sec);
            out.push_str("]\r\n");
            for (k, v) in kv {
                out.push_str(k);
                out.push_str(" = ");
                out.push_str(v);
                out.push_str("\r\n");
            }
            out.push_str("\r\n");
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let out = self.format_ini();
        fs::write(path, out.as_bytes()).map_err(|e| e.to_string())
    }

    /// Saves INI in Windows GetPrivateProfileString-compatible format (plain ASCII without BOM,
    /// or UTF-16 LE with BOM when non-ASCII characters are present), written atomically.
    pub fn save_windows_ini(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let out = self.format_ini();
        let bytes: Vec<u8> = if out.is_ascii() {
            out.into_bytes()
        } else {
            let mut buf = Vec::with_capacity(2 + out.len() * 2);
            buf.extend_from_slice(&[0xFF, 0xFE]);
            for u in out.encode_utf16() {
                buf.extend_from_slice(&u.to_le_bytes());
            }
            buf
        };
        let tmp = path.with_extension("ini.tmp");
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
        fs::write(path, &bytes).map_err(|e| e.to_string())
    }
}

pub fn get_injection_threshold() -> f64 {
    let doc = IniDoc::load(&config_file_path());
    doc.get("General", "injection_threshold")
        .and_then(|s| s.parse::<f64>().ok())
        .map(clamp_threshold)
        .unwrap_or(INJECTION_THRESHOLD_DEFAULT_S)
}

pub fn set_injection_threshold(v: f64) {
    let mut doc = IniDoc::load(&config_file_path());
    doc.set("General", "injection_threshold", &format!("{:.2}", clamp_threshold(v)));
    let _ = doc.save(&config_file_path());
}

pub fn get_league_path() -> Option<PathBuf> {
    let doc = IniDoc::load(&config_file_path());
    if let Some(p) = doc.get("General", "leaguePath").filter(|s| !s.trim().is_empty()) {
        let pb = PathBuf::from(p.trim());
        if pb.join("DATA").join("FINAL").is_dir() {
            return Some(pb);
        }
        if pb.join("Game").join("DATA").join("FINAL").is_dir() {
            return Some(pb.join("Game"));
        }
    }
    for drive in ["C:", "D:", "E:", "F:"] {
        let cand = PathBuf::from(format!(r"{drive}\Riot Games\League of Legends\Game"));
        if cand.join("DATA").join("FINAL").is_dir() {
            return Some(cand);
        }
    }
    None
}

pub fn set_league_path_config(path: &str) {
    let mut doc = IniDoc::load(&config_file_path());
    doc.set("General", "leaguePath", path.trim());
    let _ = doc.save(&config_file_path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_core_config_path_and_windows_ini_roundtrip() {
        let core_path = core_config_file_path();
        assert!(core_path.ends_with(Path::new("Rose").join("config.ini")));

        let tmp_dir = std::env::temp_dir().join(format!("easy_ini_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);

        let ascii_path = tmp_dir.join("ascii.ini");
        let mut doc = IniDoc::default();
        doc.set("General", "disabled", "0");
        doc.set("General", "loaderpath", r"C:\Users\Admin\AppData\Local\EAsy\engine\runtime");
        doc.save_windows_ini(&ascii_path).unwrap();
        let raw_ascii = fs::read(&ascii_path).unwrap();
        assert!(!raw_ascii.starts_with(&[0xEF, 0xBB, 0xBF]));
        let loaded_ascii = IniDoc::load(&ascii_path);
        assert_eq!(loaded_ascii.get("General", "disabled"), Some("0"));
        assert_eq!(
            loaded_ascii.get("General", "loaderpath"),
            Some(r"C:\Users\Admin\AppData\Local\EAsy\engine\runtime")
        );

        let uni_path = tmp_dir.join("unicode.ini");
        let mut udoc = IniDoc::default();
        udoc.set("General", "disabled", "0");
        udoc.set("General", "loaderpath", r"C:\Users\José\AppData\Local\EAsy\engine\runtime");
        udoc.save_windows_ini(&uni_path).unwrap();
        let raw_uni = fs::read(&uni_path).unwrap();
        assert!(raw_uni.starts_with(&[0xFF, 0xFE]));
        let loaded_uni = IniDoc::load(&uni_path);
        assert_eq!(
            loaded_uni.get("General", "loaderpath"),
            Some(r"C:\Users\José\AppData\Local\EAsy\engine\runtime")
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
