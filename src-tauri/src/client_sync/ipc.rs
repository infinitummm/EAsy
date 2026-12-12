//! Single-port Loopback HTTP + WebSocket IPC bridge (127.0.0.1:50000..50099) for client plugins.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use strsim::jaro_winkler;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::Message;

use super::catalog::{
    is_default_skin, list_category_mods, resolve_preview_png, resolve_safe_mod_path, MOD_CATEGORIES,
};
use super::config::{
    get_injection_threshold, get_league_path, log_sync, runtime_dir, set_injection_threshold,
    set_league_path_config, state_dir, BRIDGE_FIRST_PORT, BRIDGE_PORT_COUNT,
};

pub fn normalize_skin_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Debug, Default)]
pub struct SharedSyncState {
    pub phase: String,
    pub current_map_id: Option<u32>,
    pub locked_champ_id: Option<u32>,
    pub hovered_skin_name: Option<String>,
    pub hovered_skin_id: Option<u32>,
    pub selected_chroma_id: Option<u32>,
    pub selected_chroma_color: Option<String>,
    pub selected_chroma_colors: Option<Vec<String>>,
    pub selected_custom_skin_mod: Option<String>,
    pub selected_map_mod: Option<String>,
    pub selected_font_mod: Option<String>,
    pub selected_announcer_mod: Option<String>,
    pub selected_other_mods: Vec<String>,
    pub skin_name_to_id: HashMap<String, (u32, String)>,
    pub skin_has_chromas: HashMap<u32, bool>,
    pub chroma_to_base: HashMap<u32, u32>,
    pub owned_skin_ids: HashSet<u32>,
    pub plugin_connected: bool,
    pub stop_requested: bool,
    pub patch_applied: bool,
}

impl SharedSyncState {
    pub fn lookup_skin(&self, raw_name: &str) -> Option<(u32, String)> {
        let norm = normalize_skin_name(raw_name);
        if norm.is_empty() {
            return None;
        }
        if let Some(hit) = self.skin_name_to_id.get(&norm) {
            return Some(hit.clone());
        }
        let mut best: Option<(f64, u32, &str)> = None;
        for (k, (id, canon)) in &self.skin_name_to_id {
            let score = jaro_winkler(&norm, k);
            if score >= 0.85 {
                if best.map(|(b, _, _)| score > b).unwrap_or(true) {
                    best = Some((score, *id, canon.as_str()));
                }
            }
        }
        best.map(|(_, id, canon)| (id, canon.to_string()))
    }

    pub fn skin_has_chromas_by_id(&self, skin_id: u32) -> bool {
        *self.skin_has_chromas.get(&skin_id).unwrap_or(&false)
            || matches!(skin_id, 99007 | 145070 | 103085)
    }

    pub fn effective_skin_id(&self) -> Option<u32> {
        if let Some(ch) = self.selected_chroma_id {
            if ch > 0 {
                return Some(ch);
            }
        }
        if let Some(id) = self.hovered_skin_id {
            return Some(id);
        }
        if let Some(ref name) = self.hovered_skin_name {
            return self.lookup_skin(name).map(|(id, _)| id);
        }
        None
    }

    pub fn selected_extra_mod_paths(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for id in [
            self.selected_custom_skin_mod.as_deref(),
            self.selected_map_mod.as_deref(),
            self.selected_font_mod.as_deref(),
            self.selected_announcer_mod.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(p) = resolve_safe_mod_path(id) {
                out.push(p);
            }
        }
        for id in &self.selected_other_mods {
            if let Some(p) = resolve_safe_mod_path(id) {
                out.push(p);
            }
        }
        out
    }
}

pub struct SyncBridge {
    pub port: u16,
    pub tx: broadcast::Sender<String>,
}

fn is_loopback_value(val: &str) -> bool {
    let low = val.trim().to_ascii_lowercase();
    low.starts_with("127.0.0.1")
        || low.starts_with("localhost")
        || low.starts_with("[::1]")
        || low.starts_with("http://127.0.0.1")
        || low.starts_with("https://127.0.0.1")
        || low.starts_with("http://localhost")
        || low.starts_with("https://localhost")
        || low == "null"
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff2" => "font/woff2",
        "ogg" => "audio/ogg",
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn decode_percent_spaces(s: &str) -> String {
    s.replace("%20", " ")
}

fn resolve_safe_subpath(root: &Path, rel: &str) -> Option<PathBuf> {
    let decoded = decode_percent_spaces(rel).replace('\\', "/");
    let cleaned = decoded.trim().trim_start_matches('/');
    if cleaned.is_empty() || cleaned.contains("..") || cleaned.contains(':') {
        return None;
    }
    let mut full = root.to_path_buf();
    for seg in cleaned.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        full.push(seg);
    }
    if full.is_file() {
        Some(full)
    } else {
        None
    }
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    origin: Option<&str>,
    cache_control: bool,
    body: &[u8],
) {
    let allow_origin = origin.filter(|o| is_loopback_value(o)).unwrap_or("https://127.0.0.1");
    let cache_hdr = if cache_control {
        "Cache-Control: public, max-age=3600\r\n"
    } else {
        ""
    };
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: {allow_origin}\r\n\
         Access-Control-Allow-Methods: GET, OPTIONS\r\n\
         Access-Control-Allow-Headers: *\r\n\
         {cache_hdr}\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

async fn handle_http_connection(mut stream: TcpStream, port: u16) {
    let mut buf = vec![0u8; 4096];
    let Ok(n) = stream.read(&mut buf).await else { return };
    if n == 0 {
        return;
    }
    let req_text = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req_text.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let raw_path = parts.next().unwrap_or("/");
    let path_clean = raw_path.split('?').next().unwrap_or("/");

    let mut host = None;
    let mut origin = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("host") {
                host = Some(v.trim());
            } else if k.eq_ignore_ascii_case("origin") {
                origin = Some(v.trim());
            }
        }
    }

    if let Some(h) = host {
        if !is_loopback_value(h) {
            write_http_response(&mut stream, "403 Forbidden", "text/plain", origin, false, b"Forbidden").await;
            return;
        }
    }
    if let Some(o) = origin {
        if !is_loopback_value(o) {
            write_http_response(&mut stream, "403 Forbidden", "text/plain", None, false, b"Forbidden").await;
            return;
        }
    }
    if method.eq_ignore_ascii_case("OPTIONS") {
        write_http_response(&mut stream, "204 No Content", "text/plain", origin, false, b"").await;
        return;
    }

    if path_clean == "/bridge-port" || path_clean == "/port" {
        let body = port.to_string();
        write_http_response(&mut stream, "200 OK", "text/plain", origin, false, body.as_bytes()).await;
        return;
    }

    if path_clean == "/i18n" {
        let payload = json!({
            "language": "auto",
            "locale": "es_MX",
            "strings": {}
        })
        .to_string();
        write_http_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            origin,
            false,
            payload.as_bytes(),
        )
        .await;
        return;
    }

    if let Some(rest) = path_clean.strip_prefix("/preview/") {
        let segs: Vec<&str> = rest.split('/').collect();
        if segs.len() >= 3 {
            let local_opt = resolve_preview_png(segs[0], segs[1], segs[2]);
            let resolved = match local_opt {
                Some(p) => Some(p),
                None => super::asset_cache::ensure_preview_png(segs[0], segs[1], segs[2]).await,
            };
            if let Some(p) = resolved {
                if let Ok(bytes) = fs::read(&p) {
                    write_http_response(&mut stream, "200 OK", "image/png", origin, true, &bytes).await;
                    return;
                }
            }
        }
    }

    if let Some(rest) = path_clean.strip_prefix("/asset/") {
        let assets_root = runtime_dir().join("assets");
        if let Some(p) = resolve_safe_subpath(&assets_root, rest) {
            if let Ok(bytes) = fs::read(&p) {
                write_http_response(&mut stream, "200 OK", content_type_for(&p), origin, true, &bytes).await;
                return;
            }
        }
    }

    if let Some(rest) = path_clean.strip_prefix("/plugin/") {
        let plugins_root = runtime_dir().join("plugins");
        if let Some(p) = resolve_safe_subpath(&plugins_root, rest) {
            if let Ok(bytes) = fs::read(&p) {
                write_http_response(&mut stream, "200 OK", content_type_for(&p), origin, true, &bytes).await;
                return;
            }
        }
    }

    if let Some(rest) = path_clean.strip_prefix("/mod-asset/") {
        let decoded = decode_percent_spaces(rest);
        if let Some(p) = resolve_safe_mod_path(&decoded) {
            if let Ok(bytes) = fs::read(&p) {
                write_http_response(&mut stream, "200 OK", content_type_for(&p), origin, true, &bytes).await;
                return;
            }
        }
    }

    write_http_response(&mut stream, "404 Not Found", "text/plain", origin, false, b"Not Found").await;
}

fn json_id_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
        }
        _ => None,
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn handle_ws_message(
    raw: &str,
    port: u16,
    state: &Arc<Mutex<SharedSyncState>>,
    tx: &broadcast::Sender<String>,
) {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    let msg_type = map.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match msg_type {
        "rose-plugin-ready" => {
            let plugin = map.get("plugin").and_then(|v| v.as_str()).unwrap_or("unknown");
            log_sync(&format!("WS plugin ready: {plugin}"));
            let mut replay = Vec::new();
            if let Ok(mut st) = state.lock() {
                st.plugin_connected = true;
                if !st.phase.is_empty() {
                    replay.push(json!({ "type": "phase-change", "phase": st.phase }).to_string());
                }
                if let Some(cid) = st.locked_champ_id {
                    replay.push(json!({ "type": "champion-locked", "championId": cid }).to_string());
                }
                if let Some(sid) = st.hovered_skin_id {
                    let sname = st
                        .hovered_skin_name
                        .clone()
                        .unwrap_or_else(|| sid.to_string());
                    replay.push(
                        json!({
                            "type": "skin-state",
                            "skinName": sname,
                            "skinId": sid,
                            "championId": st.locked_champ_id,
                            "hasChromas": st.skin_has_chromas_by_id(sid),
                        })
                        .to_string(),
                    );
                }
            }
            for msg in replay {
                let _ = tx.send(msg);
            }
        }
        "chroma-log" | "plugin-log" => {}
        "request-local-preview" => {
            let champ = json_id_str(map.get("championId"));
            let skin = json_id_str(map.get("skinId"));
            let chroma = json_id_str(map.get("chromaId"));
            if let (Some(c), Some(s), Some(ch)) = (champ, skin, chroma) {
                let url = format!("http://127.0.0.1:{port}/preview/{c}/{s}/{ch}");
                let _ = tx.send(
                    json!({
                        "type": "local-preview-url",
                        "championId": map.get("championId").cloned().unwrap_or(Value::Null),
                        "skinId": map.get("skinId").cloned().unwrap_or(Value::Null),
                        "chromaId": map.get("chromaId").cloned().unwrap_or(Value::Null),
                        "url": url,
                    })
                    .to_string(),
                );
            }
        }
        "request-local-asset" => {
            if let Some(asset_path) = map.get("assetPath").and_then(|v| v.as_str()) {
                let rel = asset_path.trim().trim_start_matches('/').replace('\\', "/");
                if !rel.is_empty() && !rel.contains("..") {
                    let url = format!("http://127.0.0.1:{port}/asset/{rel}");
                    let _ = tx.send(
                        json!({
                            "type": "local-asset-url",
                            "assetPath": asset_path,
                            "chromaId": map.get("chromaId").cloned().unwrap_or(Value::Null),
                            "url": url,
                        })
                        .to_string(),
                    );
                }
            }
        }
        "request-skin-mods" => {
            let mods = list_category_mods("skins");
            let _ = tx.send(
                json!({
                    "type": "skin-mods-response",
                    "championId": map.get("championId").cloned().unwrap_or(Value::Null),
                    "mods": mods,
                })
                .to_string(),
            );
        }
        "chroma-selection" => {
            let cid = map
                .get("chromaId")
                .or_else(|| map.get("skinId"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let base_sid = map
                .get("baseSkinId")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let primary_color = map
                .get("primaryColor")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let colors = map.get("colors").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
            });

            let mut prefetch = None;
            let mut broadcast_payload = None;
            if let Ok(mut st) = state.lock() {
                st.selected_chroma_id = cid.filter(|&v| v != 0);
                if st.selected_chroma_id.is_some() {
                    st.selected_chroma_color = primary_color.clone();
                    st.selected_chroma_colors = colors.clone();
                    if let Some(bs) = base_sid {
                        st.hovered_skin_id = Some(bs);
                    } else if st.hovered_skin_id.is_none() {
                        st.hovered_skin_id = st.selected_chroma_id;
                    }
                    if let (Some(champ), Some(c)) = (st.locked_champ_id, st.selected_chroma_id) {
                        if !st.owned_skin_ids.contains(&c) && !is_default_skin(c) {
                            prefetch = Some((champ, c));
                        }
                    }
                } else {
                    st.selected_chroma_color = None;
                    st.selected_chroma_colors = None;
                }
                let current_skin_id = st.hovered_skin_id.or(base_sid);
                broadcast_payload = Some(
                    json!({
                        "type": "chroma-state",
                        "selectedChromaId": st.selected_chroma_id,
                        "chromaColor": st.selected_chroma_color,
                        "chromaColors": st.selected_chroma_colors,
                        "currentSkinId": current_skin_id,
                        "timestamp": now_millis(),
                    })
                    .to_string(),
                );
                log_sync(&format!(
                    "Chroma selected: chroma_id={:?} base_skin_id={:?} champ={:?}",
                    st.selected_chroma_id, current_skin_id, st.locked_champ_id
                ));
            }
            if let Some(payload) = broadcast_payload {
                let _ = tx.send(payload);
            }
            if let Some((champ, sid)) = prefetch {
                tokio::spawn(async move {
                    let ok = super::asset_cache::ensure_archive(champ, sid, false)
                        .await
                        .is_some();
                    log_sync(&format!("Prefetch chroma archive champ={champ} skin={sid} ok={ok}"));
                });
            }
        }
        "settings-request" => {
            let threshold = get_injection_threshold();
            let game_path = get_league_path()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let resp = json!({
                "type": "settings-data",
                "threshold": threshold,
                "autostart": false,
                "hideEmptyCategories": false,
                "gamePath": game_path,
                "gamePathValid": !game_path.is_empty(),
                "hasErrors": false,
                "errorsCount": 0,
                "version": "EAsy-Sync"
            });
            let _ = tx.send(resp.to_string());
        }
        "settings-save" => {
            if let Some(t) = map.get("threshold").and_then(|v| v.as_f64()) {
                set_injection_threshold(t);
            }
            if let Some(gp) = map.get("gamePath").and_then(|v| v.as_str()) {
                if !gp.trim().is_empty() {
                    set_league_path_config(gp);
                }
            }
            let _ = tx.send(json!({ "type": "settings-saved", "success": true }).to_string());
        }
        "stop-injection" => {
            if let Ok(mut st) = state.lock() {
                st.stop_requested = true;
            }
            let _ = tx.send(json!({ "type": "injection-stopped", "success": true }).to_string());
        }
        "request-maps" => {
            let maps = list_category_mods("maps");
            let resp = json!({ "type": "maps-response", "maps": maps, "gameMaps": [], "selected": {} });
            let _ = tx.send(resp.to_string());
        }
        "request-fonts" => {
            let fonts = list_category_mods("fonts");
            let _ = tx.send(json!({ "type": "fonts-response", "fonts": fonts }).to_string());
        }
        "request-announcers" => {
            let announcers = list_category_mods("announcers");
            let _ = tx.send(json!({ "type": "announcers-response", "announcers": announcers }).to_string());
        }
        "request-category-mods" | "request-others" => {
            let cat = map.get("category").and_then(|v| v.as_str()).unwrap_or("others");
            if MOD_CATEGORIES.contains(&cat) {
                let mods = list_category_mods(cat);
                let _ = tx.send(
                    json!({ "type": "category-mods-response", "category": cat, "mods": mods }).to_string(),
                );
            }
        }
        "select-map" => {
            let id = map.get("mapId").and_then(|v| v.as_str()).map(|s| s.to_string());
            if let Ok(mut st) = state.lock() {
                st.selected_map_mod = id;
            }
        }
        "select-font" => {
            let id = map.get("fontId").and_then(|v| v.as_str()).map(|s| s.to_string());
            if let Ok(mut st) = state.lock() {
                st.selected_font_mod = id;
            }
        }
        "select-announcer" => {
            let id = map.get("announcerId").and_then(|v| v.as_str()).map(|s| s.to_string());
            if let Ok(mut st) = state.lock() {
                st.selected_announcer_mod = id;
            }
        }
        "select-skin-mod" => {
            let mod_id = map.get("modId").and_then(|v| v.as_str()).map(|s| s.to_string());
            if let Ok(mut st) = state.lock() {
                st.selected_custom_skin_mod = mod_id.clone();
            }
            let _ = tx.send(
                json!({
                    "type": "custom-mod-selection-result",
                    "success": true,
                    "operation": if mod_id.is_some() { "select" } else { "deselect" },
                    "requestId": map.get("requestId"),
                    "modId": mod_id
                })
                .to_string(),
            );
        }
        "dismiss-custom-mod" => {
            if let Ok(mut st) = state.lock() {
                st.selected_custom_skin_mod = None;
            }
        }
        "select-other" => {
            let action = map.get("action").and_then(|v| v.as_str()).unwrap_or("select");
            let id = map.get("otherId").and_then(|v| v.as_str()).map(|s| s.to_string());
            if let Ok(mut st) = state.lock() {
                if action == "deselect" || id.is_none() {
                    if let Some(target) = id {
                        st.selected_other_mods.retain(|x| !x.eq_ignore_ascii_case(&target));
                    } else {
                        st.selected_other_mods.clear();
                    }
                } else if let Some(target) = id {
                    if !st.selected_other_mods.iter().any(|x| x.eq_ignore_ascii_case(&target)) {
                        st.selected_other_mods.push(target);
                    }
                }
            }
        }
        "party-get-state" | "party-enable" | "party-disable" => {
            let _ = tx.send(
                json!({
                    "type": "party-state",
                    "enabled": false,
                    "my_token": null,
                    "peers": []
                })
                .to_string(),
            );
        }
        _ => {
            if let Some(skin_name) = map.get("skin").and_then(|v| v.as_str()) {
                let trimmed = skin_name.trim();
                if !trimmed.is_empty() {
                    let mut prefetch = None;
                    let mut skin_state_msg = None;
                    if let Ok(mut st) = state.lock() {
                        st.hovered_skin_name = Some(trimmed.to_string());
                        if let Some((id, matched_name)) = st.lookup_skin(trimmed) {
                            let keep_chroma = st.selected_chroma_id.map_or(false, |ch| {
                                ch == id
                                    || st.chroma_to_base.get(&ch) == Some(&id)
                                    || (ch > id && ch < id + 100)
                            });
                            if !keep_chroma {
                                st.selected_chroma_id = None;
                                st.selected_chroma_color = None;
                                st.selected_chroma_colors = None;
                            }
                            st.hovered_skin_id = Some(id);
                            let has_chromas = st.skin_has_chromas_by_id(id);
                            skin_state_msg = Some(
                                json!({
                                    "type": "skin-state",
                                    "skinName": matched_name,
                                    "skinId": id,
                                    "championId": st.locked_champ_id,
                                    "hasChromas": has_chromas,
                                })
                                .to_string(),
                            );
                            let eff_id = st.effective_skin_id().unwrap_or(id);
                            if let Some(champ) = st.locked_champ_id {
                                if !st.owned_skin_ids.contains(&eff_id) && !is_default_skin(eff_id) {
                                    prefetch = Some((champ, eff_id));
                                }
                            }
                            log_sync(&format!(
                                "Hovered skin '{trimmed}' -> id={id} ('{matched_name}') hasChromas={has_chromas} eff={eff_id}"
                            ));
                        } else {
                            log_sync(&format!(
                                "Hovered skin '{trimmed}' (carousel map size={})",
                                st.skin_name_to_id.len()
                            ));
                        }
                    }
                    if let Some(msg) = skin_state_msg {
                        let _ = tx.send(msg);
                    }
                    if let Some((champ, sid)) = prefetch {
                        tokio::spawn(async move {
                            let ok = super::asset_cache::ensure_archive(champ, sid, false)
                                .await
                                .is_some();
                            log_sync(&format!("Prefetch skin archive champ={champ} skin={sid} ok={ok}"));
                        });
                    }
                }
            }
        }
    }
}

async fn handle_ws_connection(
    stream: TcpStream,
    port: u16,
    state: Arc<Mutex<SharedSyncState>>,
    tx: broadcast::Sender<String>,
) {
    let callback = |req: &Request, response: Response| -> Result<Response, ErrorResponse> {
        if let Some(origin) = req.headers().get("Origin").and_then(|v| v.to_str().ok()) {
            if !is_loopback_value(origin) {
                return Err(Response::builder().status(403).body(Some("Forbidden".into())).unwrap());
            }
        }
        Ok(response)
    };

    let Ok(ws_stream) = tokio_tungstenite::accept_hdr_async(stream, callback).await else {
        return;
    };
    let (mut writer, mut reader) = ws_stream.split();
    let mut rx = tx.subscribe();

    let mut init_msgs = Vec::new();
    if let Ok(mut st) = state.lock() {
        st.plugin_connected = true;
        if !st.phase.is_empty() {
            init_msgs.push(json!({ "type": "phase-change", "phase": st.phase }).to_string());
        }
        if let Some(cid) = st.locked_champ_id {
            init_msgs.push(json!({ "type": "champion-locked", "championId": cid }).to_string());
        }
        if let Some(sid) = st.hovered_skin_id {
            let sname = st.hovered_skin_name.clone().unwrap_or_else(|| sid.to_string());
            init_msgs.push(
                json!({
                    "type": "skin-state",
                    "skinName": sname,
                    "skinId": sid,
                    "championId": st.locked_champ_id,
                    "hasChromas": st.skin_has_chromas_by_id(sid),
                })
                .to_string(),
            );
        }
    }
    log_sync(&format!("WS client connected on port {port} (replaying {} msgs)", init_msgs.len()));
    for msg in init_msgs {
        if writer.send(Message::Text(msg)).await.is_err() {
            return;
        }
    }

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if writer.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = reader.next().await {
        if let Message::Text(txt) = msg {
            handle_ws_message(&txt, port, &state, &tx);
        }
    }
    send_task.abort();
}

pub async fn start_bridge(state: Arc<Mutex<SharedSyncState>>) -> Option<SyncBridge> {
    let mut listener = None;
    let mut bound_port = BRIDGE_FIRST_PORT;
    for offset in 0..BRIDGE_PORT_COUNT {
        let port = BRIDGE_FIRST_PORT + offset;
        if let Ok(l) = TcpListener::bind(("127.0.0.1", port)).await {
            listener = Some(l);
            bound_port = port;
            break;
        }
    }
    let listener = listener?;

    let pfile = state_dir().join("bridge_port.txt");
    if let Some(parent) = pfile.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&pfile, bound_port.to_string());
    log_sync(&format!("IPC bridge listening on 127.0.0.1:{bound_port}"));

    let (tx, _) = broadcast::channel::<String>(64);
    let tx_clone = tx.clone();

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let state_c = state.clone();
            let tx_c = tx_clone.clone();
            tokio::spawn(async move {
                let mut peek_buf = [0u8; 1024];
                let Ok(n) = stream.peek(&mut peek_buf).await else { return };
                let head = String::from_utf8_lossy(&peek_buf[..n]).to_ascii_lowercase();
                if head.contains("upgrade: websocket") {
                    handle_ws_connection(stream, bound_port, state_c, tx_c).await;
                } else {
                    handle_http_connection(stream, bound_port).await;
                }
            });
        }
    });

    Some(SyncBridge {
        port: bound_port,
        tx,
    })
}

pub fn cleanup_bridge_port_file() {
    let _ = fs::remove_file(state_dir().join("bridge_port.txt"));
}
