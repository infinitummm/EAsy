pub mod bd;
pub mod lcu;
pub mod modos;
pub mod ocr;
pub mod overlay;
pub mod comandos;
pub mod servicios;

use bd::AlmacenamientoBd;
use comandos::*;
use lcu::{
    ejecutar_deteccion_lcu_ligera, iniciar_tarea_websocket_lcu, ClienteLcu, ClientePartidaVivo,
};
use modos::ServicioAumentosModo;
use ocr::detector_panel_aumentos::{
    calcular_caja_16_a_9, calcular_dhash_64, calcular_distancia_hamming,
    detectar_coordenadas_exactas_cartas, evaluar_visibilidad_panel, ColorRgb, MuestraRoi,
    Rectangulo, TipoMuestra, CENTROS_X_CARTAS, HUECOS_X_CARTAS,
};
use ocr::detector_aumentos_pantalla::{
    escanear_carta_individual_en_pantalla, escanear_tres_cartas_en_pantalla,
    recalcular_mejor_carta, ResultadoEscaneoAugments, BANDAS_Y_TITULO, COLUMNAS_CARTAS,
};
use overlay::GestorOverlay;
use servicios::{AutoAcceptService, ChampSelectService, GestorAjustes};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

#[cfg(target_os = "windows")]
fn asegurar_instancia_unica() {
    use std::os::windows::process::CommandExt;
    let pid_actual = std::process::id();
    let _ = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Get-Process -Name 'EAsy' -ErrorAction SilentlyContinue | Where-Object {{ $_.Id -ne {} }} | Stop-Process -Force -ErrorAction SilentlyContinue",
                pid_actual
            ),
        ])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output();
}

#[cfg(windows)]
fn existe_ventana_juego_lol() -> bool {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe {
        match FindWindowW(None, w!("League of Legends (TM) Client")) {
            Ok(hwnd) => hwnd.0 != std::ptr::null_mut(),
            Err(_) => false,
        }
    }
}

#[cfg(not(windows))]
fn existe_ventana_juego_lol() -> bool {
    false
}

/// Obtiene las coordenadas físicas exactas del área de cliente (juego puro sin bordes ni barra de título)
#[cfg(windows)]
fn obtener_rect_cliente_lol() -> Option<(i32, i32, u32, u32)> {
    use windows::core::w;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetClientRect, IsIconic};
    unsafe {
        let hwnd = FindWindowW(None, w!("League of Legends (TM) Client")).ok()?;
        if hwnd.0.is_null() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).ok()?;
        let w = (rect.right - rect.left).max(0) as u32;
        let h = (rect.bottom - rect.top).max(0) as u32;
        if w < 320 || h < 200 {
            return None;
        }
        let mut pt = POINT {
            x: rect.left,
            y: rect.top,
        };
        if !ClientToScreen(hwnd, &mut pt).as_bool() {
            return None;
        }
        Some((pt.x, pt.y, w, h))
    }
}

#[cfg(not(windows))]
fn obtener_rect_cliente_lol() -> Option<(i32, i32, u32, u32)> {
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    asegurar_instancia_unica();

    let bd = AlmacenamientoBd::abrir_por_defecto().unwrap_or_else(|_| AlmacenamientoBd::abrir_en_memoria().unwrap());
    let http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .pool_max_idle_per_host(4)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let lcu_cliente = ClienteLcu::nuevo();
    let partida_vivo = ClientePartidaVivo::nuevo();
    let servicio_modos = ServicioAumentosModo::nuevo(bd.clone());

    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};
        let overlay_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyO);
        builder = builder.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, event| {
                    if sc == &overlay_shortcut && event.state() == ShortcutState::Pressed {
                        if let Some(st) = app.try_state::<EstadoApp>() {
                            st.gestor_overlay.toggle();
                        }
                    }
                })
                .build(),
        );
    }

    builder
        .setup(move |app| {
            let handle = app.handle().clone();
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
                let overlay_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyO);
                let _ = app.global_shortcut().register(overlay_shortcut);
            }
            let gestor_overlay = GestorOverlay::nuevo(handle.clone());

            let gestor_ajustes = Arc::new(GestorAjustes::nuevo(bd.clone()));
            let auto_accept = Arc::new(AutoAcceptService::nuevo(
                gestor_ajustes.clone(),
                lcu_cliente.clone(),
                handle.clone(),
            ));
            auto_accept.iniciar_tarea_sondeo();

            let champ_select = Arc::new(ChampSelectService::nuevo(
                gestor_ajustes.clone(),
                lcu_cliente.clone(),
                handle.clone(),
            ));

            let estado_app = EstadoApp {
                bd: bd.clone(),
                http_client: http_client.clone(),
                lcu_cliente: lcu_cliente.clone(),
                partida_vivo: partida_vivo.clone(),
                servicio_modos: servicio_modos.clone(),
                gestor_overlay: gestor_overlay.clone(),
                gestor_ajustes: gestor_ajustes.clone(),
                auto_accept: auto_accept.clone(),
                champ_select: champ_select.clone(),
            };

            app.manage(estado_app);

            // Iniciar tarea de WebSocket en segundo plano para LCU
            iniciar_tarea_websocket_lcu(
                handle.clone(),
                lcu_cliente.clone(),
                gestor_overlay.clone(),
                auto_accept.clone(),
                champ_select.clone(),
            );

            // Configurar click-through y transparencia inicial del overlay
            if let Some(overlay_w) = app.get_webview_window("overlay") {
                let _ = overlay_w.set_ignore_cursor_events(true);
            }

            // Iniciar ciclo adaptativo de bajo consumo en segundo plano
            let lcu_c = lcu_cliente.clone();
            let vivo_c = partida_vivo.clone();
            let gestor_o = gestor_overlay.clone();
            let gestor_aj_c = gestor_ajustes.clone();
            let handle_c = handle.clone();

            tauri::async_runtime::spawn(async move {
                let mut ticks: u64 = 0;
                let mut en_partida = false;
                let mut ultimos_hashes_titulos: [u64; 3] = [0, 0, 0];
                let mut ultimo_ps_check = std::time::Instant::now() - Duration::from_secs(30);

                loop {
                    let ajustes_actuales = gestor_aj_c.obtener().await;
                    let estado_overlay = gestor_o.obtener_estado();
                    let modo_actual = estado_overlay.mode.as_str();
                    let es_modo_aumentos = matches!(modo_actual, "arena" | "aram_mayhem");

                    let espera_ms = if estado_overlay.visible {
                        200
                    } else if en_partida && es_modo_aumentos && ajustes_actuales.overlay_enabled {
                        450
                    } else if en_partida {
                        2500
                    } else if lcu_c.esta_conectado().await {
                        1500
                    } else {
                        3000
                    };
                    tokio::time::sleep(Duration::from_millis(espera_ms)).await;
                    ticks += 1;

                    // 1. Detección ligera sin lanzar PowerShell en bucle cuando LoL está cerrado
                    if !lcu_c.esta_conectado().await {
                        let ruta_manual = ajustes_actuales.league_installation_path.clone();
                        let permitir_ps = ultimo_ps_check.elapsed() >= Duration::from_secs(15);
                        if permitir_ps {
                            ultimo_ps_check = std::time::Instant::now();
                        }
                        let reporte = tauri::async_runtime::spawn_blocking(move || {
                            ejecutar_deteccion_lcu_ligera(ruta_manual.as_deref(), permitir_ps)
                        })
                        .await;
                        if let Ok(reporte) = reporte {
                            if reporte.success {
                                if let Some(creds) = reporte.credentials {
                                    lcu_c.actualizar_credenciales(Some(creds)).await;
                                    let _ = lcu_c.validar_conexion().await;
                                }
                            }
                            if reporte.is_permission_error {
                                lcu_c.set_error_permisos(true).await;
                                let _ = handle_c.emit("lcu:permission-error", true);
                            }
                        }
                    } else if ticks % 4 == 0 {
                        let _ = lcu_c.validar_conexion().await;
                        if lcu_c.obtener_modo_actual().await.is_none() {
                            if let Some(m) = lcu::detectar_modo_en_lcu(&lcu_c).await {
                                lcu_c.actualizar_modo(Some(m.clone())).await;
                                gestor_o.set_modo(&m);
                                let _ = handle_c.emit("lcu:game-mode-changed", &m);
                            }
                        }
                    }

                    // 2. Solo consultar Live Client Data (127.0.0.1:2999) si la ventana del juego está abierta
                    let client_rect = obtener_rect_cliente_lol();
                    let ventana_lol_activa = client_rect.is_some() || existe_ventana_juego_lol();
                    if let Some((cx, cy, cw, ch)) = client_rect {
                        gestor_o.sincronizar_sobre_rect(cx, cy, cw, ch);
                    }
                    if ventana_lol_activa {
                        en_partida = true;
                        let snap = vivo_c.obtener_instantanea().await;
                        if snap.activo {
                            if let Some(j) = &snap.jugador {
                                let champ_nombre = j.champion_name.as_deref().unwrap_or("Desconocido");
                                let champ_id = crate::lcu::resolver_id_campeon_por_nombre(champ_nombre);
                                let lcu_mode = lcu_c.obtener_modo_actual().await;
                                let modo_final = snap
                                    .modo
                                    .as_deref()
                                    .or(lcu_mode.as_deref())
                                    .unwrap_or("aram_mayhem");
                                gestor_o.set_campeon_y_modo(champ_id, champ_nombre, modo_final);

                                if champ_id > 0 && matches!(modo_final, "arena" | "aram_mayhem") && ticks % 20 == 1 {
                                    let s_modos = servicio_modos.clone();
                                    let champ_nom_clon = champ_nombre.to_string();
                                    let m_clon = modo_final.to_string();
                                    tokio::spawn(async move {
                                        let _ = s_modos.obtener_aumentos_campeon(champ_id, &champ_nom_clon, &m_clon, None).await;
                                    });
                                }
                            }
                        } else {
                            let st = gestor_o.obtener_estado();
                            if st.mode.is_empty() {
                                gestor_o.set_modo("aram_mayhem");
                            }
                        }
                    } else {
                        en_partida = false;
                    }

                    // 3. Captura xcap y OCR SOLO en modos Arena / ARAM Caos cuando el overlay está habilitado
                    let modo_refrescado = gestor_o.obtener_estado().mode;
                    let debe_escanear_ocr = en_partida
                        && ajustes_actuales.overlay_enabled
                        && matches!(modo_refrescado.as_str(), "arena" | "aram_mayhem");

                    if gestor_o.consumir_reanalisis() {
                        ultimos_hashes_titulos = [0, 0, 0];
                    }

                    if debe_escanear_ocr {
                        let capturado = tauri::async_runtime::spawn_blocking(move || {
                            // Prioridad 1: Capturar región exacta del área de cliente de LoL desde el monitor GPU
                            // (funciona limpio con DirectX 11, Borderless, Modo Ventana y multimonitor sin barra de título)
                            if let Some((cx, cy, cw, ch)) = client_rect {
                                if let Ok(mon) = xcap::Monitor::from_point(cx + (cw as i32 / 2), cy + (ch as i32 / 2)) {
                                    let mon_x = mon.x().unwrap_or(0);
                                    let mon_y = mon.y().unwrap_or(0);
                                    let mon_w = mon.width().unwrap_or(cw).max(1);
                                    let mon_h = mon.height().unwrap_or(ch).max(1);
                                    let rel_x = (cx - mon_x).max(0) as u32;
                                    let rel_y = (cy - mon_y).max(0) as u32;
                                    let cap_w = cw.min(mon_w.saturating_sub(rel_x));
                                    let cap_h = ch.min(mon_h.saturating_sub(rel_y));
                                    if cap_w >= 640 && cap_h >= 360 {
                                        if let Ok(img) = mon.capture_region(rel_x, rel_y, cap_w, cap_h) {
                                            return Some(img);
                                        }
                                    }
                                }
                            }

                            // Prioridad 2: Capturar la ventana de LoL recortando la barra de título si hay client_rect
                            if let Ok(windows) = xcap::Window::all() {
                                for w in windows {
                                    let no_minimizada = !w.is_minimized().unwrap_or(true);
                                    let coincide_titulo = w.title().map(|t| t.contains("League of Legends (TM) Client")).unwrap_or(false);
                                    if no_minimizada && coincide_titulo {
                                        if let Ok(img) = w.capture_image() {
                                            if let Some((cx, cy, cw, ch)) = client_rect {
                                                let wx = w.x().unwrap_or(cx);
                                                let wy = w.y().unwrap_or(cy);
                                                let off_x = (cx - wx).max(0) as u32;
                                                let off_y = (cy - wy).max(0) as u32;
                                                if off_x < img.width() && off_y < img.height() {
                                                    let crop_w = cw.min(img.width().saturating_sub(off_x));
                                                    let crop_h = ch.min(img.height().saturating_sub(off_y));
                                                    if crop_w >= 640 && crop_h >= 360 {
                                                        return Some(image::imageops::crop_imm(&img, off_x, off_y, crop_w, crop_h).to_image());
                                                    }
                                                }
                                            }
                                            if img.width() >= 640 && img.height() >= 360 {
                                                return Some(img);
                                            }
                                        }
                                    }
                                }
                            }

                            // Prioridad 3: Capturar el monitor principal
                            if let Ok(monitors) = xcap::Monitor::all() {
                                if let Some(mon) = monitors.first() {
                                    if let Ok(img) = mon.capture_image() {
                                        return Some(img);
                                    }
                                }
                            }
                            None
                        }).await.unwrap_or(None);

                        if let Some(img) = capturado {
                            let caja16a9 = calcular_caja_16_a_9(img.width(), img.height());

                            // Muestrear puntos clave dentro de la caja normalizada 16:9 en coordenadas calibradas
                            let mut muestras = Vec::new();

                            for &col in &CENTROS_X_CARTAS {
                                let px_centro = (caja16a9.x as f32 + col * caja16a9.width as f32) as u32;
                                let px_izq = (caja16a9.x as f32 + (col - 0.04) * caja16a9.width as f32) as u32;
                                let px_der = (caja16a9.x as f32 + (col + 0.04) * caja16a9.width as f32) as u32;

                                // Zona oscura interna inferior de la carta (debajo de la descripción, libre de letras: y = 56.5% y 59.5%)
                                let py_fondo_1 = (caja16a9.y as f32 + 0.565 * caja16a9.height as f32) as u32;
                                let py_fondo_2 = (caja16a9.y as f32 + 0.595 * caja16a9.height as f32) as u32;
                                // Bordes metálicos/prismáticos superior (25.0%) e inferior (63.5%) de la carta
                                let py_borde_sup = (caja16a9.y as f32 + 0.250 * caja16a9.height as f32) as u32;
                                let py_borde_inf = (caja16a9.y as f32 + 0.635 * caja16a9.height as f32) as u32;
                                // Botón de reroll [ C ] debajo de la carta (67.5%)
                                let py_reroll = (caja16a9.y as f32 + 0.675 * caja16a9.height as f32) as u32;

                                if px_izq < img.width() && py_fondo_1 < img.height() {
                                    let p = img.get_pixel(px_izq, py_fondo_1);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::FondoCarta,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }

                                if px_der < img.width() && py_fondo_2 < img.height() {
                                    let p = img.get_pixel(px_der, py_fondo_2);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::FondoCarta,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }

                                if px_centro < img.width() && py_borde_sup < img.height() {
                                    let p = img.get_pixel(px_centro, py_borde_sup);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::BordeRareza,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }

                                if px_centro < img.width() && py_borde_inf < img.height() {
                                    let p = img.get_pixel(px_centro, py_borde_inf);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::BordeRareza,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }

                                if px_centro < img.width() && py_reroll < img.height() {
                                    let p = img.get_pixel(px_centro, py_reroll);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::BotonReroll,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }
                            }

                            // Pasillos inter-cartas para evaluar contraste estructural
                            for &hcol in &HUECOS_X_CARTAS {
                                let px = (caja16a9.x as f32 + hcol * caja16a9.width as f32) as u32;
                                let py1 = (caja16a9.y as f32 + 0.50 * caja16a9.height as f32) as u32;
                                let py2 = (caja16a9.y as f32 + 0.58 * caja16a9.height as f32) as u32;
                                if px < img.width() && py1 < img.height() {
                                    let p = img.get_pixel(px, py1);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::HuecoInterCarta,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }
                                if px < img.width() && py2 < img.height() {
                                    let p = img.get_pixel(px, py2);
                                    muestras.push(MuestraRoi {
                                        tipo: TipoMuestra::HuecoInterCarta,
                                        color: ColorRgb::new(p[0], p[1], p[2]),
                                    });
                                }
                            }

                            // COMPUERTA 1: Presencia geométrica y estructural del panel de 3 cartas
                            let visible = evaluar_visibilidad_panel(&muestras);
                            if visible {
                                // Calcular dHash individual de cada carta (Icono + Título: y = 0.315 .. 0.468)
                                let mut hashes_actuales = [0u64; 3];
                                for (i, &(x_min_f, x_max_f)) in COLUMNAS_CARTAS.iter().enumerate() {
                                    let roi = Rectangulo {
                                        x: (caja16a9.x as f32 + x_min_f * caja16a9.width as f32) as u32,
                                        y: (caja16a9.y as f32 + BANDAS_Y_TITULO[1].0 * caja16a9.height as f32) as u32,
                                        width: ((x_max_f - x_min_f) * caja16a9.width as f32).max(9.0) as u32,
                                        height: ((BANDAS_Y_TITULO[0].1 - BANDAS_Y_TITULO[1].0) * caja16a9.height as f32).max(8.0) as u32,
                                    };
                                    hashes_actuales[i] = calcular_dhash_64(&img, roi);
                                }

                                let estado_actual = gestor_o.obtener_estado();

                                if !estado_actual.visible || estado_actual.cards.len() != 3 {
                                    // Escaneo inicial de las 3 cartas
                                    let champ_id_consulta = if estado_actual.champion_id > 0 {
                                        estado_actual.champion_id
                                    } else {
                                        222
                                    };
                                    let catalogo = servicio_modos.obtener_catalogo();
                                    let datos_campeon = servicio_modos
                                        .obtener_aumentos_campeon(
                                            champ_id_consulta,
                                            &estado_actual.champion_name,
                                            &estado_actual.mode,
                                            None,
                                        )
                                        .await;

                                    let resultado = escanear_tres_cartas_en_pantalla(
                                        &img,
                                        caja16a9,
                                        &catalogo,
                                        Some(&datos_campeon.augments),
                                    );

                                    // COMPUERTA 2 ESTRICTA: En LoL SIEMPRE aparecen 3 cartas juntas.
                                    // Exigir al menos 2 cartas reales reconocidas del catálogo para abrir el overlay
                                    // (elimina al 100% cualquier falso positivo de 1 sola carta suelta en el mapa).
                                    let cartas_reconocidas = resultado
                                        .cards
                                        .iter()
                                        .filter(|c| c.augment.is_some())
                                        .count();

                                    if cartas_reconocidas >= 2 {
                                        for i in 0..3 {
                                            if resultado.cards[i].augment.is_some() {
                                                ultimos_hashes_titulos[i] = hashes_actuales[i];
                                            }
                                        }
                                        gestor_o.actualizar_escaneo_ocr(resultado);
                                        gestor_o.show_desde_ocr();
                                    }
                                } else {
                                    // El panel ya está visible: verificar instantáneamente si el jugador hizo Reroll en alguna carta
                                    let mut cartas_actualizadas = [
                                        estado_actual.cards[0].clone(),
                                        estado_actual.cards[1].clone(),
                                        estado_actual.cards[2].clone(),
                                    ];
                                    let mut necesita_ocr = [false; 3];
                                    for i in 0..3 {
                                        let dist = if ultimos_hashes_titulos[i] == 0 {
                                            64
                                        } else {
                                            calcular_distancia_hamming(hashes_actuales[i], ultimos_hashes_titulos[i])
                                        };
                                        if dist > 3 || cartas_actualizadas[i].augment.is_none() {
                                            necesita_ocr[i] = true;
                                        }
                                    }

                                    if necesita_ocr.iter().any(|&b| b) {
                                        let champ_id_consulta = if estado_actual.champion_id > 0 {
                                            estado_actual.champion_id
                                        } else {
                                            222
                                        };
                                        let catalogo = servicio_modos.obtener_catalogo();
                                        let datos_campeon = servicio_modos
                                            .obtener_aumentos_campeon(
                                                champ_id_consulta,
                                                &estado_actual.champion_name,
                                                &estado_actual.mode,
                                                None,
                                            )
                                            .await;
                                        let coords_exactas = detectar_coordenadas_exactas_cartas(&img, caja16a9);
                                        let mut hubo_cambio_real = false;

                                        for i in 0..3 {
                                            if necesita_ocr[i] {
                                                let nueva_carta = escanear_carta_individual_en_pantalla(
                                                    &img,
                                                    caja16a9,
                                                    i,
                                                    coords_exactas[i].0,
                                                    coords_exactas[i].1,
                                                    &catalogo,
                                                    Some(&datos_campeon.augments),
                                                );
                                                // Solo actualizar cuando la animación de giro/reroll terminó y el OCR leyó el nuevo título
                                                if nueva_carta.augment.is_some() {
                                                    ultimos_hashes_titulos[i] = hashes_actuales[i];
                                                    cartas_actualizadas[i] = nueva_carta;
                                                    hubo_cambio_real = true;
                                                }
                                            }
                                        }

                                        if hubo_cambio_real {
                                            let best_card_index = recalcular_mejor_carta(&cartas_actualizadas);
                                            let detected_at = std::time::SystemTime::now()
                                                .duration_since(std::time::UNIX_EPOCH)
                                                .unwrap_or_default()
                                                .as_millis() as u64;
                                            gestor_o.actualizar_escaneo_ocr(ResultadoEscaneoAugments {
                                                cards: cartas_actualizadas,
                                                best_card_index,
                                                detected_at,
                                                is_analyzing: false,
                                            });
                                        }
                                    }
                                }
                            } else {
                                // Desaparición inmediata de cartas en cuanto el usuario selecciona un aumento en LoL
                                ultimos_hashes_titulos = [0, 0, 0];
                                if gestor_o.obtener_estado().visible {
                                    if gestor_o.es_apertura_manual() {
                                        gestor_o.limpiar_cartas_manteniendo_hud();
                                    } else {
                                        gestor_o.hide();
                                    }
                                }
                            }
                        }
                    } else if gestor_o.obtener_estado().visible && (!en_partida || !gestor_o.es_apertura_manual()) {
                        ultimos_hashes_titulos = [0, 0, 0];
                        gestor_o.hide();
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_get_version,
            opgg_cache_get,
            opgg_cache_set,
            overlay_show,
            overlay_hide,
            overlay_toggle,
            overlay_get_state,
            overlay_reanalyze,
            modes_get_champion_augments,
            modes_check_borderless,
            modes_apply_borderless,
            lcu_get_state,
            lcu_test_detection,
            lcu_select_folder,
            lcu_get_game_mode,
            lcu_get_champ_select_session,
            lcu_get_pickable_champions,
            lcu_hover_champion,
            lcu_ban_champion,
            lcu_apply_runes,
            lcu_apply_build,
            lcu_clean_app_assets,
            lcu_get_client_version,
            lcu_sync_local_account,
            lcu_set_auto_accept,
            lcu_get_auto_accept_status,
            settings_get,
            settings_save,
            settings_export_diagnostic,
            ddragon_get_patch,
            ddragon_refresh_data,
            ddragon_get_catalog,
            patch_diff_get,
            ai_get_grounding_quota,
            opgg_get_matchup,
            opgg_mcp_raw_call,
            http_get_public_json,
            ai_get_matchup_advice,
            ai_get_draft_recommendations,
            ai_validate_key,
            riot_validate_key,
            riot_sync_account,
            riot_get_profile
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar aplicación Tauri");
}
