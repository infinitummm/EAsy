/**
 * src-tauri/src/overlay/gestor_overlay.rs
 * Gestor de la ventana flotante ligera (Overlay) de League of Legends en Tauri v2.
 * Controla visibilidad, modo click-through transparente y emisión de eventos hacia el frontend.
 */

use crate::ocr::detector_aumentos_pantalla::{ResultadoCartaOcr, ResultadoEscaneoAugments};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayState {
    pub visible: bool,
    #[serde(rename = "championId")]
    pub champion_id: i64,
    #[serde(rename = "championName")]
    pub champion_name: String,
    pub mode: String,
    pub cards: Vec<ResultadoCartaOcr>,
    #[serde(rename = "bestCardIndex")]
    pub best_card_index: Option<u8>,
    #[serde(rename = "isAnalyzing")]
    pub is_analyzing: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            visible: false,
            champion_id: 0,
            champion_name: "Desconocido".to_string(),
            mode: "".to_string(),
            cards: vec![],
            best_card_index: None,
            is_analyzing: false,
        }
    }
}

#[derive(Clone)]
pub struct GestorOverlay {
    app_handle: AppHandle,
    estado: Arc<Mutex<OverlayState>>,
    reanalyze_requested: Arc<AtomicBool>,
    apertura_manual: Arc<AtomicBool>,
    ultima_geometria: Arc<Mutex<Option<(i32, i32, u32, u32)>>>,
}

impl GestorOverlay {
    pub fn nuevo(app_handle: AppHandle) -> Self {
        Self {
            app_handle,
            estado: Arc::new(Mutex::new(OverlayState::default())),
            reanalyze_requested: Arc::new(AtomicBool::new(false)),
            apertura_manual: Arc::new(AtomicBool::new(false)),
            ultima_geometria: Arc::new(Mutex::new(None)),
        }
    }

    pub fn es_apertura_manual(&self) -> bool {
        self.apertura_manual.load(Ordering::SeqCst)
    }

    /// Alinea la ventana overlay exactamente sobre el área de cliente de League of Legends
    /// (funciona tanto en Modo Sin Bordes como en Modo Ventana / multimonitor).
    pub fn sincronizar_sobre_rect(&self, x: i32, y: i32, width: u32, height: u32) {
        if width < 320 || height < 200 {
            return;
        }
        {
            let mut prev = self.ultima_geometria.lock().unwrap();
            if *prev == Some((x, y, width, height)) {
                return;
            }
            *prev = Some((x, y, width, height));
        }

        #[cfg(windows)]
        if let Some(w) = self.app_handle.get_webview_window("overlay") {
            if let Ok(hwnd) = w.hwnd() {
                unsafe {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::UI::WindowsAndMessaging::{
                        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE,
                    };
                    let _ = SetWindowPos(
                        HWND(hwnd.0 as _),
                        HWND_TOPMOST,
                        x,
                        y,
                        width as i32,
                        height as i32,
                        SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    pub fn solicitar_reanalisis(&self) {
        self.reanalyze_requested.store(true, Ordering::SeqCst);
    }

    pub fn consumir_reanalisis(&self) -> bool {
        self.reanalyze_requested.swap(false, Ordering::SeqCst)
    }

    pub fn obtener_estado(&self) -> OverlayState {
        self.estado.lock().unwrap().clone()
    }

    pub fn set_campeon_y_modo(&self, champion_id: i64, champion_name: &str, mode: &str) {
        let mut st = self.estado.lock().unwrap();
        if st.champion_id == champion_id && st.champion_name == champion_name && st.mode == mode {
            return;
        }
        st.champion_id = champion_id;
        st.champion_name = champion_name.to_string();
        st.mode = mode.to_string();
        let clon = st.clone();
        drop(st);
        let _ = self.app_handle.emit("overlay:state-changed", &clon);
        let _ = self.app_handle.emit("overlay:state-update", clon);
    }

    pub fn set_modo(&self, mode: &str) {
        let mut st = self.estado.lock().unwrap();
        if st.mode == mode {
            return;
        }
        st.mode = mode.to_string();
        let clon = st.clone();
        drop(st);
        let _ = self.app_handle.emit("overlay:state-changed", &clon);
        let _ = self.app_handle.emit("overlay:state-update", clon);
    }

    pub fn actualizar_escaneo_ocr(&self, resultado: ResultadoEscaneoAugments) {
        let mut st = self.estado.lock().unwrap();
        let mismo_escaneo = st.cards.len() == 3
            && st.best_card_index == resultado.best_card_index
            && st.is_analyzing == resultado.is_analyzing
            && st.cards.iter().zip(resultado.cards.iter()).all(|(a, b)| {
                a.augment.as_ref().map(|x| x.id) == b.augment.as_ref().map(|x| x.id)
            });
        if mismo_escaneo {
            return;
        }
        st.cards = resultado.cards.to_vec();
        st.best_card_index = resultado.best_card_index;
        st.is_analyzing = resultado.is_analyzing;
        let clon = st.clone();
        drop(st);
        let _ = self.app_handle.emit("overlay:screen-augments", &clon);
        let _ = self.app_handle.emit("overlay:state-changed", &clon);
        let _ = self.app_handle.emit("overlay:state-update", clon);
    }

    pub fn set_analizando(&self, analizando: bool) {
        let mut st = self.estado.lock().unwrap();
        st.is_analyzing = analizando;
        let clon = st.clone();
        drop(st);
        let _ = self.app_handle.emit("overlay:state-changed", &clon);
        let _ = self.app_handle.emit("overlay:state-update", clon);
    }

    fn mostrar_interno(&self, es_manual: bool) {
        self.apertura_manual.store(es_manual, Ordering::SeqCst);
        let ya_visible = {
            let mut st = self.estado.lock().unwrap();
            let prev = st.visible;
            st.visible = true;
            prev
        };

        if !ya_visible {
            let geom = *self.ultima_geometria.lock().unwrap();
            if let Some(w) = self.app_handle.get_webview_window("overlay") {
                let _ = w.set_ignore_cursor_events(true);
                let _ = w.set_always_on_top(true);
                aplicar_proteccion_captura(&w);
                let _ = w.show();

                #[cfg(windows)]
                {
                    if let Ok(hwnd) = w.hwnd() {
                        unsafe {
                            use windows::Win32::Foundation::HWND;
                            use windows::Win32::UI::WindowsAndMessaging::{
                                GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
                                HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
                                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                            };
                            let h = HWND(hwnd.0 as _);
                            let ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE);
                            let nuevo_ex_style = ex_style
                                | (WS_EX_TOPMOST.0 as isize)
                                | (WS_EX_TRANSPARENT.0 as isize)
                                | (WS_EX_NOACTIVATE.0 as isize)
                                | (WS_EX_LAYERED.0 as isize);
                            let _ = SetWindowLongPtrW(h, GWL_EXSTYLE, nuevo_ex_style);
                            if let Some((gx, gy, gw, gh)) = geom {
                                let _ = SetWindowPos(
                                    h,
                                    HWND_TOPMOST,
                                    gx,
                                    gy,
                                    gw as i32,
                                    gh as i32,
                                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                            } else {
                                let _ = SetWindowPos(
                                    h,
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                            }
                        }
                    }
                }
            }
        }

        let st_clon = self.obtener_estado();
        let _ = self.app_handle.emit("overlay:state-changed", &st_clon);
        let _ = self.app_handle.emit("overlay:state-update", st_clon);
    }

    pub fn show(&self) {
        self.mostrar_interno(true);
    }

    pub fn show_desde_ocr(&self) {
        let manual = self.es_apertura_manual();
        self.mostrar_interno(manual);
    }

    pub fn limpiar_cartas_manteniendo_hud(&self) {
        let mut st = self.estado.lock().unwrap();
        if st.cards.is_empty() && st.best_card_index.is_none() {
            return;
        }
        st.cards.clear();
        st.best_card_index = None;
        st.is_analyzing = false;
        let clon = st.clone();
        drop(st);
        let _ = self.app_handle.emit("overlay:state-changed", &clon);
        let _ = self.app_handle.emit("overlay:state-update", clon);
    }

    pub fn hide(&self) {
        self.apertura_manual.store(false, Ordering::SeqCst);
        {
            let mut st = self.estado.lock().unwrap();
            st.visible = false;
            st.cards.clear();
            st.best_card_index = None;
            st.is_analyzing = false;
        }

        if let Some(w) = self.app_handle.get_webview_window("overlay") {
            let _ = w.hide();
        }

        let st_clon = self.obtener_estado();
        let _ = self.app_handle.emit("overlay:state-changed", &st_clon);
        let _ = self.app_handle.emit("overlay:state-update", &st_clon);
        let _ = self.app_handle.emit("overlay:dismiss", serde_json::json!({ "dismissed": true }));
    }

    pub fn toggle(&self) -> bool {
        let actual = self.obtener_estado().visible;
        if actual {
            self.hide();
            false
        } else {
            self.show();
            true
        }
    }
}

/// Excluye el overlay de cualquier captura de pantalla (`xcap` / BitBlt) usando `WDA_EXCLUDEFROMCAPTURE`
/// para evitar el bucle de auto-captura que provoca parpadeo. Nunca usa `WDA_MONITOR`.
pub fn aplicar_proteccion_captura(w: &tauri::WebviewWindow) {
    let _ = w.set_content_protected(true);
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        unsafe {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{
                SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
            };
            let _ = SetWindowDisplayAffinity(HWND(hwnd.0 as _), WDA_EXCLUDEFROMCAPTURE);
        }
    }
}
