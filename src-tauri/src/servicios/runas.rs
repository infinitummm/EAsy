/**
 * src-tauri/src/servicios/runas.rs
 * Gestor de páginas de runas de League of Legends vía LCU API (/lol-perks/v1).
 *
 * Valida los 9 perks requeridos, reutiliza páginas previas de EAsy o la activa editable,
 * respeta el límite de 8 páginas de Riot y activa la página mediante /lol-perks/v1/currentpage.
 */

use crate::lcu::cliente_lcu::ClienteLcu;
use crate::lcu::registro::registrar_automatizacion;
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunePage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    #[serde(default = "default_nombre_runas")]
    pub name: String,
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    pub selected_perk_ids: Vec<i64>,
    #[serde(default = "default_true")]
    pub current: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_editable: Option<bool>,
}

fn default_nombre_runas() -> String {
    "EAsy".to_string()
}

const VALID_RUNE_STYLES: [i64; 5] = [8000, 8100, 8200, 8300, 8400];

fn default_primary_perks_for_style(style_id: i64) -> [i64; 4] {
    match style_id {
        8000 => [8005, 9111, 9104, 8014],
        8100 => [8112, 8143, 8140, 8106],
        8200 => [8229, 8226, 8210, 8237],
        8300 => [8369, 8304, 8345, 8347],
        8400 => [8437, 8446, 8473, 8451],
        _ => [8005, 9111, 9104, 8014],
    }
}

fn default_secondary_perks_for_style(style_id: i64) -> [i64; 2] {
    match style_id {
        8000 => [9111, 8014],
        8100 => [8143, 8106],
        8200 => [8226, 8210],
        8300 => [8304, 8347],
        8400 => [8473, 8451],
        _ => [8143, 8106],
    }
}

fn mapear_perk_obsoleto(perk_id: i64) -> i64 {
    match perk_id {
        8138 => 8140,
        8136 => 8141,
        8120 => 8137,
        5002 | 5003 => 5011,
        other => other,
    }
}

/// Sanitiza estilos, runas obsoletas y fragmentos de estadísticas (Temporada 14+)
/// garantizando exactamente 9 identificadores numéricos positivos válidos antes de enviar a LCU.
pub fn sanitizar_pagina_runas(pagina: &mut RunePage) {
    if !VALID_RUNE_STYLES.contains(&pagina.primary_style_id) {
        pagina.primary_style_id = 8000;
    }

    if !VALID_RUNE_STYLES.contains(&pagina.sub_style_id)
        || pagina.sub_style_id == pagina.primary_style_id
    {
        pagina.sub_style_id = if pagina.primary_style_id == 8000 {
            8300
        } else {
            8000
        };
    }

    let primary_defaults = default_primary_perks_for_style(pagina.primary_style_id);
    let secondary_defaults = default_secondary_perks_for_style(pagina.sub_style_id);
    let fallback_9 = [
        primary_defaults[0],
        primary_defaults[1],
        primary_defaults[2],
        primary_defaults[3],
        secondary_defaults[0],
        secondary_defaults[1],
        5008,
        5008,
        5011,
    ];

    for perk in pagina.selected_perk_ids.iter_mut() {
        *perk = mapear_perk_obsoleto(*perk);
    }

    if pagina.selected_perk_ids.len() > 9 {
        pagina.selected_perk_ids.truncate(9);
    }

    while pagina.selected_perk_ids.len() < 9 {
        let idx = pagina.selected_perk_ids.len();
        pagina.selected_perk_ids.push(fallback_9[idx]);
    }

    for (idx, perk) in pagina.selected_perk_ids.iter_mut().take(6).enumerate() {
        if *perk <= 0 {
            *perk = fallback_9[idx];
        }
    }

    // Fragmentos de estadísticas válidos Temporada 14+ (índices 6, 7, 8)
    if ![5008, 5005, 5007].contains(&pagina.selected_perk_ids[6]) {
        pagina.selected_perk_ids[6] = 5008;
    }
    if ![5008, 5010, 5001].contains(&pagina.selected_perk_ids[7]) {
        pagina.selected_perk_ids[7] = 5008;
    }
    if ![5011, 5013, 5001].contains(&pagina.selected_perk_ids[8]) {
        pagina.selected_perk_ids[8] = 5011;
    }
}

pub fn validar_pagina_runas(pagina: &RunePage) -> Result<(), String> {
    if pagina.name.trim().is_empty() {
        return Err("La página de runas requiere un nombre válido.".to_string());
    }
    if pagina.primary_style_id <= 0 || pagina.sub_style_id <= 0 {
        return Err("La página de runas requiere primaryStyleId y subStyleId válidos.".to_string());
    }
    if pagina.selected_perk_ids.len() != 9 {
        return Err(format!(
            "La página de runas debe contener exactamente 9 perks seleccionados (recibidos: {}).",
            pagina.selected_perk_ids.len()
        ));
    }
    if pagina.selected_perk_ids.iter().any(|&p| p <= 0) {
        return Err("Todos los perks seleccionados deben ser identificadores numéricos positivos.".to_string());
    }
    Ok(())
}

/// Intenta sobrescribir la página existente vía PUT; si PUT falla (ej. página bloqueada/inconsistente),
/// la elimina y recrea una nueva vía POST activándola después con /lol-perks/v1/currentpage.
async fn sobrescribir_o_recrear_pagina(
    cliente: &ClienteLcu,
    target_id: i64,
    pagina: &mut RunePage,
) -> Result<Value, String> {
    pagina.id = Some(target_id);
    pagina.current = true;

    match cliente
        .put_vacio(&format!("/lol-perks/v1/pages/{}", target_id), pagina)
        .await
    {
        Ok(()) => {
            let _ = cliente
                .put_vacio("/lol-perks/v1/currentpage", &target_id)
                .await;
            registrar_automatizacion(&format!(
                "[RuneManager] Runas sobrescritas en página ID {}.",
                target_id
            ));
            Ok(serde_json::json!({
                "success": true,
                "pageId": target_id,
                "creada": false,
                "sobrescrita": true
            }))
        }
        Err(put_err) => {
            registrar_automatizacion(&format!(
                "[RuneManager ERROR] Fallo al sobrescribir página ID {} via PUT ({}). Eliminando y recreando...",
                target_id, put_err
            ));

            let _ = cliente
                .delete_vacio(&format!("/lol-perks/v1/pages/{}", target_id))
                .await;

            pagina.id = None;
            pagina.is_editable = None;
            pagina.current = true;

            let creada: Value = cliente
                .post_json::<RunePage, Value>("/lol-perks/v1/pages", pagina)
                .await
                .map_err(|post_err| {
                    format!(
                        "Error al sobrescribir ({}) y al recrear página ({})",
                        put_err, post_err
                    )
                })?;

            let pid = creada.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if pid > 0 {
                let _ = cliente.put_vacio("/lol-perks/v1/currentpage", &pid).await;
            }
            registrar_automatizacion(&format!(
                "[RuneManager] Página recreada con ID {} tras fallo de PUT.",
                pid
            ));
            Ok(serde_json::json!({
                "success": true,
                "pageId": pid,
                "creada": true,
                "sobrescrita": false
            }))
        }
    }
}

pub async fn aplicar_pagina_runas(
    cliente: &ClienteLcu,
    mut pagina: RunePage,
) -> Result<Value, String> {
    sanitizar_pagina_runas(&mut pagina);
    validar_pagina_runas(&pagina)?;

    registrar_automatizacion(&format!(
        "[RuneManager] Iniciando aplicación de runas: Estilo {} / Sub-estilo {} (9 perks)...",
        pagina.primary_style_id, pagina.sub_style_id
    ));

    // Si ya trae ID explícito, sobrescribir o recrear directamente
    if let Some(target_id) = pagina.id {
        return sobrescribir_o_recrear_pagina(cliente, target_id, &mut pagina).await;
    }

    // Obtener páginas existentes
    let paginas: Vec<Value> = match cliente.get_json("/lol-perks/v1/pages").await {
        Ok(p) => p,
        Err(e) => {
            registrar_automatizacion(&format!("[RuneManager ERROR] No se pudieron obtener páginas de runas: {}", e));
            vec![]
        }
    };

    // 1. Reutilizar página existente de la app ("EAsy", "[IL]", "Itero")
    let mut id_reutilizable = None;
    let mut paginas_residuales = Vec::new();

    for p in &paginas {
        let is_editable = p.get("isEditable").and_then(|v| v.as_bool()).unwrap_or(true);
        let pid = p.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let nombre = p.get("name").and_then(|v| v.as_str()).unwrap_or("");

        if is_editable && pid > 0 && (nombre.starts_with("EAsy") || nombre.starts_with("[IL]") || nombre.starts_with("Itero")) {
            if id_reutilizable.is_none() {
                id_reutilizable = Some(pid);
            } else {
                paginas_residuales.push(pid);
            }
        }
    }

    // Limpiar páginas residuales
    for pid in paginas_residuales {
        let _ = cliente.delete_vacio(&format!("/lol-perks/v1/pages/{}", pid)).await;
    }

    if let Some(target_id) = id_reutilizable {
        pagina.name = "EAsy".to_string();
        return sobrescribir_o_recrear_pagina(cliente, target_id, &mut pagina).await;
    }

    // 2. Reutilizar la página activa si es editable
    let activa_editable = paginas.iter().find(|p| {
        p.get("current").and_then(|v| v.as_bool()).unwrap_or(false)
            && p.get("isEditable").and_then(|v| v.as_bool()).unwrap_or(true)
            && p.get("id").and_then(|v| v.as_i64()).unwrap_or(0) > 0
    });

    if let Some(act) = activa_editable {
        let target_id = act.get("id").and_then(|v| v.as_i64()).unwrap();
        pagina.name = "EAsy".to_string();
        return sobrescribir_o_recrear_pagina(cliente, target_id, &mut pagina).await;
    }

    // 3. Crear nueva página si hay espacio (< 8 páginas editables)
    let editables_count = paginas
        .iter()
        .filter(|p| p.get("isEditable").and_then(|v| v.as_bool()).unwrap_or(true))
        .count();

    if editables_count < 8 {
        pagina.id = None;
        pagina.is_editable = None;
        pagina.current = true;
        pagina.name = "EAsy".to_string();
        match cliente.post_json::<RunePage, Value>("/lol-perks/v1/pages", &pagina).await {
            Ok(creada) => {
                let pid = creada.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                if pid > 0 {
                    let _ = cliente.put_vacio("/lol-perks/v1/currentpage", &pid).await;
                }
                registrar_automatizacion(&format!("[RuneManager] Nueva página de runas creada con ID {}.", pid));
                return Ok(serde_json::json!({
                    "success": true,
                    "pageId": pid,
                    "creada": true,
                    "sobrescrita": false
                }));
            }
            Err(e) => {
                registrar_automatizacion(&format!("[RuneManager Advertencia] Fallo al crear página de runas: {}", e));
            }
        }
    }

    // 4. Límite de 8 alcanzado: sobrescribir o recrear la primera página editable
    let primera_editable = paginas.iter().find(|p| {
        p.get("isEditable").and_then(|v| v.as_bool()).unwrap_or(true)
            && p.get("id").and_then(|v| v.as_i64()).unwrap_or(0) > 0
    });

    if let Some(prim) = primera_editable {
        let target_id = prim.get("id").and_then(|v| v.as_i64()).unwrap();
        pagina.name = "EAsy".to_string();
        return sobrescribir_o_recrear_pagina(cliente, target_id, &mut pagina).await;
    }

    Err("No se pudo aplicar la página de runas (no se encontraron páginas editables ni espacio disponible).".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validar_pagina_runas_valida() {
        let pagina = RunePage {
            id: None,
            name: "EAsy Jinx".to_string(),
            primary_style_id: 8000,
            sub_style_id: 8100,
            selected_perk_ids: vec![8005, 9111, 9104, 8014, 8126, 8135, 5008, 5008, 5002],
            current: true,
            is_editable: Some(true),
        };
        assert!(validar_pagina_runas(&pagina).is_ok());
    }

    #[test]
    fn test_validar_pagina_runas_invalida_menos_perks() {
        let pagina = RunePage {
            id: None,
            name: "EAsy Incompleta".to_string(),
            primary_style_id: 8000,
            sub_style_id: 8100,
            selected_perk_ids: vec![8005, 9111, 9104], // Solo 3 perks
            current: true,
            is_editable: Some(true),
        };
        assert!(validar_pagina_runas(&pagina).is_err());
    }

    #[test]
    fn test_sanitizar_pagina_runas_mapea_obsoletos_y_shards() {
        let mut pagina = RunePage {
            id: None,
            name: "EAsy Test".to_string(),
            primary_style_id: 8100,
            sub_style_id: 8100, // Igual que primaria -> debe corregirse
            selected_perk_ids: vec![8112, 8143, 8138, 8106, 8226, 8210, 5003, 5002, 5003],
            current: true,
            is_editable: None,
        };

        sanitizar_pagina_runas(&mut pagina);

        assert_ne!(pagina.sub_style_id, pagina.primary_style_id);
        assert!(VALID_RUNE_STYLES.contains(&pagina.sub_style_id));
        assert_eq!(pagina.selected_perk_ids[2], 8140); // 8138 -> 8140
        assert_eq!(pagina.selected_perk_ids[6], 5008); // 5003 inválido en slot 6 -> 5008
        assert_eq!(pagina.selected_perk_ids[7], 5008); // 5002 inválido en slot 7 -> 5008
        assert_eq!(pagina.selected_perk_ids[8], 5011); // 5003 -> 5011
        assert!(validar_pagina_runas(&pagina).is_ok());
    }

    #[test]
    fn test_sanitizar_pagina_runas_completa_perks_faltantes_y_omite_none_al_serializar() {
        let mut pagina = RunePage {
            id: None,
            name: "EAsy Corta".to_string(),
            primary_style_id: 9999,
            sub_style_id: 8000,
            selected_perk_ids: vec![8005, 9111, 8136, 8120],
            current: true,
            is_editable: None,
        };

        sanitizar_pagina_runas(&mut pagina);

        assert_eq!(pagina.primary_style_id, 8000);
        assert_ne!(pagina.sub_style_id, 8000);
        assert_eq!(pagina.selected_perk_ids.len(), 9);
        assert_eq!(pagina.selected_perk_ids[2], 8141); // 8136 -> 8141
        assert_eq!(pagina.selected_perk_ids[3], 8137); // 8120 -> 8137
        assert!(pagina.selected_perk_ids.iter().all(|&p| p > 0));
        assert!(validar_pagina_runas(&pagina).is_ok());

        let json_val = serde_json::to_value(&pagina).unwrap();
        assert!(json_val.get("id").is_none());
        assert!(json_val.get("isEditable").is_none());
    }
}
