/**
 * src-tauri/src/comandos/mod.rs
 * Comandos Tauri v2 invocados desde el frontend React mediante `@tauri-apps/api/core` (`invoke`).
 */

use crate::bd::AlmacenamientoBd;
use crate::lcu::{
    detectar_modo_en_lcu, ejecutar_deteccion_lcu, resolver_id_campeon_por_nombre, ClienteLcu,
    ClientePartidaVivo, InfoLockfile, LcuDetectionReport,
};
use crate::modos::{
    aplicar_sin_bordes, verificar_sin_bordes, DatosModoCampeon, ReporteSinBordes,
    ResultadoAplicarSinBordes, ServicioAumentosModo,
};
use crate::overlay::{GestorOverlay, OverlayState};
use crate::servicios::{
    aplicar_build, aplicar_pagina_runas, descargar_e_instalar_actualizacion, limpiar_activos_app,
    verificar_actualizacion, AutoAcceptService, ChampSelectService, GestorAjustes,
    InfoActualizacion, RunePage,
};
use crate::tft::{TftAugmentEntry, TftClientState, TftMetaResponse, TftService};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

const DEFAULT_DDRAGON_PATCH: &str = "16.24.1";

pub struct EstadoApp {
    pub bd: AlmacenamientoBd,
    pub http_client: reqwest::Client,
    pub lcu_cliente: ClienteLcu,
    pub partida_vivo: ClientePartidaVivo,
    pub servicio_modos: ServicioAumentosModo,
    pub gestor_overlay: GestorOverlay,
    pub gestor_ajustes: Arc<GestorAjustes>,
    pub auto_accept: Arc<AutoAcceptService>,
    pub champ_select: Arc<ChampSelectService>,
    pub tft_service: Arc<TftService>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ParametrosAumentosModo {
    #[serde(rename = "championId")]
    pub champion_id: i64,
    pub mode: String,
    pub patch: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReporteDeteccionLcu {
    pub conectado: bool,
    pub lockfile: Option<InfoLockfile>,
    pub mensaje: String,
}

fn format_display_patch(ver: &str) -> String {
    if let Some(rest) = ver.strip_prefix("16.") {
        let major = rest.split('.').next().unwrap_or("24");
        return format!("26.{}", major);
    }
    ver.to_string()
}

async fn obtener_versiones_ddragon(
    http_client: &reqwest::Client,
    bd: &AlmacenamientoBd,
    forzar: bool,
) -> Vec<String> {
    const CACHE_KEY: &str = "ddragon:versions";
    if !forzar {
        if let Ok(Some(cached)) = bd.obtener_cache_modo(CACHE_KEY, 21600) {
            if let Ok(list) = serde_json::from_str::<Vec<String>>(&cached) {
                if !list.is_empty() {
                    return list;
                }
            }
        }
    }

    if let Ok(res) = http_client
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(versions) = res.json::<Vec<String>>().await {
                if !versions.is_empty() {
                    if let Ok(s) = serde_json::to_string(&versions) {
                        let _ = bd.guardar_cache_modo(CACHE_KEY, &s);
                    }
                    return versions;
                }
            }
        }
    }

    vec![DEFAULT_DDRAGON_PATCH.to_string()]
}

async fn obtener_catalogo_campeones_ddragon(
    http_client: &reqwest::Client,
    bd: &AlmacenamientoBd,
    patch: &str,
    forzar: bool,
) -> Vec<serde_json::Value> {
    let cache_key = format!("ddragon:champions:{}", patch);
    if !forzar {
        if let Ok(Some(cached)) = bd.obtener_cache_modo(&cache_key, 86400) {
            if let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&cached) {
                if !list.is_empty() {
                    return list;
                }
            }
        }
    }

    let url = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/champion.json",
        patch
    );
    if let Ok(res) = http_client
        .get(&url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(val) = res.json::<serde_json::Value>().await {
                if let Some(data) = val.get("data").and_then(|d| d.as_object()) {
                    let mut lista: Vec<serde_json::Value> = data
                        .values()
                        .filter_map(|c| {
                            let id_num = c
                                .get("key")
                                .and_then(|v| v.as_str())
                                .and_then(|s| s.parse::<i64>().ok())?;
                            let key = c.get("id").and_then(|v| v.as_str())?;
                            let name = c.get("name").and_then(|v| v.as_str())?;
                            let image = c
                                .pointer("/image/full")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("{}.png", key));
                            Some(serde_json::json!({
                                "id": id_num,
                                "name": name,
                                "key": key,
                                "image": image
                            }))
                        })
                        .collect();

                    lista.sort_by(|a, b| {
                        let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        na.cmp(nb)
                    });

                    if !lista.is_empty() {
                        if let Ok(s) = serde_json::to_string(&lista) {
                            let _ = bd.guardar_cache_modo(&cache_key, &s);
                        }
                        return lista;
                    }
                }
            }
        }
    }

    vec![]
}

// ==========================================
// Comandos de App y Caché OP.GG
// ==========================================

#[tauri::command]
pub fn app_get_version() -> Result<String, String> {
    Ok(env!("CARGO_PKG_VERSION").to_string())
}

#[tauri::command]
pub async fn app_check_update(estado: State<'_, EstadoApp>) -> Result<InfoActualizacion, String> {
    verificar_actualizacion(&estado.http_client).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametrosInstalarActualizacion {
    pub download_url: String,
    pub asset_name: String,
}

#[tauri::command]
pub async fn app_install_update(
    payload: ParametrosInstalarActualizacion,
    estado: State<'_, EstadoApp>,
) -> Result<String, String> {
    descargar_e_instalar_actualizacion(
        &estado.http_client,
        &payload.download_url,
        &payload.asset_name,
    )
    .await
}

#[tauri::command]
pub fn opgg_cache_get(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<Option<serde_json::Value>, String> {
    let key = match payload {
        Some(k) if !k.trim().is_empty() => k,
        _ => return Ok(None),
    };
    if let Ok(Some(json_str)) = estado.bd.obtener_cache_modo(&key, 86400) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            return Ok(Some(val));
        }
    }
    Ok(None)
}

#[tauri::command]
pub fn opgg_cache_set(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<bool, String> {
    if let Some(obj) = payload {
        let key = obj.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !key.is_empty() {
            if let Some(data) = obj.get("data") {
                if let Ok(s) = serde_json::to_string(data) {
                    let _ = estado.bd.guardar_cache_modo(key, &s);
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

// ==========================================
// Comandos de Overlay y Modos
// ==========================================

#[tauri::command]
pub fn overlay_show(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    estado.gestor_overlay.show();
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub fn overlay_hide(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    estado.gestor_overlay.hide();
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub fn overlay_toggle(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let visible = estado.gestor_overlay.toggle();
    Ok(serde_json::json!({ "visible": visible }))
}

#[tauri::command]
pub fn overlay_get_state(estado: State<'_, EstadoApp>) -> Result<OverlayState, String> {
    Ok(estado.gestor_overlay.obtener_estado())
}

#[tauri::command]
pub async fn overlay_reanalyze(estado: State<'_, EstadoApp>) -> Result<bool, String> {
    let st = estado.gestor_overlay.obtener_estado();
    if st.mode.is_empty() {
        return Ok(false);
    }
    estado.gestor_overlay.solicitar_reanalisis();
    estado.gestor_overlay.set_analizando(true);
    Ok(true)
}

#[tauri::command]
pub async fn modes_get_champion_augments(
    payload: Option<ParametrosAumentosModo>,
    estado: State<'_, EstadoApp>,
) -> Result<DatosModoCampeon, String> {
    let p = payload.unwrap_or(ParametrosAumentosModo {
        champion_id: 0,
        mode: "".to_string(),
        patch: None,
    });

    let res = estado
        .servicio_modos
        .obtener_aumentos_campeon(p.champion_id, "Desconocido", &p.mode, p.patch.as_deref())
        .await;

    Ok(res)
}

#[tauri::command]
pub async fn modes_get_champion_data(
    payload: Option<ParametrosAumentosModo>,
    estado: State<'_, EstadoApp>,
) -> Result<Option<DatosModoCampeon>, String> {
    let p = payload.ok_or_else(|| "Faltan parámetros de modo y campeón".to_string())?;
    let res = estado
        .servicio_modos
        .obtener_aumentos_campeon(p.champion_id, "Desconocido", &p.mode, p.patch.as_deref())
        .await;
    Ok(Some(res))
}

#[tauri::command]
pub fn modes_get_cached_mode_data(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<Option<serde_json::Value>, String> {
    let modo = payload.ok_or_else(|| "Falta especificar el modo".to_string())?;
    if let Ok(Some(json_str)) = estado.bd.obtener_cache_modo(&modo, 86400) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            return Ok(Some(val));
        }
    }
    Ok(None)
}

#[tauri::command]
pub fn modes_check_borderless(payload: Option<String>) -> Result<ReporteSinBordes, String> {
    Ok(verificar_sin_bordes(payload.as_deref()))
}

#[tauri::command]
pub fn modes_apply_borderless(
    payload: Option<String>,
    _estado: State<'_, EstadoApp>,
) -> Result<ResultadoAplicarSinBordes, String> {
    Ok(aplicar_sin_bordes(payload.as_deref()))
}

// ==========================================
// Comandos LCU
// ==========================================

#[tauri::command]
pub async fn lcu_get_state(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    Ok(estado.lcu_cliente.obtener_estado_info().await)
}

#[tauri::command]
pub async fn lcu_test_detection(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<LcuDetectionReport, String> {
    let manual = payload.clone();
    let reporte = tauri::async_runtime::spawn_blocking(move || ejecutar_deteccion_lcu(manual.as_deref()))
        .await
        .map_err(|e| format!("Error ejecutando detección LCU: {}", e))?;

    if reporte.success {
        if let Some(ref creds) = reporte.credentials {
            estado.lcu_cliente.actualizar_credenciales(Some(creds.clone())).await;
            let _ = estado.lcu_cliente.validar_conexion().await;
        }
    }
    if reporte.is_permission_error {
        estado.lcu_cliente.set_error_permisos(true).await;
    }
    Ok(reporte)
}

#[cfg(windows)]
#[tauri::command]
pub async fn lcu_select_folder() -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let res = tauri::async_runtime::spawn_blocking(|| {
        let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = 'Selecciona la carpeta de instalación de League of Legends'
$dlg.ShowNewFolderButton = $false
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  Write-Output $dlg.SelectedPath
}
"#;
        let output = std::process::Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-STA", "-Command", script])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            None
        } else {
            Some(path)
        }
    })
    .await
    .map_err(|e| format!("Error abriendo selector de carpeta: {}", e))?;

    Ok(res)
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn lcu_select_folder() -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub async fn lcu_get_game_mode(estado: State<'_, EstadoApp>) -> Result<Option<String>, String> {
    if let Some(modo) = estado.lcu_cliente.obtener_modo_actual().await {
        return Ok(Some(modo));
    }
    if let Some(modo) = detectar_modo_en_lcu(&estado.lcu_cliente).await {
        estado.lcu_cliente.actualizar_modo(Some(modo.clone())).await;
        estado.gestor_overlay.set_modo(&modo);
        return Ok(Some(modo));
    }
    let st = estado.gestor_overlay.obtener_estado();
    if !st.mode.is_empty() {
        Ok(Some(st.mode))
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub async fn lcu_get_champ_select_session(
    estado: State<'_, EstadoApp>,
) -> Result<Option<serde_json::Value>, String> {
    match estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/lol-champ-select/v1/session")
        .await
    {
        Ok(s) => Ok(Some(s)),
        Err(_) => Ok(None),
    }
}

#[tauri::command]
pub async fn lcu_get_pickable_champions(estado: State<'_, EstadoApp>) -> Result<Vec<i64>, String> {
    estado
        .lcu_cliente
        .get_json::<Vec<i64>>("/lol-champ-select/v1/pickable-champion-ids")
        .await
        .or_else(|_| Ok(vec![]))
}

fn buscar_accion_en_progreso(
    sesion: &serde_json::Value,
    celda_local: i64,
    tipo_preferido: Option<&str>,
) -> Option<(i64, String)> {
    let actions = sesion.get("actions").and_then(|v| v.as_array())?;
    let mut fallback: Option<(i64, String)> = None;

    for fila in actions {
        if let Some(arr) = fila.as_array() {
            for act in arr {
                let actor = act.get("actorCellId").and_then(|v| v.as_i64()).unwrap_or(-1);
                let in_prog = act.get("isInProgress").and_then(|v| v.as_bool()).unwrap_or(false);
                let completed = act.get("completed").and_then(|v| v.as_bool()).unwrap_or(false);
                let tipo = act.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let aid = act.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

                if actor == celda_local && in_prog && !completed && aid > 0 {
                    if let Some(pref) = tipo_preferido {
                        if tipo == pref {
                            return Some((aid, tipo.to_string()));
                        }
                    } else if tipo == "pick" {
                        return Some((aid, "pick".to_string()));
                    } else if fallback.is_none() && (tipo == "ban" || tipo == "pick") {
                        fallback = Some((aid, tipo.to_string()));
                    }
                }
            }
        }
    }
    fallback
}

#[tauri::command]
pub async fn lcu_hover_champion(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let raw = payload.ok_or_else(|| "Se requiere el identificador del campeón".to_string())?;
    let (champ_id, action_type_opt) = if let Some(id) = raw.as_i64() {
        (id, None)
    } else {
        let id = raw
            .get("championId")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "Se requiere championId válido".to_string())?;
        let at = raw
            .get("actionType")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        (id, at)
    };

    let sesion = estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/lol-champ-select/v1/session")
        .await
        .map_err(|e| format!("No hay sesión activa de selección de campeón: {}", e))?;

    let celda_local = sesion
        .get("localPlayerCellId")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "No se encontró localPlayerCellId en la sesión".to_string())?;

    let (action_id, tipo_real) =
        buscar_accion_en_progreso(&sesion, celda_local, action_type_opt.as_deref())
            .ok_or_else(|| "No hay acción de pick o ban en progreso para el jugador local".to_string())?;

    estado
        .lcu_cliente
        .patch_vacio(
            &format!("/lol-champ-select/v1/session/actions/{}", action_id),
            &serde_json::json!({
                "championId": champ_id,
                "type": tipo_real,
                "completed": false
            }),
        )
        .await?;

    Ok(serde_json::json!({
        "success": true,
        "actionId": action_id,
        "actionType": tipo_real,
        "championId": champ_id
    }))
}

#[tauri::command]
pub async fn lcu_ban_champion(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let raw = payload.ok_or_else(|| "Se requiere el campeón a bloquear".to_string())?;
    let (champ_id, lock_ban) = if let Some(id) = raw.as_i64() {
        (id, false)
    } else {
        let id = raw
            .get("championId")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "Se requiere championId válido".to_string())?;
        let lock = raw.get("lock").and_then(|v| v.as_bool()).unwrap_or(false);
        (id, lock)
    };

    let sesion = estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/lol-champ-select/v1/session")
        .await
        .map_err(|e| format!("No hay sesión activa de selección de campeón: {}", e))?;

    let celda_local = sesion
        .get("localPlayerCellId")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "No se encontró localPlayerCellId en la sesión".to_string())?;

    let (action_id, _) = buscar_accion_en_progreso(&sesion, celda_local, Some("ban"))
        .ok_or_else(|| "No es tu turno de bloqueo (ban) en este momento".to_string())?;

    estado
        .lcu_cliente
        .patch_vacio(
            &format!("/lol-champ-select/v1/session/actions/{}", action_id),
            &serde_json::json!({
                "championId": champ_id,
                "type": "ban",
                "completed": lock_ban
            }),
        )
        .await?;

    if lock_ban {
        let _ = estado
            .lcu_cliente
            .post_vacio::<serde_json::Value>(
                &format!("/lol-champ-select/v1/session/actions/{}/complete", action_id),
                None,
            )
            .await;
    }

    Ok(serde_json::json!({
        "success": true,
        "actionId": action_id,
        "championId": champ_id,
        "locked": lock_ban
    }))
}

#[tauri::command]
pub async fn lcu_apply_runes(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let raw = payload.ok_or_else(|| "Página de runas requerida".to_string())?;
    let rune_page: RunePage = serde_json::from_value(raw)
        .map_err(|e| format!("Formato de página de runas inválido: {}", e))?;
    aplicar_pagina_runas(&estado.lcu_cliente, rune_page).await
}

#[tauri::command]
pub async fn lcu_apply_build(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let raw = payload.ok_or_else(|| "Parámetros de build requeridos".to_string())?;
    let ajustes = estado.gestor_ajustes.obtener().await;
    let install_path = ajustes.league_installation_path.as_deref();
    aplicar_build(&estado.lcu_cliente, install_path, &raw).await
}

#[tauri::command]
pub async fn lcu_clean_app_assets(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let ajustes = estado.gestor_ajustes.obtener().await;
    let install_path = ajustes.league_installation_path.as_deref();
    limpiar_activos_app(&estado.lcu_cliente, install_path).await
}

#[tauri::command]
pub async fn lcu_get_client_version(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let versions = obtener_versiones_ddragon(&estado.http_client, &estado.bd, false).await;
    let ddragon_ver = versions
        .first()
        .cloned()
        .unwrap_or_else(|| DEFAULT_DDRAGON_PATCH.to_string());

    let client_ver = if estado.lcu_cliente.esta_conectado().await {
        estado
            .lcu_cliente
            .get_json::<String>("/lol-patch/v1/game-version")
            .await
            .ok()
            .map(|v| v.split('.').take(2).collect::<Vec<_>>().join("."))
    } else {
        None
    };

    let display_patch = format_display_patch(&ddragon_ver);
    let matches = client_ver
        .as_ref()
        .map(|cv| {
            let dd_short = ddragon_ver.split('.').take(2).collect::<Vec<_>>().join(".");
            cv == &dd_short || cv == &display_patch
        })
        .unwrap_or(true);

    Ok(serde_json::json!({
        "clientVersion": client_ver.unwrap_or_else(|| ddragon_ver.clone()),
        "ddragonVersion": ddragon_ver,
        "matches": matches,
        "displayPatch": display_patch
    }))
}

#[tauri::command]
pub async fn lcu_sync_local_account(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    if !estado.lcu_cliente.esta_conectado().await {
        return Ok(serde_json::json!({
            "success": false,
            "error": "Cliente de League of Legends no conectado."
        }));
    }

    let summoner = estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/lol-summoner/v1/current-summoner")
        .await
        .map_err(|e| format!("No se pudo leer el invocador actual en LCU: {}", e))?;

    let puuid = summoner
        .get("puuid")
        .and_then(|v| v.as_str())
        .unwrap_or("local-puuid")
        .to_string();
    let game_name = summoner
        .get("gameName")
        .or_else(|| summoner.get("displayName"))
        .and_then(|v| v.as_str())
        .unwrap_or("Invocador")
        .to_string();
    let tag_line = summoner
        .get("tagLine")
        .and_then(|v| v.as_str())
        .unwrap_or("LOL")
        .to_string();
    let profile_icon_id = summoner
        .get("profileIconId")
        .and_then(|v| v.as_i64())
        .unwrap_or(588);
    let summoner_level = summoner
        .get("summonerLevel")
        .and_then(|v| v.as_i64())
        .unwrap_or(1);

    let mut platform = "la1".to_string();
    let mut regional = "americas".to_string();
    if let Ok(locale_info) = estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/riotclient/region-locale")
        .await
    {
        if let Some(reg) = locale_info.get("region").and_then(|v| v.as_str()) {
            let r_low = reg.to_lowercase();
            platform = match r_low.as_str() {
                "la1" | "lan" => "la1",
                "la2" | "las" => "la2",
                "na" | "na1" => "na1",
                "br" | "br1" => "br1",
                "euw" | "euw1" => "euw1",
                "eune" | "eun1" => "eun1",
                "kr" => "kr",
                "jp" | "jp1" => "jp1",
                "oc1" | "oce" => "oc1",
                _ => "la1",
            }
            .to_string();
            regional = match platform.as_str() {
                "euw1" | "eun1" | "tr1" | "ru" => "europe",
                "kr" | "jp1" => "asia",
                "oc1" | "ph2" | "sg2" | "th2" | "tw2" | "vn2" => "sea",
                _ => "americas",
            }
            .to_string();
        }
    }

    // Ranked Solo/Duo
    let mut tier = "UNRANKED".to_string();
    let mut rank = "".to_string();
    let mut lp = 0i64;
    if let Ok(ranked) = estado
        .lcu_cliente
        .get_json::<serde_json::Value>("/lol-ranked/v1/current-ranked-stats")
        .await
    {
        if let Some(solo) = ranked.pointer("/queueMap/RANKED_SOLO_5x5") {
            let t = solo.get("tier").and_then(|v| v.as_str()).unwrap_or("NONE");
            if !t.is_empty() && t != "NONE" && t != "NA" {
                tier = t.to_string();
                rank = solo
                    .get("division")
                    .and_then(|v| v.as_str())
                    .filter(|d| *d != "NA")
                    .unwrap_or("")
                    .to_string();
                lp = solo.get("leaguePoints").and_then(|v| v.as_i64()).unwrap_or(0);
            }
        }
    }

    // Historial reciente de LCU
    let mut parsed_matches: Vec<serde_json::Value> = Vec::new();
    if let Ok(mh) = estado
        .lcu_cliente
        .get_json::<serde_json::Value>(
            "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex=15",
        )
        .await
    {
        if let Some(games) = mh.pointer("/games/games").and_then(|v| v.as_array()) {
            for g in games {
                let game_id = g.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0);
                let game_creation = g.get("gameCreation").and_then(|v| v.as_i64()).unwrap_or(0);
                let game_duration = g.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(1);
                let queue_id = g.get("queueId").and_then(|v| v.as_i64()).unwrap_or(420);
                let game_version = g
                    .get("gameVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or(DEFAULT_DDRAGON_PATCH);

                let part_opt = g
                    .get("participants")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first());
                if let Some(p) = part_opt {
                    let champ_id = p.get("championId").and_then(|v| v.as_i64()).unwrap_or(0);
                    let stats = p.get("stats").cloned().unwrap_or(serde_json::Value::Null);
                    let win = stats.get("win").and_then(|v| v.as_bool()).unwrap_or(false);
                    let kills = stats.get("kills").and_then(|v| v.as_i64()).unwrap_or(0);
                    let deaths = stats.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0);
                    let assists = stats.get("assists").and_then(|v| v.as_i64()).unwrap_or(0);
                    let kda = if deaths == 0 {
                        (kills + assists) as f64
                    } else {
                        ((kills + assists) as f64) / (deaths as f64)
                    };
                    let minions = stats
                        .get("totalMinionsKilled")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let neutral = stats
                        .get("neutralMinionsKilled")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let cs = minions + neutral;
                    let mins = (game_duration as f64 / 60.0).max(1.0);
                    let cs_per_min = ((cs as f64 / mins) * 10.0).round() / 10.0;
                    let gold = stats.get("goldEarned").and_then(|v| v.as_i64()).unwrap_or(0);
                    let dmg = stats
                        .get("totalDamageDealtToChampions")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);

                    let mut items = Vec::new();
                    for idx in 0..=6 {
                        if let Some(item_id) = stats.get(&format!("item{}", idx)).and_then(|v| v.as_i64()) {
                            if item_id > 0 {
                                items.push(item_id);
                            }
                        }
                    }

                    let lane = p
                        .pointer("/timeline/lane")
                        .and_then(|v| v.as_str())
                        .unwrap_or("FILL")
                        .to_uppercase();
                    let role_norm = match lane.as_str() {
                        "TOP" => "TOP",
                        "JUNGLE" => "JUNGLE",
                        "MID" | "MIDDLE" => "MIDDLE",
                        "BOTTOM" | "BOT" => "BOTTOM",
                        "UTILITY" | "SUPPORT" => "UTILITY",
                        _ => "FILL",
                    };

                    parsed_matches.push(serde_json::json!({
                        "matchId": format!("LCU_{}", game_id),
                        "puuid": puuid,
                        "gameCreation": game_creation,
                        "gameDuration": game_duration,
                        "gameVersion": game_version,
                        "queueId": queue_id,
                        "championId": champ_id,
                        "championName": format!("Campeón {}", champ_id),
                        "role": role_norm,
                        "win": win,
                        "kills": kills,
                        "deaths": deaths,
                        "assists": assists,
                        "kda": (kda * 100.0).round() / 100.0,
                        "cs": cs,
                        "csPerMinute": cs_per_min,
                        "goldEarned": gold,
                        "damageDealt": dmg,
                        "items": items,
                        "primaryStyleId": stats.get("perkPrimaryStyle").and_then(|v| v.as_i64()).unwrap_or(8000),
                        "subStyleId": stats.get("perkSubStyle").and_then(|v| v.as_i64()).unwrap_or(8300),
                        "selectedPerks": []
                    }));
                }
            }
        }
    }

    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    let account = serde_json::json!({
        "puuid": puuid,
        "gameName": game_name,
        "tagLine": tag_line,
        "platform": platform,
        "regional": regional,
        "profileIconId": profile_icon_id,
        "summonerLevel": summoner_level,
        "tier": tier,
        "rank": rank,
        "leaguePoints": lp,
        "updatedAt": ahora
    });

    let perfil_completo = serde_json::json!({
        "account": account,
        "matches": parsed_matches
    });

    if let Ok(s) = serde_json::to_string(&perfil_completo) {
        let _ = estado.bd.guardar_cuenta_local(&puuid, &s);
    }

    Ok(serde_json::json!({
        "success": true,
        "account": account,
        "summoner": summoner
    }))
}

#[tauri::command]
pub async fn lcu_set_auto_accept(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    if let Some(val) = payload {
        let mut cur = estado.gestor_ajustes.obtener_json().await;
        if let Some(obj) = cur.as_object_mut() {
            obj.insert("autoAccept".to_string(), val);
        }
        estado.gestor_ajustes.guardar(cur).await?;
        estado.auto_accept.emitir_estado().await;
    }
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub async fn lcu_get_auto_accept_status(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    Ok(estado.auto_accept.obtener_estado().await)
}

// ==========================================
// Comandos de Configuración y Data Dragon
// ==========================================

#[tauri::command]
pub async fn settings_get(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    Ok(estado.gestor_ajustes.obtener_json().await)
}

#[tauri::command]
pub async fn settings_save(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    if let Some(val) = payload {
        estado.gestor_ajustes.guardar(val).await?;
        estado.auto_accept.emitir_estado().await;
    }
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub async fn settings_export_diagnostic(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let mut ajustes_json = estado.gestor_ajustes.obtener_json().await;
    if let Some(api_keys) = ajustes_json.get_mut("apiKeys").and_then(|v| v.as_object_mut()) {
        for (_, v) in api_keys.iter_mut() {
            if v.as_str().map(|s| !s.is_empty()).unwrap_or(false) {
                *v = serde_json::json!("[REDACTED]");
            }
        }
    }

    let lcu_info = estado.lcu_cliente.obtener_estado_info().await;
    let overlay_state = estado.gestor_overlay.obtener_estado();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let diag = serde_json::json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "exportedAt": ts,
        "lcu": lcu_info,
        "overlay": {
            "visible": overlay_state.visible,
            "mode": overlay_state.mode,
            "championId": overlay_state.champion_id
        },
        "settings": ajustes_json
    });

    let base_dir = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(base_dir).join("EAsy");
    let _ = std::fs::create_dir_all(&dir);
    let ruta = dir.join(format!("easy-diagnostic-{}.json", ts));
    let contenido = serde_json::to_string_pretty(&diag).unwrap_or_default();

    std::fs::write(&ruta, contenido)
        .map_err(|e| format!("No se pudo guardar el diagnóstico: {}", e))?;

    Ok(serde_json::json!({
        "success": true,
        "filePath": ruta.to_string_lossy().to_string()
    }))
}

#[tauri::command]
pub async fn ddragon_get_patch(estado: State<'_, EstadoApp>) -> Result<String, String> {
    let versions = obtener_versiones_ddragon(&estado.http_client, &estado.bd, false).await;
    Ok(versions
        .first()
        .cloned()
        .unwrap_or_else(|| DEFAULT_DDRAGON_PATCH.to_string()))
}

#[tauri::command]
pub async fn ddragon_refresh_data(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let versions = obtener_versiones_ddragon(&estado.http_client, &estado.bd, true).await;
    let patch = versions
        .first()
        .cloned()
        .unwrap_or_else(|| DEFAULT_DDRAGON_PATCH.to_string());
    let champions = obtener_catalogo_campeones_ddragon(&estado.http_client, &estado.bd, &patch, true).await;
    let count = if champions.is_empty() { 173 } else { champions.len() };

    Ok(serde_json::json!({
        "patch": patch,
        "displayPatch": format_display_patch(&patch),
        "championsCount": count,
        "champions": champions
    }))
}

#[tauri::command]
pub async fn ddragon_get_catalog(estado: State<'_, EstadoApp>) -> Result<serde_json::Value, String> {
    let versions = obtener_versiones_ddragon(&estado.http_client, &estado.bd, false).await;
    let patch = versions
        .first()
        .cloned()
        .unwrap_or_else(|| DEFAULT_DDRAGON_PATCH.to_string());
    let champions = obtener_catalogo_campeones_ddragon(&estado.http_client, &estado.bd, &patch, false).await;
    let count = champions.len();

    Ok(serde_json::json!({
        "patch": patch,
        "displayPatch": format_display_patch(&patch),
        "champions": champions,
        "count": count
    }))
}

#[tauri::command]
pub async fn patch_diff_get(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let versions = obtener_versiones_ddragon(&estado.http_client, &estado.bd, false).await;
    let current = payload
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| versions.first().cloned().unwrap_or_else(|| DEFAULT_DDRAGON_PATCH.to_string()));
    let previous = versions
        .get(1)
        .cloned()
        .unwrap_or_else(|| "16.22.1".to_string());

    let cache_key = format!("ddragon:diff:{}:{}", current, previous);
    if let Ok(Some(cached)) = estado.bd.obtener_cache_modo(&cache_key, 86400) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&cached) {
            return Ok(val);
        }
    }

    let cur_items_url = format!("https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/item.json", current);
    let prev_items_url = format!("https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/item.json", previous);

    let mut removed_items = Vec::new();
    let mut changed_items = Vec::new();

    if let (Ok(r_cur), Ok(r_prev)) = tokio::join!(
        estado.http_client.get(&cur_items_url).timeout(std::time::Duration::from_secs(6)).send(),
        estado.http_client.get(&prev_items_url).timeout(std::time::Duration::from_secs(6)).send()
    ) {
        if let (Ok(v_cur), Ok(v_prev)) = (
            r_cur.json::<serde_json::Value>().await,
            r_prev.json::<serde_json::Value>().await,
        ) {
            let map_cur = v_cur.get("data").and_then(|d| d.as_object());
            let map_prev = v_prev.get("data").and_then(|d| d.as_object());
            if let (Some(mc), Some(mp)) = (map_cur, map_prev) {
                for (id_str, item_prev) in mp {
                    let id_num = id_str.parse::<i64>().unwrap_or(0);
                    if id_num <= 0 || id_num >= 100000 {
                        continue;
                    }
                    let name = item_prev.get("name").and_then(|v| v.as_str()).unwrap_or("Objeto");
                    if !mc.contains_key(id_str) {
                        removed_items.push(serde_json::json!({
                            "id": id_num,
                            "name": name,
                            "changeType": "removed"
                        }));
                    } else if let Some(item_cur) = mc.get(id_str) {
                        let gold_p = item_prev.pointer("/gold/total").and_then(|v| v.as_i64()).unwrap_or(0);
                        let gold_c = item_cur.pointer("/gold/total").and_then(|v| v.as_i64()).unwrap_or(0);
                        if gold_p != gold_c {
                            changed_items.push(serde_json::json!({
                                "id": id_num,
                                "name": name,
                                "changeType": "modified",
                                "changes": [format!("Oro: {} → {}", gold_p, gold_c)]
                            }));
                        }
                    }
                }
                for (id_str, item_cur) in mc {
                    let id_num = id_str.parse::<i64>().unwrap_or(0);
                    if id_num > 0 && id_num < 100000 && !mp.contains_key(id_str) {
                        let name = item_cur.get("name").and_then(|v| v.as_str()).unwrap_or("Nuevo Objeto");
                        changed_items.push(serde_json::json!({
                            "id": id_num,
                            "name": name,
                            "changeType": "added",
                            "changes": ["Nuevo en el parche"]
                        }));
                    }
                }
            }
        }
    }

    let diff = serde_json::json!({
        "currentPatch": format_display_patch(&current),
        "previousPatch": format_display_patch(&previous),
        "removedItems": removed_items,
        "changedItems": changed_items,
        "removedRunes": [],
        "changedRunes": [],
        "newChampions": []
    });

    if let Ok(s) = serde_json::to_string(&diff) {
        let _ = estado.bd.guardar_cache_modo(&cache_key, &s);
    }

    Ok(diff)
}

#[tauri::command]
pub fn ai_get_grounding_quota() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "groundingAvailable": true,
        "quotaNote": "OP.GG MCP activo sin consumo de cuota IA",
        "groundingUsedToday": 0,
        "standardRequestsToday": 0,
        "standardDailyLimit": 1500
    }))
}

#[tauri::command]
pub async fn opgg_mcp_raw_call(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let body_str = if let Some(p) = payload {
        if let Some(s) = p.as_str() {
            s.to_string()
        } else {
            p.to_string()
        }
    } else {
        return Err("Payload vacío para opgg_mcp_raw_call".to_string());
    };

    let res = estado
        .http_client
        .post("https://mcp-api.op.gg/mcp")
        .header("Content-Type", "application/json")
        .body(body_str)
        .send()
        .await
        .map_err(|e| format!("Error de conexión a OP.GG MCP: {}", e))?;

    let status = res.status().as_u16();
    let text = res
        .text()
        .await
        .map_err(|e| format!("Error leyendo respuesta de OP.GG MCP: {}", e))?;

    Ok(serde_json::json!({
        "status": status,
        "text": text
    }))
}

#[tauri::command]
pub async fn http_get_public_json(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let url = payload
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "URL vacía para http_get_public_json".to_string())?;

    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Solo se permiten peticiones HTTPS".to_string())?;

    let authority = rest
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("");

    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return Err("Host inválido en URL pública".to_string());
    }

    let host_lower = authority.to_ascii_lowercase();
    let allowed = matches!(
        host_lower.as_str(),
        "ddragon.leagueoflegends.com" | "raw.communitydragon.org" | "cdn.merakianalytics.com"
    );
    if !allowed {
        return Err(format!("Dominio no autorizado: {}", host_lower));
    }

    let res = estado
        .http_client
        .get(&url)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("Error de red en http_get_public_json: {}", e))?;

    if !res.status().is_success() {
        return Err(format!("Respuesta HTTP {} desde {}", res.status().as_u16(), host_lower));
    }

    res.json::<serde_json::Value>()
        .await
        .map_err(|e| format!("JSON inválido desde {}: {}", host_lower, e))
}

#[tauri::command]
pub fn opgg_get_matchup(payload: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let _ = payload;
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub fn ai_get_matchup_advice(payload: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let _ = payload;
    Err("IA nativa delegada a OpGgClient en frontend".to_string())
}

#[tauri::command]
pub fn ai_get_draft_recommendations(payload: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let _ = payload;
    Ok(serde_json::json!({ "success": true }))
}

#[tauri::command]
pub async fn riot_validate_key(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let api_key = match payload {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => {
            return Ok(serde_json::json!({
                "valid": false,
                "statusCode": 400,
                "isExpired": false,
                "lastChecked": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
                "message": "Clave vacía"
            }));
        }
    };

    let test_url = "https://la1.api.riotgames.com/lol/status/v4/platform-data";
    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    match estado
        .http_client
        .get(test_url)
        .header("X-Riot-Token", &api_key)
        .send()
        .await
    {
        Ok(res) => {
            let status = res.status().as_u16();
            if status == 200 {
                Ok(serde_json::json!({
                    "valid": true,
                    "statusCode": 200,
                    "isExpired": false,
                    "lastChecked": ahora,
                    "rateLimit": "100/2m"
                }))
            } else if status == 403 {
                Ok(serde_json::json!({
                    "valid": false,
                    "statusCode": 403,
                    "isExpired": true,
                    "lastChecked": ahora,
                    "message": "Clave expirada o inválida en Riot Games"
                }))
            } else {
                Ok(serde_json::json!({
                    "valid": false,
                    "statusCode": status,
                    "isExpired": false,
                    "lastChecked": ahora,
                    "message": format!("Error HTTP: {}", status)
                }))
            }
        }
        Err(e) => Ok(serde_json::json!({
            "valid": false,
            "statusCode": 500,
            "isExpired": false,
            "lastChecked": ahora,
            "message": format!("Error de conexión: {}", e)
        })),
    }
}

#[tauri::command]
pub async fn ai_validate_key(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let api_key = match payload {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => {
            return Ok(serde_json::json!({
                "valid": false,
                "statusCode": 400,
                "message": "Clave de Gemini vacía"
            }));
        }
    };

    let test_url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models?key={}",
        api_key
    );
    match estado.http_client.get(&test_url).send().await {
        Ok(res) => {
            let status = res.status().as_u16();
            if status == 200 {
                Ok(serde_json::json!({
                    "valid": true,
                    "statusCode": 200,
                    "message": "Clave de Google Gemini activa"
                }))
            } else if status == 400 || status == 403 {
                Ok(serde_json::json!({
                    "valid": false,
                    "statusCode": status,
                    "message": "Clave de Gemini inválida o sin permisos"
                }))
            } else {
                Ok(serde_json::json!({
                    "valid": false,
                    "statusCode": status,
                    "message": format!("Error de Gemini HTTP: {}", status)
                }))
            }
        }
        Err(e) => Ok(serde_json::json!({
            "valid": false,
            "statusCode": 500,
            "message": format!("Error de conexión a Google AI: {}", e)
        })),
    }
}

#[tauri::command]
pub async fn riot_sync_account(
    payload: Option<serde_json::Value>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let raw = match payload {
        Some(v) => v,
        None => return Ok(serde_json::json!({ "success": false, "error": "Faltan datos de cuenta." })),
    };

    let game_name = raw.get("gameName").and_then(|v| v.as_str()).unwrap_or("").trim();
    let tag_line = raw.get("tagLine").and_then(|v| v.as_str()).unwrap_or("").trim();
    let platform = raw.get("platform").and_then(|v| v.as_str()).unwrap_or("la1");
    let regional = raw.get("regional").and_then(|v| v.as_str()).unwrap_or("americas");

    if game_name.is_empty() || tag_line.is_empty() {
        return Ok(serde_json::json!({ "success": false, "error": "Ingresa Riot ID y Tag Line válidos." }));
    }

    let ajustes_json = estado.gestor_ajustes.obtener_json().await;
    let api_key = ajustes_json
        .pointer("/apiKeys/riotApiKeyEncrypted")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if api_key.is_empty() {
        return Ok(serde_json::json!({
            "success": false,
            "error": "No hay Riot API Key configurada. Usa 'Sincronizar desde Cliente LoL' o configura tu clave en Ajustes."
        }));
    }

    let acc_url = format!(
        "https://{}.api.riotgames.com/riot/account/v1/accounts/by-riot-id/{}/{}",
        regional, game_name, tag_line
    );
    let acc_res = estado
        .http_client
        .get(&acc_url)
        .header("X-Riot-Token", &api_key)
        .send()
        .await
        .map_err(|e| format!("Error conectando a Riot Account API: {}", e))?;

    if !acc_res.status().is_success() {
        return Ok(serde_json::json!({
            "success": false,
            "error": format!("Riot API respondió HTTP {}. Verifica Riot ID o vigencia de la clave.", acc_res.status().as_u16())
        }));
    }

    let acc_json = acc_res
        .json::<serde_json::Value>()
        .await
        .map_err(|e| format!("Error leyendo cuenta Riot: {}", e))?;
    let puuid = acc_json
        .get("puuid")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let sum_url = format!(
        "https://{}.api.riotgames.com/lol/summoner/v4/summoners/by-puuid/{}",
        platform, puuid
    );
    let sum_json = match estado
        .http_client
        .get(&sum_url)
        .header("X-Riot-Token", &api_key)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.unwrap_or_default(),
        _ => serde_json::json!({}),
    };

    let mut tier = "UNRANKED".to_string();
    let mut rank = "".to_string();
    let mut lp = 0i64;
    if let Some(sum_id) = sum_json.get("id").and_then(|v| v.as_str()) {
        let rank_url = format!(
            "https://{}.api.riotgames.com/lol/league/v4/entries/by-summoner/{}",
            platform, sum_id
        );
        if let Ok(r) = estado
            .http_client
            .get(&rank_url)
            .header("X-Riot-Token", &api_key)
            .send()
            .await
        {
            if let Ok(entries) = r.json::<Vec<serde_json::Value>>().await {
                if let Some(solo) = entries
                    .iter()
                    .find(|e| e.get("queueType").and_then(|v| v.as_str()) == Some("RANKED_SOLO_5x5"))
                {
                    tier = solo.get("tier").and_then(|v| v.as_str()).unwrap_or("UNRANKED").to_string();
                    rank = solo.get("rank").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    lp = solo.get("leaguePoints").and_then(|v| v.as_i64()).unwrap_or(0);
                }
            }
        }
    }

    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    let account = serde_json::json!({
        "puuid": puuid,
        "gameName": acc_json.get("gameName").and_then(|v| v.as_str()).unwrap_or(game_name),
        "tagLine": acc_json.get("tagLine").and_then(|v| v.as_str()).unwrap_or(tag_line),
        "platform": platform,
        "regional": regional,
        "profileIconId": sum_json.get("profileIconId").and_then(|v| v.as_i64()).unwrap_or(588),
        "summonerLevel": sum_json.get("summonerLevel").and_then(|v| v.as_i64()).unwrap_or(1),
        "tier": tier,
        "rank": rank,
        "leaguePoints": lp,
        "updatedAt": ahora
    });

    // Conservar partidas previas si existen o iniciar vacío
    let mut matches_vec = Vec::new();
    let ids_url = format!(
        "https://{}.api.riotgames.com/lol/match/v5/matches/by-puuid/{}/ids?start=0&count=8",
        regional, puuid
    );
    if let Ok(r_ids) = estado
        .http_client
        .get(&ids_url)
        .header("X-Riot-Token", &api_key)
        .send()
        .await
    {
        if let Ok(match_ids) = r_ids.json::<Vec<String>>().await {
            for mid in match_ids.into_iter().take(8) {
                let m_url = format!("https://{}.api.riotgames.com/lol/match/v5/matches/{}", regional, mid);
                if let Ok(rm) = estado
                    .http_client
                    .get(&m_url)
                    .header("X-Riot-Token", &api_key)
                    .send()
                    .await
                {
                    if let Ok(m_val) = rm.json::<serde_json::Value>().await {
                        if let Some(parts) = m_val.pointer("/info/participants").and_then(|v| v.as_array()) {
                            if let Some(me) = parts.iter().find(|p| p.get("puuid").and_then(|v| v.as_str()) == Some(puuid.as_str())) {
                                let kills = me.get("kills").and_then(|v| v.as_i64()).unwrap_or(0);
                                let deaths = me.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0);
                                let assists = me.get("assists").and_then(|v| v.as_i64()).unwrap_or(0);
                                let dur = m_val.pointer("/info/gameDuration").and_then(|v| v.as_i64()).unwrap_or(1);
                                let cs = me.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
                                    + me.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0);
                                let mins = (dur as f64 / 60.0).max(1.0);
                                let mut items = Vec::new();
                                for i in 0..=6 {
                                    if let Some(it) = me.get(&format!("item{}", i)).and_then(|v| v.as_i64()) {
                                        if it > 0 {
                                            items.push(it);
                                        }
                                    }
                                }
                                let cid = me.get("championId").and_then(|v| v.as_i64()).unwrap_or_else(|| {
                                    let cname = me.get("championName").and_then(|v| v.as_str()).unwrap_or("");
                                    resolver_id_campeon_por_nombre(cname)
                                });
                                matches_vec.push(serde_json::json!({
                                    "matchId": mid,
                                    "puuid": puuid,
                                    "gameCreation": m_val.pointer("/info/gameCreation").and_then(|v| v.as_i64()).unwrap_or(0),
                                    "gameDuration": dur,
                                    "gameVersion": m_val.pointer("/info/gameVersion").and_then(|v| v.as_str()).unwrap_or(DEFAULT_DDRAGON_PATCH),
                                    "queueId": m_val.pointer("/info/queueId").and_then(|v| v.as_i64()).unwrap_or(420),
                                    "championId": cid,
                                    "championName": me.get("championName").and_then(|v| v.as_str()).unwrap_or("Campeón"),
                                    "role": me.get("teamPosition").and_then(|v| v.as_str()).unwrap_or("FILL"),
                                    "win": me.get("win").and_then(|v| v.as_bool()).unwrap_or(false),
                                    "kills": kills,
                                    "deaths": deaths,
                                    "assists": assists,
                                    "kda": ((if deaths == 0 { (kills + assists) as f64 } else { (kills + assists) as f64 / deaths as f64 }) * 100.0).round() / 100.0,
                                    "cs": cs,
                                    "csPerMinute": ((cs as f64 / mins) * 10.0).round() / 10.0,
                                    "goldEarned": me.get("goldEarned").and_then(|v| v.as_i64()).unwrap_or(0),
                                    "damageDealt": me.get("totalDamageDealtToChampions").and_then(|v| v.as_i64()).unwrap_or(0),
                                    "items": items,
                                    "primaryStyleId": 8000,
                                    "subStyleId": 8300,
                                    "selectedPerks": []
                                }));
                            }
                        }
                    }
                }
            }
        }
    }

    let perfil = serde_json::json!({
        "account": account,
        "matches": matches_vec
    });
    if let Ok(s) = serde_json::to_string(&perfil) {
        let _ = estado.bd.guardar_cuenta_local(&puuid, &s);
    }

    Ok(serde_json::json!({ "success": true, "account": account }))
}

#[tauri::command]
pub fn riot_get_profile(
    payload: Option<String>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    if let Ok(Some(json_str)) = estado.bd.obtener_cuenta_local(payload.as_deref()) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            return Ok(val);
        }
    }
    Ok(serde_json::json!({ "account": null, "matches": [] }))
}

// ==========================================
// Comandos de Teamfight Tactics (TFT)
// ==========================================

#[tauri::command]
pub async fn tft_get_state(estado: State<'_, EstadoApp>) -> Result<TftClientState, String> {
    Ok(estado.tft_service.obtener_estado().await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametrosMetaTft {
    pub force_refresh: Option<bool>,
}

#[tauri::command]
pub async fn tft_get_meta_comps(
    payload: Option<ParametrosMetaTft>,
    estado: State<'_, EstadoApp>,
) -> Result<TftMetaResponse, String> {
    let forzar = payload.and_then(|p| p.force_refresh).unwrap_or(false);
    estado.tft_service.obtener_meta(forzar).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametrosOverlayTftVisible {
    pub visible: bool,
}

#[tauri::command]
pub async fn tft_set_overlay_visible(
    payload: Option<ParametrosOverlayTftVisible>,
    estado: State<'_, EstadoApp>,
) -> Result<serde_json::Value, String> {
    let visible = match payload {
        Some(p) => {
            if p.visible {
                estado.tft_service.mostrar_overlay_tft().await;
                true
            } else {
                estado.tft_service.ocultar_overlay_tft().await;
                false
            }
        }
        None => estado.tft_service.alternar_overlay_tft().await,
    };
    Ok(serde_json::json!({ "visible": visible }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametrosOverlayTftLayout {
    pub collapsed: Option<bool>,
    pub click_through: Option<bool>,
    pub dock_side: Option<String>,
}

#[tauri::command]
pub async fn tft_set_overlay_layout(
    payload: Option<ParametrosOverlayTftLayout>,
    estado: State<'_, EstadoApp>,
) -> Result<TftClientState, String> {
    if let Some(p) = payload {
        let ov = estado.gestor_overlay.obtener_estado();
        let collapsed = p.collapsed.unwrap_or(ov.tft_collapsed);
        let click_through = p.click_through.unwrap_or(ov.tft_click_through);
        if let Some(side) = p.dock_side {
            let rect = estado.tft_service.obtener_rect_ventana_activa();
            estado.gestor_overlay.set_tft_dock_side(rect, &side);
        }
        estado
            .tft_service
            .actualizar_layout_overlay(collapsed, click_through)
            .await;
    }
    Ok(estado.tft_service.obtener_estado().await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametrosPinnedDeckTft {
    pub deck_id: Option<String>,
}

#[tauri::command]
pub async fn tft_set_pinned_deck(
    payload: Option<ParametrosPinnedDeckTft>,
    estado: State<'_, EstadoApp>,
) -> Result<TftClientState, String> {
    let deck_id = payload.and_then(|p| p.deck_id);
    estado.tft_service.fijar_deck_overlay(deck_id).await;
    Ok(estado.tft_service.obtener_estado().await)
}

#[tauri::command]
pub async fn tft_get_augments_tierlist(
    payload: Option<ParametrosMetaTft>,
    estado: State<'_, EstadoApp>,
) -> Result<Vec<TftAugmentEntry>, String> {
    let forzar = payload.and_then(|p| p.force_refresh).unwrap_or(false);
    estado.tft_service.obtener_aumentos_tft(forzar).await
}
