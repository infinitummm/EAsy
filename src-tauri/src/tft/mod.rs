/**
 * src-tauri/src/tft/mod.rs
 * Integración nativa ultraligera de Teamfight Tactics (TFT) para EAsy.
 *
 * - Detecta el nuevo cliente independiente de TFT (`TFTClient-Win64-Shipping.exe` / `TFTClient.exe`)
 *   mediante Win32 `CreateToolhelp32Snapshot` (0% PowerShell, ~0% CPU).
 * - También reconoce partidas TFT lanzadas desde el cliente tradicional de LoL (LCU).
 * - Observa de forma incremental `%LOCALAPPDATA%\TFT\Saved\Logs\TFT.log` SOLO mientras
 *   el cliente independiente de TFT está abierto para detectar Lobby / ReadyCheck (AFK_CHECK) / InGame.
 * - Auto-Accept seguro para el cliente independiente: espera el delay configurado, localiza el botón
 *   "ACEPTAR"/"ACCEPT" mediante un único escaneo Windows OCR (con respaldo geométrico proporcional)
 *   y envía un clic estándar Win32 `SendInput` (cero inyección, cero lectura de memoria).
 */

pub mod augments;
pub mod meta;

pub use augments::{
    construir_catalogo_ocr_tft, mapear_tier_tft_s_a_b, obtener_catalogo_aumentos_tft,
    TftAugmentEntry,
};
pub use meta::{
    obtener_meta_tft, TftDeckItem, TftDeckTrait, TftDeckUnit, TftMetaDeck, TftMetaResponse,
    TftStageBoard,
};

use crate::bd::AlmacenamientoBd;
use crate::lcu::registro::registrar_automatizacion;
use crate::modos::servicio_aumentos_modo::{AumentoCatalogo, InfoAumento};
use crate::ocr::detector_aumentos_pantalla::escanear_tres_cartas_en_pantalla;
use crate::ocr::detector_panel_aumentos::{
    calcular_caja_16_a_9, calcular_firma_banda_titulo, detectar_panel_cartas_en_imagen,
};
use crate::overlay::GestorOverlay;
use crate::servicios::GestorAjustes;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TftClientState {
    pub detected: bool,
    pub source: String, // "standalone" | "lcu" | "none"
    pub phase: String,  // "Offline" | "Lobby" | "ReadyCheck" | "InGame"
    pub queue_id: Option<i64>,
    pub auto_accept_enabled: bool,
    pub last_action: String,
    pub last_action_timestamp: Option<u64>,
    pub overlay_visible: bool,
    pub overlay_collapsed: bool,
    pub overlay_click_through: bool,
    pub pinned_deck_id: Option<String>,
}

impl Default for TftClientState {
    fn default() -> Self {
        Self {
            detected: false,
            source: "none".to_string(),
            phase: "Offline".to_string(),
            queue_id: None,
            auto_accept_enabled: true,
            last_action: "Esperando cliente de TFT".to_string(),
            last_action_timestamp: None,
            overlay_visible: false,
            overlay_collapsed: false,
            overlay_click_through: false,
            pinned_deck_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventoLogTft {
    QueueSelected(i64),
    AfkCheckStarted(Option<i64>),
    MatchAccepted,
    EnteredGameplay,
    ReturnedToLobby,
}

#[derive(Debug, Clone, Copy)]
pub struct VentanaTftRect {
    pub hwnd_raw: isize,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

fn ahora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn extraer_numero_entre(texto: &str, prefijo: &str, sufijo: char) -> Option<i64> {
    let idx = texto.find(prefijo)?;
    let resto = &texto[idx + prefijo.len()..];
    let fin = resto.find(sufijo).unwrap_or(resto.len());
    resto[..fin].trim().parse::<i64>().ok()
}

/// Parsea una línea del log oficial `%LOCALAPPDATA%\TFT\Saved\Logs\TFT.log` del cliente Unreal de TFT.
pub fn parsear_linea_log_tft(line: &str) -> Option<EventoLogTft> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.contains("Match accepted successfully")
        || (trimmed.contains("TFTLobbySubsystem") && trimmed.contains("Accepted match"))
        || trimmed.contains("\"afkReady\":true")
    {
        return Some(EventoLogTft::MatchAccepted);
    }

    if trimmed.contains("Match found, showing AFK Check Modal")
        || trimmed.contains("Event[AFK_CHECK] received")
        || (trimmed.contains("\"phaseName\":\"AFK_CHECK\"") && !trimmed.contains("\"afkReady\":true"))
    {
        let qid = extraer_numero_entre(trimmed, "\"queueId\":", ',');
        return Some(EventoLogTft::AfkCheckStarted(qid));
    }

    if trimmed.contains("updated phase from Idle to Gameplay")
        || trimmed.contains("GameMode[Match]")
        || trimmed.contains("Loading gameplay")
    {
        return Some(EventoLogTft::EnteredGameplay);
    }

    if trimmed.contains("updated phase from Gameplay to Idle")
        || trimmed.contains("Loading lobby")
        || (trimmed.contains("BP_Mode_Frontend") && trimmed.contains("GameMode"))
    {
        return Some(EventoLogTft::ReturnedToLobby);
    }

    if trimmed.contains("Setting ActiveQueueId=[") {
        if let Some(qid) = extraer_numero_entre(trimmed, "Setting ActiveQueueId=[", ']') {
            return Some(EventoLogTft::QueueSelected(qid));
        }
    }

    None
}

fn ruta_log_tft_standalone() -> Option<PathBuf> {
    let local_app_data = std::env::var("LOCALAPPDATA").ok()?;
    let mut p = PathBuf::from(local_app_data);
    p.push("TFT");
    p.push("Saved");
    p.push("Logs");
    p.push("TFT.log");
    Some(p)
}

/// Detecta sin lanzar PowerShell si el cliente independiente de TFT está ejecutándose en Windows.
/// Prioriza `TFTClient-Win64-Shipping.exe` (proceso real Unreal) y luego `TFTClient.exe`.
#[cfg(windows)]
pub fn detectar_proceso_tft_standalone() -> Option<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut shipping_pid: Option<u32> = None;
        let mut launcher_pid: Option<u32> = None;

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if exe_name.eq_ignore_ascii_case("TFTClient-Win64-Shipping.exe") {
                    shipping_pid = Some(entry.th32ProcessID);
                    break;
                } else if exe_name.eq_ignore_ascii_case("TFTClient.exe") {
                    launcher_pid = Some(entry.th32ProcessID);
                }

                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
        shipping_pid.or(launcher_pid)
    }
}

#[cfg(not(windows))]
pub fn detectar_proceso_tft_standalone() -> Option<u32> {
    None
}

/// Obtiene el rectángulo físico del área cliente de la ventana visible principal del cliente TFT.
#[cfg(windows)]
pub fn obtener_rect_ventana_tft(target_pid: u32) -> Option<VentanaTftRect> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClientRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    struct BusquedaCtx {
        target_pid: u32,
        mejor: Option<VentanaTftRect>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut BusquedaCtx);
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != ctx.target_pid {
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_err() {
            return BOOL(1);
        }
        let w = (rect.right - rect.left).max(0) as u32;
        let h = (rect.bottom - rect.top).max(0) as u32;
        if w < 400 || h < 300 {
            return BOOL(1);
        }
        let mut pt = POINT {
            x: rect.left,
            y: rect.top,
        };
        if !ClientToScreen(hwnd, &mut pt).as_bool() {
            return BOOL(1);
        }

        let area_nueva = (w as u64) * (h as u64);
        let area_prev = ctx
            .mejor
            .map(|m| (m.width as u64) * (m.height as u64))
            .unwrap_or(0);
        if area_nueva > area_prev {
            ctx.mejor = Some(VentanaTftRect {
                hwnd_raw: hwnd.0 as isize,
                x: pt.x,
                y: pt.y,
                width: w,
                height: h,
            });
        }
        BOOL(1)
    }

    unsafe {
        let mut ctx = BusquedaCtx {
            target_pid,
            mejor: None,
        };
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut BusquedaCtx as isize));
        ctx.mejor
    }
}

#[cfg(not(windows))]
pub fn obtener_rect_ventana_tft(_target_pid: u32) -> Option<VentanaTftRect> {
    None
}

/// Respaldo para encontrar la ventana de partida cuando TFT corre dentro del cliente clásico de LoL.
#[cfg(windows)]
fn obtener_rect_ventana_lol_tft() -> Option<VentanaTftRect> {
    use windows::core::w;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetClientRect, IsIconic};

    unsafe {
        let hwnd = FindWindowW(None, w!("League of Legends (TM) Client"))
            .or_else(|_| FindWindowW(None, w!("Teamfight Tactics")))
            .ok()?;
        if hwnd.0.is_null() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).ok()?;
        let w = (rect.right - rect.left).max(0) as u32;
        let h = (rect.bottom - rect.top).max(0) as u32;
        if w < 400 || h < 300 {
            return None;
        }
        let mut pt = POINT {
            x: rect.left,
            y: rect.top,
        };
        if !ClientToScreen(hwnd, &mut pt).as_bool() {
            return None;
        }
        Some(VentanaTftRect {
            hwnd_raw: hwnd.0 as isize,
            x: pt.x,
            y: pt.y,
            width: w,
            height: h,
        })
    }
}

#[cfg(not(windows))]
fn obtener_rect_ventana_lol_tft() -> Option<VentanaTftRect> {
    None
}

/// Localiza las coordenadas de pantalla del botón "ACEPTAR"/"ACCEPT" del modal AFK Check
/// en el cliente independiente de TFT usando un único escaneo Windows OCR (con respaldo geométrico).
#[cfg(windows)]
fn localizar_boton_aceptar_tft(rect: VentanaTftRect) -> (i32, i32, bool) {
    // Respaldo geométrico calibrado para el modal AFK Check del cliente Unreal de TFT (16:9 / ultrawide)
    let fallback_x = rect.x + (rect.width as f32 * 0.50).round() as i32;
    let fallback_y = rect.y + (rect.height as f32 * 0.695).round() as i32;

    let roi_x_rel = (rect.width as f32 * 0.22).round() as u32;
    let roi_y_rel = (rect.height as f32 * 0.42).round() as u32;
    let roi_w = (rect.width as f32 * 0.56).round() as u32;
    let roi_h = (rect.height as f32 * 0.44).round() as u32;

    let roi_screen_x = rect.x + roi_x_rel as i32;
    let roi_screen_y = rect.y + roi_y_rel as i32;

    let captured = xcap::Monitor::from_point(
        rect.x + (rect.width as i32 / 2),
        rect.y + (rect.height as i32 / 2),
    )
    .ok()
    .and_then(|mon| {
        let mon_x = mon.x().unwrap_or(0);
        let mon_y = mon.y().unwrap_or(0);
        let mon_w = mon.width().unwrap_or(rect.width).max(1);
        let mon_h = mon.height().unwrap_or(rect.height).max(1);
        let rel_x = (roi_screen_x - mon_x).max(0) as u32;
        let rel_y = (roi_screen_y - mon_y).max(0) as u32;
        let cap_w = roi_w.min(mon_w.saturating_sub(rel_x));
        let cap_h = roi_h.min(mon_h.saturating_sub(rel_y));
        if cap_w >= 80 && cap_h >= 60 {
            mon.capture_region(rel_x, rel_y, cap_w, cap_h).ok()
        } else {
            None
        }
    });

    if let Some(img) = captured {
        if let Ok(lineas) =
            crate::ocr::detector_aumentos_pantalla::reconocer_lineas_windows_ocr(&img)
        {
            for l in &lineas {
                let norm = l.text.trim().to_uppercase();
                let es_aceptar = norm == "ACCEPT"
                    || norm == "ACEPTAR"
                    || norm == "ACEITAR"
                    || norm == "ACCEPTER"
                    || norm == "AKZEPTIEREN"
                    || norm == "ACCETTA"
                    || norm.contains("ACEPTAR")
                    || norm.contains("ACCEPT");
                let es_rechazar = norm.contains("DECLINE") || norm.contains("RECHAZAR");
                if es_aceptar && !es_rechazar {
                    let bx = roi_screen_x + (l.x * img.width() as f32).round() as i32;
                    let by = roi_screen_y + (l.y * img.height() as f32).round() as i32;
                    return (bx, by, true);
                }
            }
        }
    }

    (fallback_x, fallback_y, false)
}

#[cfg(not(windows))]
fn localizar_boton_aceptar_tft(rect: VentanaTftRect) -> (i32, i32, bool) {
    (
        rect.x + (rect.width as f32 * 0.50).round() as i32,
        rect.y + (rect.height as f32 * 0.695).round() as i32,
        false,
    )
}

/// Envía un clic izquierdo estándar del sistema operativo sobre la ventana TFT (compatible con multimonitor).
#[cfg(windows)]
fn enviar_clic_os_en_ventana(hwnd_raw: isize, screen_x: i32, screen_y: i32) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SetForegroundWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    unsafe {
        if hwnd_raw != 0 {
            let _ = SetForegroundWindow(HWND(hwnd_raw as _));
        }

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let norm_x = (((screen_x - vx) as f64 * 65535.0) / (vw - 1).max(1) as f64)
            .round()
            .clamp(0.0, 65535.0) as i32;
        let norm_y = (((screen_y - vy) as f64 * 65535.0) / (vh - 1).max(1) as f64)
            .round()
            .clamp(0.0, 65535.0) as i32;

        let make_mouse = |flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: norm_x,
                    dy: norm_y,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };

        let move_flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        let inputs = [
            make_mouse(move_flags),
            make_mouse(move_flags | MOUSEEVENTF_LEFTDOWN),
            make_mouse(move_flags | MOUSEEVENTF_LEFTUP),
        ];

        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == inputs.len() as u32
    }
}

#[cfg(not(windows))]
fn enviar_clic_os_en_ventana(_hwnd_raw: isize, _screen_x: i32, _screen_y: i32) -> bool {
    false
}

#[derive(Clone)]
pub struct TftService {
    bd: AlmacenamientoBd,
    http_client: reqwest::Client,
    gestor_ajustes: Arc<GestorAjustes>,
    gestor_overlay: GestorOverlay,
    app_handle: AppHandle,
    estado: Arc<RwLock<TftClientState>>,
    lcu_tft_activo: Arc<AtomicBool>,
    lcu_tft_en_partida: Arc<AtomicBool>,
    afk_seq: Arc<AtomicU64>,
    afk_accepted_flag: Arc<AtomicBool>,
    standalone_pid: Arc<AtomicU64>,
    aumentos_ocr: Arc<RwLock<Option<(Arc<Vec<AumentoCatalogo>>, Arc<Vec<InfoAumento>>)>>>,
}

impl TftService {
    pub fn nuevo(
        bd: AlmacenamientoBd,
        http_client: reqwest::Client,
        gestor_ajustes: Arc<GestorAjustes>,
        gestor_overlay: GestorOverlay,
        app_handle: AppHandle,
    ) -> Self {
        Self {
            bd,
            http_client,
            gestor_ajustes,
            gestor_overlay,
            app_handle,
            estado: Arc::new(RwLock::new(TftClientState::default())),
            lcu_tft_activo: Arc::new(AtomicBool::new(false)),
            lcu_tft_en_partida: Arc::new(AtomicBool::new(false)),
            afk_seq: Arc::new(AtomicU64::new(0)),
            afk_accepted_flag: Arc::new(AtomicBool::new(false)),
            standalone_pid: Arc::new(AtomicU64::new(0)),
            aumentos_ocr: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn obtener_estado(&self) -> TftClientState {
        let mut st = self.estado.read().await.clone();
        let ov = self.gestor_overlay.obtener_estado();
        let ajustes = self.gestor_ajustes.obtener().await;
        st.auto_accept_enabled = ajustes.auto_accept.enabled;
        st.overlay_visible = ov.visible && ov.mode == "tft";
        st.overlay_collapsed = ov.tft_collapsed;
        st.overlay_click_through = ov.tft_click_through;
        st.pinned_deck_id = ov.tft_pinned_deck_id;
        st
    }

    pub async fn obtener_meta(&self, forzar: bool) -> Result<TftMetaResponse, String> {
        obtener_meta_tft(&self.http_client, &self.bd, forzar).await
    }

    pub async fn obtener_aumentos_tft(&self, forzar: bool) -> Result<Vec<TftAugmentEntry>, String> {
        let decks = self
            .obtener_meta(false)
            .await
            .map(|m| m.decks)
            .unwrap_or_default();
        let entries = obtener_catalogo_aumentos_tft(&self.http_client, &self.bd, &decks, forzar).await?;
        let (cat, stats) = construir_catalogo_ocr_tft(&entries);
        *self.aumentos_ocr.write().await = Some((Arc::new(cat), Arc::new(stats)));
        Ok(entries)
    }

    async fn asegurar_catalogo_ocr_tft(
        &self,
    ) -> Option<(Arc<Vec<AumentoCatalogo>>, Arc<Vec<InfoAumento>>)> {
        if let Some(pair) = self.aumentos_ocr.read().await.clone() {
            if !pair.0.is_empty() {
                return Some(pair);
            }
        }
        if self.obtener_aumentos_tft(false).await.is_ok() {
            return self.aumentos_ocr.read().await.clone();
        }
        None
    }

    pub async fn emitir_estado(&self) {
        let st = self.obtener_estado().await;
        let _ = self.app_handle.emit("tft:state-changed", &st);
    }

    pub async fn esta_tft_activo(&self) -> bool {
        self.estado.read().await.detected
    }

    pub fn obtener_rect_ventana_activa(&self) -> Option<(i32, i32, u32, u32)> {
        let pid = self.standalone_pid.load(Ordering::Relaxed) as u32;
        if pid > 0 {
            if let Some(r) = obtener_rect_ventana_tft(pid) {
                return Some((r.x, r.y, r.width, r.height));
            }
        }
        if self.lcu_tft_activo.load(Ordering::Relaxed) {
            if let Some(r) = obtener_rect_ventana_lol_tft() {
                return Some((r.x, r.y, r.width, r.height));
            }
        }
        None
    }

    /// Llamado desde el bucle LCU cuando se detecta o abandona una cola/partida TFT en el cliente clásico de LoL.
    pub async fn actualizar_desde_lcu(&self, es_tft: bool, gameflow: &str) {
        let prev_lcu = self.lcu_tft_activo.swap(es_tft, Ordering::SeqCst);
        let en_partida = es_tft && matches!(gameflow, "InProgress" | "GameStart" | "Reconnect");
        let prev_in_game = self.lcu_tft_en_partida.swap(en_partida, Ordering::SeqCst);

        // Si el cliente standalone está abierto, él manda sobre el estado primario
        if self.standalone_pid.load(Ordering::Relaxed) > 0 {
            return;
        }

        let nueva_fase = if !es_tft {
            "Offline"
        } else if en_partida {
            "InGame"
        } else if gameflow == "ReadyCheck" {
            "ReadyCheck"
        } else {
            "Lobby"
        };

        let mut cambio = false;
        {
            let mut st = self.estado.write().await;
            if st.detected != es_tft || st.phase != nueva_fase || st.source != (if es_tft { "lcu" } else { "none" }) {
                st.detected = es_tft;
                st.source = if es_tft { "lcu".to_string() } else { "none".to_string() };
                st.phase = nueva_fase.to_string();
                st.last_action = if es_tft {
                    format!("TFT detectado en cliente LoL ({})", nueva_fase)
                } else {
                    "Esperando cliente de TFT".to_string()
                };
                st.last_action_timestamp = Some(ahora_ms());
                cambio = true;
            }
        }

        if cambio {
            self.emitir_estado().await;
        }

        // Mostrar automáticamente el overlay de compos TFT al entrar en partida LCU TFT
        if en_partida && !prev_in_game {
            let ajustes = self.gestor_ajustes.obtener().await;
            if ajustes.overlay_enabled {
                let rect = self.obtener_rect_ventana_activa();
                self.gestor_overlay.mostrar_tft_docked(rect, false, false);
                self.emitir_estado().await;
            }
        } else if !es_tft && prev_lcu {
            if self.gestor_overlay.obtener_estado().mode == "tft" {
                self.gestor_overlay.hide();
                self.emitir_estado().await;
            }
        }
    }

    pub async fn mostrar_overlay_tft(&self) {
        let ov = self.gestor_overlay.obtener_estado();
        let rect = self.obtener_rect_ventana_activa();
        self.gestor_overlay
            .mostrar_tft_docked(rect, ov.tft_collapsed, ov.tft_click_through);
        self.emitir_estado().await;
    }

    pub async fn ocultar_overlay_tft(&self) {
        if self.gestor_overlay.obtener_estado().mode == "tft" {
            self.gestor_overlay.hide();
        }
        self.emitir_estado().await;
    }

    pub async fn alternar_overlay_tft(&self) -> bool {
        let ov = self.gestor_overlay.obtener_estado();
        if ov.visible && ov.mode == "tft" {
            self.ocultar_overlay_tft().await;
            false
        } else {
            self.mostrar_overlay_tft().await;
            true
        }
    }

    pub async fn actualizar_layout_overlay(&self, collapsed: bool, click_through: bool) {
        let rect = self.obtener_rect_ventana_activa();
        self.gestor_overlay
            .set_tft_overlay_layout(rect, collapsed, click_through);
        self.emitir_estado().await;
    }

    pub async fn fijar_deck_overlay(&self, deck_id: Option<String>) {
        self.gestor_overlay.set_tft_pinned_deck(deck_id);
        self.emitir_estado().await;
    }

    /// Programa el auto-aceptado seguro del modal AFK Check del cliente independiente de TFT.
    fn programar_auto_accept_standalone(self: &Arc<Self>, pid: u32) {
        let seq = self.afk_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.afk_accepted_flag.store(false, Ordering::SeqCst);

        let svc = self.clone();
        tauri::async_runtime::spawn(async move {
            let ajustes = svc.gestor_ajustes.obtener().await;
            if !ajustes.auto_accept.enabled {
                return;
            }

            // Respetar el delay configurado manteniéndolo de forma segura dentro de los 10s del AFK Check
            let base = ajustes.auto_accept.delay_seconds.clamp(0.8, 5.5);
            let jitter = if ajustes.auto_accept.human_variance {
                let nanos = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos() as f64;
                ((nanos % 700.0) - 350.0) / 1000.0
            } else {
                0.0
            };
            let espera = (base + jitter).clamp(0.8, 6.0);

            {
                let mut st = svc.estado.write().await;
                st.last_action = format!("Partida TFT encontrada — aceptando en {:.1}s...", espera);
                st.last_action_timestamp = Some(ahora_ms());
            }
            svc.emitir_estado().await;

            tokio::time::sleep(Duration::from_secs_f64(espera)).await;

            // Cancelar si el usuario ya aceptó manualmente o se cerró el modal
            if svc.afk_seq.load(Ordering::SeqCst) != seq
                || svc.afk_accepted_flag.load(Ordering::SeqCst)
            {
                return;
            }

            let ajustes_fresh = svc.gestor_ajustes.obtener().await;
            if !ajustes_fresh.auto_accept.enabled {
                return;
            }

            // Intento 1 (y 1 reintento seguro si a los 1.4s aún no llega MatchAccepted)
            for intento in 1..=2u8 {
                if svc.afk_seq.load(Ordering::SeqCst) != seq
                    || svc.afk_accepted_flag.load(Ordering::SeqCst)
                {
                    return;
                }

                let resultado = tauri::async_runtime::spawn_blocking(move || {
                    let rect = obtener_rect_ventana_tft(pid)?;
                    let (bx, by, via_ocr) = localizar_boton_aceptar_tft(rect);
                    let ok = enviar_clic_os_en_ventana(rect.hwnd_raw, bx, by);
                    Some((ok, via_ocr, bx, by))
                })
                .await
                .ok()
                .flatten();

                if let Some((ok, via_ocr, bx, by)) = resultado {
                    let metodo = if via_ocr { "OCR" } else { "calibrado" };
                    registrar_automatizacion(&format!(
                        "[TftAutoAccept] Intento {} ({}) en ({}, {}) -> ok={}",
                        intento, metodo, bx, by, ok
                    ));
                    {
                        let mut st = svc.estado.write().await;
                        st.last_action = format!("Partida TFT aceptada automáticamente ({})", metodo);
                        st.last_action_timestamp = Some(ahora_ms());
                    }
                    svc.emitir_estado().await;
                    let _ = svc.app_handle.emit(
                        "tft:auto-accept-event",
                        serde_json::json!({
                            "action": "accepted",
                            "method": metodo,
                            "attempt": intento,
                            "timestamp": ahora_ms()
                        }),
                    );
                }

                if intento == 1 {
                    tokio::time::sleep(Duration::from_millis(1400)).await;
                }
            }
        });
    }

    /// Inicia el monitor adaptativo de bajo consumo para el cliente independiente de TFT
    /// y el detector automático de cartas de aumentos (tiers S..B + pickrate) durante partidas TFT.
    pub fn iniciar_monitor_tft(self: Arc<Self>) {
        self.clone().iniciar_monitor_aumentos_tft();

        tauri::async_runtime::spawn(async move {
            let mut log_offset: u64 = 0;
            let mut log_inicializado = false;
            let mut prev_pid: u32 = 0;
            let mut ticks_activo: u64 = 0;

            loop {
                let pid_opt = tauri::async_runtime::spawn_blocking(detectar_proceso_tft_standalone)
                    .await
                    .ok()
                    .flatten();

                match pid_opt {
                    None => {
                        if prev_pid != 0 {
                            prev_pid = 0;
                            self.standalone_pid.store(0, Ordering::SeqCst);
                            log_inicializado = false;
                            log_offset = 0;
                            self.afk_seq.fetch_add(1, Ordering::SeqCst);

                            // Si tampoco hay TFT activo en LCU, marcar Offline y ocultar overlay TFT
                            if !self.lcu_tft_activo.load(Ordering::SeqCst) {
                                {
                                    let mut st = self.estado.write().await;
                                    st.detected = false;
                                    st.source = "none".to_string();
                                    st.phase = "Offline".to_string();
                                    st.queue_id = None;
                                    st.last_action = "Cliente de TFT cerrado".to_string();
                                    st.last_action_timestamp = Some(ahora_ms());
                                }
                                if self.gestor_overlay.obtener_estado().mode == "tft" {
                                    self.gestor_overlay.hide();
                                }
                                self.emitir_estado().await;
                            }
                        }

                        // TFT cerrado -> dormir 2s sin tocar disco ni red (~0% CPU)
                        tokio::time::sleep(Duration::from_millis(2000)).await;
                    }
                    Some(pid) => {
                        ticks_activo = ticks_activo.wrapping_add(1);
                        let recien_detectado = prev_pid != pid;
                        if recien_detectado {
                            prev_pid = pid;
                            self.standalone_pid.store(pid as u64, Ordering::SeqCst);
                            log_inicializado = false;
                            registrar_automatizacion(&format!(
                                "[TftService] Cliente independiente de TFT detectado (PID {}).",
                                pid
                            ));

                            {
                                let mut st = self.estado.write().await;
                                st.detected = true;
                                st.source = "standalone".to_string();
                                st.phase = "Lobby".to_string();
                                st.last_action = "Cliente independiente TFT conectado".to_string();
                                st.last_action_timestamp = Some(ahora_ms());
                            }
                            self.emitir_estado().await;

                            // Pre-calentar meta y catálogo de aumentos TFT en segundo plano sin bloquear el loop
                            let svc_prewarm = self.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = svc_prewarm.obtener_meta(false).await;
                                let _ = svc_prewarm.obtener_aumentos_tft(false).await;
                            });
                        }

                        // Leer solo bytes nuevos de `%LOCALAPPDATA%\TFT\Saved\Logs\TFT.log`
                        if let Some(log_path) = ruta_log_tft_standalone() {
                            let prev_off = log_offset;
                            let ya_init = log_inicializado;
                            let lectura = tauri::async_runtime::spawn_blocking(move || {
                                let meta = std::fs::metadata(&log_path).ok()?;
                                let len = meta.len();
                                if !ya_init {
                                    // En el primer enlace, leer los últimos 16 KB para detectar si ya está en Lobby o InGame
                                    let inicio = len.saturating_sub(16 * 1024);
                                    let mut f = File::open(&log_path).ok()?;
                                    let _ = f.seek(SeekFrom::Start(inicio));
                                    let mut reader = BufReader::new(f);
                                    let mut lineas = Vec::new();
                                    let mut buf = String::new();
                                    while reader.read_line(&mut buf).unwrap_or(0) > 0 {
                                        lineas.push(buf.clone());
                                        buf.clear();
                                    }
                                    return Some((len, lineas, true));
                                }

                                let start_pos = if len < prev_off { 0 } else { prev_off };
                                if len == start_pos {
                                    return Some((len, Vec::new(), false));
                                }
                                let mut f = File::open(&log_path).ok()?;
                                let _ = f.seek(SeekFrom::Start(start_pos));
                                let mut reader = BufReader::new(f);
                                let mut lineas = Vec::new();
                                let mut buf = String::new();
                                while reader.read_line(&mut buf).unwrap_or(0) > 0 {
                                    lineas.push(buf.clone());
                                    buf.clear();
                                }
                                Some((len, lineas, false))
                            })
                            .await
                            .ok()
                            .flatten();

                            if let Some((nuevo_off, lineas, es_bootstrap)) = lectura {
                                log_offset = nuevo_off;
                                log_inicializado = true;

                                let mut hubo_cambio = false;
                                let mut entro_a_partida = false;

                                for linea in lineas {
                                    let Some(evt) = parsear_linea_log_tft(&linea) else {
                                        continue;
                                    };
                                    match evt {
                                        EventoLogTft::QueueSelected(qid) => {
                                            let mut st = self.estado.write().await;
                                            if st.queue_id != Some(qid) {
                                                st.queue_id = Some(qid);
                                                hubo_cambio = true;
                                            }
                                        }
                                        EventoLogTft::AfkCheckStarted(qid) => {
                                            // En bootstrap histórico no disparar un clic sobre un modal viejo
                                            if !es_bootstrap {
                                                {
                                                    let mut st = self.estado.write().await;
                                                    st.phase = "ReadyCheck".to_string();
                                                    if let Some(q) = qid {
                                                        st.queue_id = Some(q);
                                                    }
                                                    st.last_action =
                                                        "AFK Check detectado en cliente TFT".to_string();
                                                    st.last_action_timestamp = Some(ahora_ms());
                                                }
                                                hubo_cambio = true;
                                                self.programar_auto_accept_standalone(pid);
                                            }
                                        }
                                        EventoLogTft::MatchAccepted => {
                                            self.afk_accepted_flag.store(true, Ordering::SeqCst);
                                            if !es_bootstrap {
                                                let mut st = self.estado.write().await;
                                                st.phase = "Lobby".to_string();
                                                st.last_action = "Partida TFT aceptada ✓".to_string();
                                                st.last_action_timestamp = Some(ahora_ms());
                                                hubo_cambio = true;
                                            }
                                        }
                                        EventoLogTft::EnteredGameplay => {
                                            self.afk_accepted_flag.store(true, Ordering::SeqCst);
                                            let mut st = self.estado.write().await;
                                            if st.phase != "InGame" {
                                                st.phase = "InGame".to_string();
                                                st.last_action = "En partida de TFT".to_string();
                                                st.last_action_timestamp = Some(ahora_ms());
                                                hubo_cambio = true;
                                                entro_a_partida = true;
                                            }
                                        }
                                        EventoLogTft::ReturnedToLobby => {
                                            self.afk_accepted_flag.store(true, Ordering::SeqCst);
                                            let mut st = self.estado.write().await;
                                            if st.phase != "Lobby" {
                                                st.phase = "Lobby".to_string();
                                                st.last_action = "En sala de TFT".to_string();
                                                st.last_action_timestamp = Some(ahora_ms());
                                                hubo_cambio = true;
                                            }
                                        }
                                    }
                                }

                                if hubo_cambio {
                                    self.emitir_estado().await;
                                }

                                if entro_a_partida {
                                    let ajustes = self.gestor_ajustes.obtener().await;
                                    if ajustes.overlay_enabled {
                                        let rect = self.obtener_rect_ventana_activa();
                                        let ov = self.gestor_overlay.obtener_estado();
                                        self.gestor_overlay.mostrar_tft_docked(
                                            rect,
                                            ov.tft_collapsed,
                                            ov.tft_click_through,
                                        );
                                        self.emitir_estado().await;
                                    }
                                }
                            }
                        }

                        // Sincronizar posición del overlay acoplado cada ~1.5s si está visible en modo TFT
                        if ticks_activo % 4 == 0 {
                            let ov = self.gestor_overlay.obtener_estado();
                            if ov.visible && ov.mode == "tft" {
                                if let Some(rect) = self.obtener_rect_ventana_activa() {
                                    self.gestor_overlay.sincronizar_tft_docked_rect(
                                        rect,
                                        ov.tft_collapsed,
                                    );
                                }
                            }
                        }

                        // Polling liviano de cola de log (350ms) mientras TFT está abierto
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                }
            }
        });
    }

    /// Detector OCR ultraligero de las 3 cartas de aumentos de TFT durante `InGame`
    /// (funciona tanto en el cliente independiente de TFT como en TFT desde el cliente clásico de LoL).
    fn iniciar_monitor_aumentos_tft(self: Arc<Self>) {
        tauri::async_runtime::spawn(async move {
            let mut ultima_firma_banda: u64 = 0;
            let mut fallos_visibilidad: u8 = 0;
            let mut ultimo_escaneo_seguridad = std::time::Instant::now() - Duration::from_secs(10);

            loop {
                let st = self.estado.read().await.clone();
                let ajustes = self.gestor_ajustes.obtener().await;
                let en_partida_tft = st.detected && st.phase == "InGame" && ajustes.overlay_enabled;

                if !en_partida_tft {
                    if self.gestor_overlay.obtener_estado().tft_augment_active {
                        self.gestor_overlay
                            .cerrar_tft_aumentos(self.obtener_rect_ventana_activa());
                    }
                    ultima_firma_banda = 0;
                    fallos_visibilidad = 0;
                    tokio::time::sleep(Duration::from_millis(1800)).await;
                    continue;
                }

                let ov = self.gestor_overlay.obtener_estado();
                let espera_ms = if ov.tft_augment_active { 350 } else { 550 };
                tokio::time::sleep(Duration::from_millis(espera_ms)).await;

                let Some((cx, cy, cw, ch)) = self.obtener_rect_ventana_activa() else {
                    continue;
                };
                if cw < 640 || ch < 360 {
                    continue;
                }

                let capturado = tauri::async_runtime::spawn_blocking(move || {
                    let mon = xcap::Monitor::from_point(cx + (cw as i32 / 2), cy + (ch as i32 / 2)).ok()?;
                    let mon_x = mon.x().unwrap_or(0);
                    let mon_y = mon.y().unwrap_or(0);
                    let mon_w = mon.width().unwrap_or(cw).max(1);
                    let mon_h = mon.height().unwrap_or(ch).max(1);
                    let rel_x = (cx - mon_x).max(0) as u32;
                    let rel_y = (cy - mon_y).max(0) as u32;
                    let cap_w = cw.min(mon_w.saturating_sub(rel_x));
                    let cap_h = ch.min(mon_h.saturating_sub(rel_y));
                    if cap_w >= 640 && cap_h >= 360 {
                        mon.capture_region(rel_x, rel_y, cap_w, cap_h).ok()
                    } else {
                        None
                    }
                })
                .await
                .ok()
                .flatten();

                let Some(img) = capturado else {
                    continue;
                };

                let caja16a9 = calcular_caja_16_a_9(img.width(), img.height());
                let panel_visible = detectar_panel_cartas_en_imagen(&img, caja16a9);
                let firma_banda = calcular_firma_banda_titulo(&img, caja16a9);
                let aug_activo_actual = self.gestor_overlay.obtener_estado().tft_augment_active;

                if !aug_activo_actual {
                    let toca_seguridad = ultimo_escaneo_seguridad.elapsed() >= Duration::from_secs(3);
                    if panel_visible || toca_seguridad {
                        ultimo_escaneo_seguridad = std::time::Instant::now();
                        let Some((cat_arc, stats_arc)) = self.asegurar_catalogo_ocr_tft().await else {
                            continue;
                        };
                        let resultado = tauri::async_runtime::spawn_blocking(move || {
                            escanear_tres_cartas_en_pantalla(
                                &img,
                                caja16a9,
                                cat_arc.as_slice(),
                                Some(stats_arc.as_slice()),
                            )
                        })
                        .await
                        .ok();

                        if let Some(res) = resultado {
                            let reconocidas = res.cards.iter().filter(|c| c.augment.is_some()).count();
                            if reconocidas >= 2 {
                                fallos_visibilidad = 0;
                                ultima_firma_banda = firma_banda;
                                self.gestor_overlay.mostrar_tft_aumentos((cx, cy, cw, ch), res);
                            }
                        }
                    }
                } else if panel_visible {
                    fallos_visibilidad = 0;
                    if firma_banda != ultima_firma_banda {
                        let Some((cat_arc, stats_arc)) = self.asegurar_catalogo_ocr_tft().await else {
                            continue;
                        };
                        let resultado = tauri::async_runtime::spawn_blocking(move || {
                            escanear_tres_cartas_en_pantalla(
                                &img,
                                caja16a9,
                                cat_arc.as_slice(),
                                Some(stats_arc.as_slice()),
                            )
                        })
                        .await
                        .ok();

                        if let Some(res) = resultado {
                            let reconocidas = res.cards.iter().filter(|c| c.augment.is_some()).count();
                            if reconocidas >= 2 {
                                ultima_firma_banda = firma_banda;
                                self.gestor_overlay.mostrar_tft_aumentos((cx, cy, cw, ch), res);
                            } else {
                                fallos_visibilidad = fallos_visibilidad.saturating_add(1);
                            }
                        }
                    }
                } else {
                    // Histéresis anti-parpadeo: confirmar 2 ciclos + 1 OCR antes de cerrar los badges
                    fallos_visibilidad = fallos_visibilidad.saturating_add(1);
                    if fallos_visibilidad >= 2 {
                        let Some((cat_arc, stats_arc)) = self.asegurar_catalogo_ocr_tft().await else {
                            fallos_visibilidad = 0;
                            ultima_firma_banda = 0;
                            self.gestor_overlay.cerrar_tft_aumentos(Some((cx, cy, cw, ch)));
                            continue;
                        };
                        let confirmacion = tauri::async_runtime::spawn_blocking(move || {
                            escanear_tres_cartas_en_pantalla(
                                &img,
                                caja16a9,
                                cat_arc.as_slice(),
                                Some(stats_arc.as_slice()),
                            )
                        })
                        .await
                        .ok();

                        let siguen = confirmacion
                            .as_ref()
                            .map(|r| r.cards.iter().filter(|c| c.augment.is_some()).count() >= 2)
                            .unwrap_or(false);

                        if siguen {
                            fallos_visibilidad = 0;
                            if let Some(res) = confirmacion {
                                ultima_firma_banda = firma_banda;
                                self.gestor_overlay.mostrar_tft_aumentos((cx, cy, cw, ch), res);
                            }
                        } else {
                            fallos_visibilidad = 0;
                            ultima_firma_banda = 0;
                            self.gestor_overlay.cerrar_tft_aumentos(Some((cx, cy, cw, ch)));
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parsear_log_afk_check_y_accept() {
        assert_eq!(
            parsear_linea_log_tft(
                "[2026.12.14-20.11.01] LogTFT: TFTLobbySubsystem_0: Setting ActiveQueueId=[1090]"
            ),
            Some(EventoLogTft::QueueSelected(1090))
        );
        assert_eq!(
            parsear_linea_log_tft(
                "[2026.12.14-20.12.01] LogTFT: TFTLobbySubsystem_0: Match found, showing AFK Check Modal"
            ),
            Some(EventoLogTft::AfkCheckStarted(None))
        );
        assert_eq!(
            parsear_linea_log_tft(
                "RMS payload: {\"phaseName\":\"AFK_CHECK\",\"queueId\":1100,\"afkReady\":false}"
            ),
            Some(EventoLogTft::AfkCheckStarted(Some(1100)))
        );
        assert_eq!(
            parsear_linea_log_tft(
                "[2026.12.14-20.12.04] LogTFT: TFTPartiesService_0: Match accepted successfully"
            ),
            Some(EventoLogTft::MatchAccepted)
        );
        assert_eq!(
            parsear_linea_log_tft(
                "product-session: Session for teamfighttactics.live updated phase from Idle to Gameplay"
            ),
            Some(EventoLogTft::EnteredGameplay)
        );
        assert_eq!(
            parsear_linea_log_tft(
                "product-session: Session for teamfighttactics.live updated phase from Gameplay to Idle"
            ),
            Some(EventoLogTft::ReturnedToLobby)
        );
    }
}
