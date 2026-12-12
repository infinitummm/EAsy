//! Background client synchronization engine for EAsy (Tauri v2 / Tokio).

pub mod asset_cache;
pub mod catalog;
pub mod config;
pub mod ipc;
pub mod lcu_hook;
pub mod loader;
pub mod wadpatch;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Manager};

use asset_cache::{ensure_archive, ensure_manifest_loaded};
use catalog::is_default_skin;
use config::{
    get_injection_threshold, get_league_path, init_sync_log, log_sync, runtime_dir, wadpatch_dir,
};
use ipc::{
    cleanup_bridge_port_file, normalize_skin_name, start_bridge, SharedSyncState, SyncBridge,
};
use lcu_hook::LcuHookClient;
use loader::{activate_silent, deactivate_silent, ensure_runtime_ready};
use wadpatch::build::PatchBuilder;
use wadpatch::patch::PatchStore;

static SHUTDOWN_FLAG: AtomicBool = AtomicBool::new(false);
static PATCH_STORE: OnceLock<Arc<PatchStore>> = OnceLock::new();

fn patch_store() -> Arc<PatchStore> {
    PATCH_STORE
        .get_or_init(|| Arc::new(PatchStore::new(wadpatch_dir())))
        .clone()
}

/// Starts the background client sync engine inside EAsy's Tokio runtime.
pub fn spawn_background(app: AppHandle) {
    SHUTDOWN_FLAG.store(false, Ordering::SeqCst);
    init_sync_log();
    let resource_dir = app.path().resource_dir().ok();
    log_sync(&format!("spawn_background started (resource_dir={:?})", resource_dir));

    tauri::async_runtime::spawn(async move {
        tokio::spawn(async { ensure_manifest_loaded().await; });

        // 1. Crash recovery: restore any WADs left patched from an unexpected shutdown
        let store = patch_store();
        if store.is_applied() {
            log_sync("Found un-restored WAD patch from previous session; restoring...");
            let final_dir = get_league_path().map(|g| g.join("DATA").join("FINAL"));
            let store_c = store.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let res = store_c.restore(Duration::from_secs(5), final_dir.as_deref());
                log_sync(&format!("Startup WAD restore result: {:?}", res));
            })
            .await;
        }

        // 2. Ensure runtime is downloaded/updated (24h check when LoL is closed) and activate hook
        let loader_dir = ensure_runtime_ready(resource_dir).await;
        let ld_clone = loader_dir.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let ok = activate_silent(&ld_clone, None);
            log_sync(&format!("Initial activate_silent ok={ok}"));
        })
        .await;

        // 3. Start single-port Loopback HTTP + WebSocket IPC bridge
        let state = Arc::new(Mutex::new(SharedSyncState::default()));
        let bridge = start_bridge(state.clone()).await;

        // 4. Event-driven / low-frequency LCU loop (0% CPU when LoL is closed)
        let mut lcu = LcuHookClient::new();
        let mut client_restarted_once = false;
        let mut injected_for_session = false;
        let mut last_phase = String::new();
        let mut cached_map_id: Option<u32> = None;
        let mut finalization_deadline: Option<std::time::Instant> = None;
        let mut last_raw_left_ms: Option<i64> = None;
        let mut last_timer_phase = String::new();
        let mut last_lcu_cs_poll = std::time::Instant::now() - Duration::from_secs(1);
        let mut last_logged_countdown_sec: Option<u64> = None;

        while !SHUTDOWN_FLAG.load(Ordering::Relaxed) {
            if !lcu.refresh_lockfile() {
                if !last_phase.is_empty() {
                    last_phase.clear();
                    injected_for_session = false;
                    cached_map_id = None;
                    finalization_deadline = None;
                    last_raw_left_ms = None;
                    last_timer_phase.clear();
                    last_logged_countdown_sec = None;
                    client_restarted_once = false;
                    if let Ok(mut st) = state.lock() {
                        st.plugin_connected = false;
                        st.phase.clear();
                        st.locked_champ_id = None;
                    }
                    restore_if_needed(&store, lcu.game_dir()).await;
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }

            if !client_restarted_once {
                if let Some(cdir) = lcu.client_dir().map(|p| p.to_path_buf()) {
                    let pdir = loader_dir.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = activate_silent(&pdir, Some(&cdir));
                    })
                    .await;
                }
                let mut connected = state.lock().map(|s| s.plugin_connected).unwrap_or(false);
                if !connected {
                    for _ in 0..6 {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        connected = state.lock().map(|s| s.plugin_connected).unwrap_or(false);
                        if connected {
                            break;
                        }
                    }
                }
                if !connected {
                    let restarted = lcu.restart_ux_if_safe().await;
                    log_sync(&format!(
                        "No WS plugin connected after activate_silent; restart_ux_if_safe={restarted}"
                    ));
                    client_restarted_once = true;
                    if restarted {
                        tokio::time::sleep(Duration::from_secs(4)).await;
                        continue;
                    }
                } else {
                    log_sync("WS plugin already connected; skipping UX restart");
                    client_restarted_once = true;
                }
            }

            let skip_lcu_poll = last_phase == "ChampSelect"
                && finalization_deadline.is_some()
                && !injected_for_session
                && last_lcu_cs_poll.elapsed() < Duration::from_millis(250);

            if !skip_lcu_poll {
                let phase = lcu.get_phase().await.unwrap_or_default();
                if phase != last_phase {
                    let prev_phase = std::mem::replace(&mut last_phase, phase.clone());
                    log_sync(&format!("LCU phase changed: '{prev_phase}' -> '{phase}'"));

                    if matches!(phase.as_str(), "GameStart" | "InProgress")
                        && prev_phase == "ChampSelect"
                        && !injected_for_session
                    {
                        log_sync(&format!(
                            "{phase} reached without prior injection; running fallback injection"
                        ));
                        injected_for_session = true;
                        perform_silent_injection(&lcu, &state, &store, bridge.as_ref()).await;
                    }

                    if let Ok(mut st) = state.lock() {
                        st.phase = phase.clone();
                        st.stop_requested = false;
                    }
                    if let Some(ref b) = bridge {
                        let _ = b.tx.send(json!({ "type": "phase-change", "phase": phase }).to_string());
                    }

                    if phase != "ChampSelect" {
                        cached_map_id = None;
                        finalization_deadline = None;
                        last_raw_left_ms = None;
                        last_timer_phase.clear();
                        last_logged_countdown_sec = None;
                    }

                    if matches!(
                        phase.as_str(),
                        "None" | "Lobby" | "Matchmaking" | "EndOfGame" | "WaitingForStats" | "PreEndOfGame"
                    ) {
                        injected_for_session = false;
                        restore_if_needed(&store, lcu.game_dir()).await;
                    }
                }
            }

            let stop_now = state.lock().map(|s| s.stop_requested).unwrap_or(false);
            if stop_now {
                if let Ok(mut st) = state.lock() {
                    st.stop_requested = false;
                }
                restore_if_needed(&store, lcu.game_dir()).await;
                injected_for_session = false;
            }

            if last_phase == "ChampSelect" {
                if !skip_lcu_poll || finalization_deadline.is_none() {
                    tokio::spawn(async { ensure_manifest_loaded().await; });
                    if cached_map_id.is_none() {
                        cached_map_id = lcu.get_map_id().await;
                    }
                    last_lcu_cs_poll = std::time::Instant::now();
                    if let Some(sess) = lcu.get_champ_select_session().await {
                        update_champ_select_state(&lcu, &state, bridge.as_ref(), &sess, cached_map_id).await;

                        let timer_phase = sess
                            .pointer("/timer/phase")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let raw_left_ms = sess
                            .pointer("/timer/adjustedTimeLeftInPhase")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(-1);
                        let is_infinite = sess
                            .pointer("/timer/isInfinite")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);

                        if !timer_phase.eq_ignore_ascii_case(&last_timer_phase) {
                            log_sync(&format!(
                                "ChampSelect timer_phase='{timer_phase}' left_ms={raw_left_ms} is_infinite={is_infinite}"
                            ));
                            last_timer_phase = timer_phase.to_string();
                            if !timer_phase.eq_ignore_ascii_case("FINALIZATION") {
                                finalization_deadline = None;
                                last_raw_left_ms = None;
                                last_logged_countdown_sec = None;
                            }
                        }

                        if timer_phase.eq_ignore_ascii_case("FINALIZATION") && !is_infinite {
                            if raw_left_ms > 0 {
                                if last_raw_left_ms != Some(raw_left_ms) {
                                    last_raw_left_ms = Some(raw_left_ms);
                                    finalization_deadline = Some(
                                        std::time::Instant::now()
                                            + Duration::from_millis(raw_left_ms as u64),
                                    );
                                    log_sync(&format!(
                                        "FINALIZATION countdown synced: left_ms={raw_left_ms}"
                                    ));
                                }
                            } else if raw_left_ms == 0 && finalization_deadline.is_none() {
                                finalization_deadline = Some(std::time::Instant::now());
                            }
                        }
                    }
                }

                if let Some(deadline) = finalization_deadline {
                    let remain_ms = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis() as i64;
                    let threshold_ms = (get_injection_threshold() * 1000.0) as i64;
                    if remain_ms <= 5000 {
                        let sec = ((remain_ms + 999) / 1000).max(0) as u64;
                        if last_logged_countdown_sec != Some(sec) {
                            last_logged_countdown_sec = Some(sec);
                            log_sync(&format!(
                                "FINALIZATION countdown T-{sec}s (remain_ms={remain_ms})"
                            ));
                        }
                    }
                    if !injected_for_session && remain_ms <= threshold_ms {
                        log_sync(&format!(
                            "FINALIZATION countdown hit remain_ms={remain_ms} <= threshold_ms={threshold_ms}; injecting"
                        ));
                        injected_for_session = true;
                        perform_silent_injection(&lcu, &state, &store, bridge.as_ref()).await;
                    }
                }

                let sleep_ms = if let Some(deadline) = finalization_deadline {
                    let rem = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis();
                    if rem <= 3000 { 50 } else { 100 }
                } else {
                    250
                };
                tokio::time::sleep(Duration::from_millis(sleep_ms)).await;
            } else if matches!(last_phase.as_str(), "GameStart" | "InProgress" | "Reconnect") {
                tokio::time::sleep(Duration::from_secs(2)).await;
            } else {
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
        }
    });
}

async fn update_champ_select_state(
    lcu: &LcuHookClient,
    state: &Arc<Mutex<SharedSyncState>>,
    bridge: Option<&SyncBridge>,
    sess: &serde_json::Value,
    map_id: Option<u32>,
) {
    let local_cell = sess.get("localPlayerCellId").and_then(|v| v.as_i64());
    let mut locked_champ = None;
    if let (Some(cell), Some(team)) = (local_cell, sess.get("myTeam").and_then(|v| v.as_array())) {
        for p in team {
            if p.get("cellId").and_then(|v| v.as_i64()) == Some(cell) {
                if let Some(cid) = p.get("championId").and_then(|v| v.as_u64()) {
                    if cid > 0 {
                        locked_champ = Some(cid as u32);
                    }
                }
            }
        }
    }

    let mut champ_changed = false;
    let mut need_skin_map = false;
    if let Ok(mut st) = state.lock() {
        st.current_map_id = map_id;
        if st.locked_champ_id != locked_champ {
            champ_changed = true;
            st.locked_champ_id = locked_champ;
            st.skin_name_to_id.clear();
            st.skin_has_chromas.clear();
            st.chroma_to_base.clear();
            st.owned_skin_ids.clear();
            st.hovered_skin_id = None;
            st.selected_chroma_id = None;
            st.selected_chroma_color = None;
            st.selected_chroma_colors = None;
        }
        need_skin_map = st.locked_champ_id.is_some() && st.skin_name_to_id.is_empty();
    }

    if champ_changed {
        if let Some(cid) = locked_champ {
            log_sync(&format!("ChampSelect locked_champ_id={cid} map_id={:?}", map_id));
            if let Some(b) = bridge {
                let _ = b.tx.send(json!({ "type": "champion-locked", "championId": cid }).to_string());
            }
        }
    }

    if need_skin_map {
        if let Some(serde_json::Value::Array(skins)) =
            lcu.get_json("/lol-champ-select/v1/skin-carousel-skins").await
        {
            let mut resolved_msg = None;
            let mut prefetch = None;
            if let Ok(mut st) = state.lock() {
                st.skin_name_to_id.clear();
                st.skin_has_chromas.clear();
                st.chroma_to_base.clear();
                st.owned_skin_ids.clear();
                for s in &skins {
                    let Some(name) = s.get("name").and_then(|v| v.as_str()) else { continue };
                    let Some(id) = s.get("id").and_then(|v| v.as_u64()).map(|v| v as u32) else { continue };
                    let child_arr = s
                        .get("childSkins")
                        .or_else(|| s.get("chromas"))
                        .and_then(|v| v.as_array());
                    let has_chromas = child_arr.map(|a| !a.is_empty()).unwrap_or(false);
                    st.skin_name_to_id
                        .insert(normalize_skin_name(name), (id, name.to_string()));
                    st.skin_has_chromas.insert(id, has_chromas);

                    if s.pointer("/ownership/owned")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        st.owned_skin_ids.insert(id);
                    }

                    if let Some(chromas) = child_arr {
                        for ch in chromas {
                            if let Some(ch_id) = ch.get("id").and_then(|v| v.as_u64()).map(|v| v as u32) {
                                st.chroma_to_base.insert(ch_id, id);
                                if ch
                                    .pointer("/ownership/owned")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false)
                                {
                                    st.owned_skin_ids.insert(ch_id);
                                }
                                if let Some(ch_name) = ch.get("name").and_then(|v| v.as_str()) {
                                    st.skin_name_to_id
                                        .entry(normalize_skin_name(ch_name))
                                        .or_insert_with(|| (ch_id, ch_name.to_string()));
                                }
                            }
                        }
                    }
                }
                log_sync(&format!(
                    "Loaded skin-carousel-skins: {} entries (owned={})",
                    st.skin_name_to_id.len(),
                    st.owned_skin_ids.len()
                ));

                if st.hovered_skin_id.is_none() {
                    if let Some(pending_name) = st.hovered_skin_name.clone() {
                        if let Some((id, matched_name)) = st.lookup_skin(&pending_name) {
                            st.hovered_skin_id = Some(id);
                            let has_chromas = st.skin_has_chromas_by_id(id);
                            resolved_msg = Some(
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
                        }
                    }
                }
            }
            if let (Some(b), Some(msg)) = (bridge, resolved_msg) {
                let _ = b.tx.send(msg);
            }
            if let Some((champ, sid)) = prefetch {
                tokio::spawn(async move {
                    let _ = ensure_archive(champ, sid, false).await;
                });
            }
        }
    }
}

async fn perform_silent_injection(
    lcu: &LcuHookClient,
    state: &Arc<Mutex<SharedSyncState>>,
    store: &Arc<PatchStore>,
    bridge: Option<&SyncBridge>,
) {
    let (champ_id, eff_skin_id, map_id, extra_mods, cached_owned) = match state.lock() {
        Ok(st) => (
            st.locked_champ_id,
            st.effective_skin_id(),
            st.current_map_id,
            st.selected_extra_mod_paths(),
            st.owned_skin_ids.clone(),
        ),
        Err(_) => return,
    };

    let Some(game_dir) = lcu.game_dir() else {
        log_sync("perform_silent_injection aborted: game_dir not found");
        return;
    };
    let final_dir = game_dir.join("DATA").join("FINAL");
    if !final_dir.is_dir() {
        log_sync(&format!(
            "perform_silent_injection aborted: FINAL dir missing ({})",
            final_dir.display()
        ));
        return;
    }

    log_sync(&format!(
        "Starting sync apply: champ_id={:?} eff_skin_id={:?} map_id={:?} extra_mods={}",
        champ_id,
        eff_skin_id,
        map_id,
        extra_mods.len()
    ));

    let owned = if cached_owned.is_empty() {
        lcu.get_owned_skin_ids().await
    } else {
        cached_owned
    };
    let mut packages: Vec<PathBuf> = Vec::new();

    if let (Some(cid), Some(sid)) = (champ_id, eff_skin_id) {
        let skin_owned = owned.contains(&sid);
        if !is_default_skin(sid) {
            if skin_owned {
                let ok = lcu.force_skin_selection(sid).await;
                log_sync(&format!("Skin {sid} is owned; force_skin_selection={ok}"));
            } else {
                match ensure_archive(cid, sid, false).await {
                    Some(pkg) => {
                        log_sync(&format!("Resolved package for {sid}: {}", pkg.display()));
                        if let Some(b) = bridge {
                            let _ = b.tx.send(json!({ "type": "skip-base-skin" }).to_string());
                        }
                        let forced = lcu.force_skin_selection(cid * 1000).await;
                        log_sync(&format!("Forced base selection {} result={forced}", cid * 1000));
                        packages.push(pkg);
                    }
                    None => {
                        log_sync(&format!("Failed to resolve/download package champ={cid} skin={sid}"));
                    }
                }
            }
        }
    }
    packages.extend(extra_mods);

    if packages.is_empty() {
        log_sync("No packages to apply for this session");
        return;
    }

    let store_c = store.clone();
    let state_c = state.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if store_c.is_applied() {
            let _ = store_c.restore(Duration::from_secs(5), Some(&final_dir));
        }
        let mut builder = match PatchBuilder::new(final_dir, map_id) {
            Ok(b) => b,
            Err(e) => {
                log_sync(&format!("PatchBuilder::new failed: {e}"));
                return;
            }
        };
        for pkg in &packages {
            if let Err(e) = builder.add(pkg) {
                log_sync(&format!("PatchBuilder::add({}) failed: {e}", pkg.display()));
            }
        }
        if builder.skins.is_empty() {
            log_sync("PatchBuilder produced 0 placed packages; aborting apply");
            return;
        }
        match builder.build() {
            Ok(patch) => match store_c.apply(&patch, Duration::from_secs(5)) {
                Ok(()) => {
                    if let Ok(mut st) = state_c.lock() {
                        st.patch_applied = true;
                    }
                    log_sync(&format!(
                        "Patch applied successfully ({} wads, items={:?})",
                        patch.wads.len(),
                        patch.skins
                    ));
                }
                Err(e) => log_sync(&format!("PatchStore::apply failed: {e}")),
            },
            Err(e) => log_sync(&format!("PatchBuilder::build failed: {e}")),
        }
    })
    .await;
}

async fn restore_if_needed(store: &Arc<PatchStore>, game_dir: Option<PathBuf>) {
    if !store.is_applied() {
        return;
    }
    let final_dir = game_dir.map(|g| g.join("DATA").join("FINAL"));
    let store_c = store.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let res = store_c.restore(Duration::from_secs(10), final_dir.as_deref());
        log_sync(&format!("WAD restore_if_needed result: {:?}", res));
    })
    .await;
}

/// Clean synchronous shutdown when EAsy closes.
pub fn shutdown_background() {
    SHUTDOWN_FLAG.store(true, Ordering::SeqCst);
    log_sync("shutdown_background triggered");
    cleanup_bridge_port_file();
    let store = patch_store();
    if store.is_applied() {
        let final_dir = get_league_path().map(|g| g.join("DATA").join("FINAL"));
        let res = store.restore(Duration::from_secs(5), final_dir.as_deref());
        log_sync(&format!("Shutdown WAD restore result: {:?}", res));
    }
    deactivate_silent(&runtime_dir());
}
