//! Ultra-lightweight League Client (LCU) reader & PATCH helper.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use reqwest::Client;
use serde_json::Value;

use super::config::get_league_path;

#[derive(Debug, Clone)]
pub struct LcuCredentials {
    pub port: u16,
    pub password: String,
    pub client_dir: PathBuf,
}

#[derive(Clone)]
pub struct LcuHookClient {
    http: Client,
    creds: Option<LcuCredentials>,
}

impl LcuHookClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(3))
            .pool_max_idle_per_host(2)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { http, creds: None }
    }

    pub fn client_dir(&self) -> Option<&Path> {
        self.creds.as_ref().map(|c| c.client_dir.as_path())
    }

    pub fn game_dir(&self) -> Option<PathBuf> {
        if let Some(c) = &self.creds {
            let g = c.client_dir.join("Game");
            if g.join("DATA").join("FINAL").is_dir() {
                return Some(g);
            }
        }
        get_league_path()
    }

    fn candidate_lockfiles() -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(g) = get_league_path() {
            if let Some(parent) = g.parent() {
                out.push(parent.join("lockfile"));
            }
            out.push(g.join("lockfile"));
        }
        for drive in ["C:", "D:", "E:", "F:"] {
            out.push(PathBuf::from(format!(r"{drive}\Riot Games\League of Legends\lockfile")));
        }
        out
    }

    pub fn refresh_lockfile(&mut self) -> bool {
        for lf in Self::candidate_lockfiles() {
            if let Ok(content) = fs::read_to_string(&lf) {
                let parts: Vec<&str> = content.trim().split(':').collect();
                if parts.len() >= 5 {
                    if let Ok(port) = parts[2].parse::<u16>() {
                        let password = parts[3].to_string();
                        let client_dir = lf.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
                        self.creds = Some(LcuCredentials {
                            port,
                            password,
                            client_dir,
                        });
                        return true;
                    }
                }
            }
        }
        self.creds = None;
        false
    }

    fn auth_header(&self) -> Option<(String, String)> {
        let c = self.creds.as_ref()?;
        let token = base64::engine::general_purpose::STANDARD.encode(format!("riot:{}", c.password));
        Some((format!("https://127.0.0.1:{}", c.port), format!("Basic {token}")))
    }

    pub async fn get_json(&self, endpoint: &str) -> Option<Value> {
        let (base, auth) = self.auth_header()?;
        let resp = self
            .http
            .get(format!("{base}{endpoint}"))
            .header("Authorization", auth)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<Value>().await.ok()
    }

    pub async fn get_phase(&self) -> Option<String> {
        self.get_json("/lol-gameflow/v1/gameflow-phase")
            .await
            .and_then(|v| v.as_str().map(|s| s.to_string()))
    }

    pub async fn get_map_id(&self) -> Option<u32> {
        let sess = self.get_json("/lol-gameflow/v1/session").await?;
        sess.pointer("/map/id")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
    }

    pub async fn get_champ_select_session(&self) -> Option<Value> {
        self.get_json("/lol-champ-select/v1/session").await
    }

    pub async fn get_owned_skin_ids(&self) -> HashSet<u32> {
        let mut owned = HashSet::new();
        if let Some(Value::Array(arr)) = self.get_json("/lol-champions/v1/owned-champions-minimal").await {
            for c in arr {
                if let Some(id) = c.get("id").and_then(|v| v.as_u64()) {
                    owned.insert((id as u32) * 1000);
                }
            }
        }
        if let Some(Value::Array(arr)) = self.get_json("/lol-champ-select/v1/skin-carousel-skins").await {
            for s in arr {
                let is_owned = s.pointer("/ownership/owned").and_then(|v| v.as_bool()).unwrap_or(false);
                if is_owned {
                    if let Some(id) = s.get("id").and_then(|v| v.as_u64()) {
                        owned.insert(id as u32);
                    }
                }
                if let Some(Value::Array(chromas)) = s.get("childSkins").or_else(|| s.get("chromas")) {
                    for ch in chromas {
                        let ch_owned = ch.pointer("/ownership/owned").and_then(|v| v.as_bool()).unwrap_or(false);
                        if ch_owned {
                            if let Some(id) = ch.get("id").and_then(|v| v.as_u64()) {
                                owned.insert(id as u32);
                            }
                        }
                    }
                }
            }
        }
        owned
    }

    pub async fn force_skin_selection(&self, skin_id: u32) -> bool {
        let Some((base, auth)) = self.auth_header() else {
            return false;
        };
        let body = serde_json::json!({ "selectedSkinId": skin_id });
        self.http
            .patch(format!("{base}/lol-champ-select/v1/session/my-selection"))
            .header("Authorization", auth)
            .json(&body)
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    pub async fn restart_ux_if_safe(&self) -> bool {
        let Some(phase) = self.get_phase().await else {
            return false;
        };
        if !matches!(phase.as_str(), "None" | "Lobby" | "EndOfGame") {
            return false;
        }
        let Some((base, auth)) = self.auth_header() else {
            return false;
        };
        self.http
            .post(format!("{base}/riotclient/kill-and-restart-ux"))
            .header("Authorization", auth)
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }
}
