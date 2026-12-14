/**
 * src-tauri/src/tft/meta.rs
 * Servicio de Meta en tiempo real para Teamfight Tactics (TFT).
 * Obtiene las composiciones meta actualizadas del Set y Parche vigente desde OP.GG MCP
 * (`tft_list_meta_decks` + `tft_list_item_combinations`) y las enriquece con nombres,
 * costos e iconos oficiales desde Riot Data Dragon (`tft-champion.json`, `tft-item.json`, `tft-trait.json`).
 * Usa caché persistente en SQLite WAL para consumo mínimo de red y CPU.
 */

use crate::bd::AlmacenamientoBd;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const OPGG_MCP_URL: &str = "https://mcp-api.op.gg/mcp";
const DEFAULT_DDRAGON_VERSION: &str = "16.24.1";
const CACHE_KEY_META_DECKS: &str = "tft:meta:decks:es_MX:v1";
const CACHE_TTL_META_SECS: i64 = 1800; // 30 minutos
const CACHE_TTL_DDRAGON_SECS: i64 = 43200; // 12 horas

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftDeckItem {
    pub key: String,
    pub name: String,
    pub icon_url: String,
    pub composition: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftDeckUnit {
    pub key: String,
    pub name: String,
    pub cost: u8,
    pub star_tier: u8,
    pub icon_url: String,
    pub items: Vec<TftDeckItem>,
    pub cell_x: u8, // 1..=7
    pub cell_y: u8, // 1..=4 (4 = frontline, 1 = backline)
    pub is_core: bool,
    pub priority: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftDeckTrait {
    pub key: String,
    pub name: String,
    pub icon_url: String,
    pub style: u8, // 0=inactivo, 1=bronce, 2=plata, 3=oro, 4=prismático
    pub num_units: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftStageBoard {
    pub level: u8,
    pub units: Vec<TftDeckUnit>,
    pub traits: Vec<TftDeckTrait>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftMetaDeck {
    pub id: String,
    pub name: String,
    pub tier: String,
    pub op_score: f64,
    pub cost: u32,
    pub team_code: String,
    pub playstyle: String,
    pub difficulty: u8,
    pub avg_placement: f64,
    pub top4_rate: f64,   // porcentaje 0..100
    pub win_rate: f64,    // porcentaje 0..100
    pub pick_rate: f64,   // porcentaje 0..100
    pub sample_size: u64,
    pub units: Vec<TftDeckUnit>,
    pub traits: Vec<TftDeckTrait>,
    pub early: Option<TftStageBoard>,
    pub middle: Option<TftStageBoard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TftMetaResponse {
    pub set_number: u32,
    pub patch: String,
    pub ddragon_version: String,
    pub source: String,
    pub updated_at: u64,
    pub decks: Vec<TftMetaDeck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CatalogoDdragonTft {
    version: String,
    champions: HashMap<String, DdragonChampEntry>,
    items: HashMap<String, DdragonItemEntry>,
    traits: HashMap<String, DdragonTraitEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DdragonChampEntry {
    name: String,
    cost: u8,
    icon_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DdragonItemEntry {
    name: String,
    icon_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DdragonTraitEntry {
    name: String,
    icon_file: String,
}

#[derive(Debug, Clone, Default)]
struct ItemRecetaOpgg {
    name: String,
    composition: Vec<String>,
}

fn ahora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn limpiar_nombre_clave(raw: &str) -> String {
    let mut s = raw
        .trim_start_matches("DA_")
        .trim_start_matches("TFT_")
        .trim_start_matches("TFT19_")
        .trim_start_matches("TFT18_")
        .trim_start_matches("TFT17_")
        .trim_start_matches("TFT16_")
        .trim_start_matches("TFT15_")
        .trim_start_matches("TFT14_")
        .trim_start_matches("Item_")
        .to_string();

    while s.chars().last().map(|c| c.is_ascii_digit()).unwrap_or(false) && s.len() > 2 {
        s.pop();
    }
    s = s.replace('_', " ");

    // Insertar espacios en CamelCase ("Deathblade" -> "Deathblade", "InfinityEdge" -> "Infinity Edge")
    let mut out = String::with_capacity(s.len() + 6);
    let mut prev_lower = false;
    for ch in s.chars() {
        if prev_lower && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
        prev_lower = ch.is_lowercase();
    }
    out.trim().to_string()
}

async fn invocar_opgg_mcp(
    http: &reqwest::Client,
    tool_name: &str,
    arguments: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": arguments
        }
    });

    let res = http
        .post(OPGG_MCP_URL)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Error conectando OP.GG MCP ({}): {}", tool_name, e))?;

    if !res.status().is_success() {
        return Err(format!("OP.GG MCP {} HTTP {}", tool_name, res.status().as_u16()));
    }

    let raw_text = res
        .text()
        .await
        .map_err(|e| format!("Error leyendo respuesta OP.GG MCP: {}", e))?;

    let envelope: serde_json::Value = serde_json::from_str(&raw_text)
        .map_err(|e| format!("JSON inválido desde OP.GG MCP: {}", e))?;

    let content_text = envelope
        .pointer("/result/content/0/text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Sin contenido en respuesta OP.GG MCP ({})", tool_name))?;

    serde_json::from_str(content_text)
        .map_err(|e| format!("Payload JSON interno inválido ({}): {}", tool_name, e))
}

async fn obtener_version_ddragon(http: &reqwest::Client, bd: &AlmacenamientoBd) -> String {
    if let Ok(Some(cached)) = bd.obtener_cache_modo("ddragon:versions", 21600) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&cached) {
            if let Some(first) = list.first() {
                if !first.trim().is_empty() {
                    return first.clone();
                }
            }
        }
    }

    if let Ok(res) = http
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(list) = res.json::<Vec<String>>().await {
                if let Some(first) = list.first() {
                    if let Ok(s) = serde_json::to_string(&list) {
                        let _ = bd.guardar_cache_modo("ddragon:versions", &s);
                    }
                    return first.clone();
                }
            }
        }
    }

    DEFAULT_DDRAGON_VERSION.to_string()
}

async fn obtener_catalogo_ddragon_tft(
    http: &reqwest::Client,
    bd: &AlmacenamientoBd,
    dd_version: &str,
    forzar: bool,
) -> CatalogoDdragonTft {
    let cache_key = format!("tft:ddragon:{}:es_MX:v1", dd_version);
    if !forzar {
        if let Ok(Some(cached)) = bd.obtener_cache_modo(&cache_key, CACHE_TTL_DDRAGON_SECS) {
            if let Ok(parsed) = serde_json::from_str::<CatalogoDdragonTft>(&cached) {
                if !parsed.champions.is_empty() {
                    return parsed;
                }
            }
        }
    }

    let url_champs = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/tft-champion.json",
        dd_version
    );
    let url_items = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/tft-item.json",
        dd_version
    );
    let url_traits = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/data/es_MX/tft-trait.json",
        dd_version
    );

    let (res_c, res_i, res_t) = tokio::join!(
        http.get(&url_champs).timeout(Duration::from_secs(10)).send(),
        http.get(&url_items).timeout(Duration::from_secs(10)).send(),
        http.get(&url_traits).timeout(Duration::from_secs(10)).send()
    );

    let mut catalogo = CatalogoDdragonTft {
        version: dd_version.to_string(),
        ..Default::default()
    };

    if let Ok(r) = res_c {
        if r.status().is_success() {
            if let Ok(val) = r.json::<serde_json::Value>().await {
                if let Some(obj) = val.get("data").and_then(|d| d.as_object()) {
                    for (k, entry) in obj {
                        let id_key = entry
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let name = entry
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let cost = entry
                            .get("cost")
                            .or_else(|| entry.get("tier"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(1)
                            .clamp(1, 7) as u8;
                        let icon_file = entry
                            .pointer("/image/icon")
                            .or_else(|| entry.pointer("/image/full"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("{}.png", id_key));

                        let item_val = DdragonChampEntry {
                            name,
                            cost,
                            icon_file,
                        };
                        catalogo.champions.insert(k.clone(), item_val.clone());
                        catalogo.champions.insert(id_key, item_val);
                    }
                }
            }
        }
    }

    if let Ok(r) = res_i {
        if r.status().is_success() {
            if let Ok(val) = r.json::<serde_json::Value>().await {
                if let Some(obj) = val.get("data").and_then(|d| d.as_object()) {
                    for (k, entry) in obj {
                        let id_key = entry
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let name = entry
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let icon_file = entry
                            .pointer("/image/full")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("{}.png", id_key));

                        let item_val = DdragonItemEntry { name, icon_file };
                        catalogo.items.insert(k.clone(), item_val.clone());
                        catalogo.items.insert(id_key, item_val);
                    }
                }
            }
        }
    }

    if let Ok(r) = res_t {
        if r.status().is_success() {
            if let Ok(val) = r.json::<serde_json::Value>().await {
                if let Some(obj) = val.get("data").and_then(|d| d.as_object()) {
                    for (k, entry) in obj {
                        let id_key = entry
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let name = entry
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(k.as_str())
                            .to_string();
                        let icon_file = entry
                            .pointer("/image/full")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("{}.png", id_key));

                        let trait_val = DdragonTraitEntry { name, icon_file };
                        catalogo.traits.insert(k.clone(), trait_val.clone());
                        catalogo.traits.insert(id_key, trait_val);
                    }
                }
            }
        }
    }

    if !catalogo.champions.is_empty() {
        if let Ok(s) = serde_json::to_string(&catalogo) {
            let _ = bd.guardar_cache_modo(&cache_key, &s);
        }
    }

    catalogo
}

fn construir_item(
    key: &str,
    dd: &CatalogoDdragonTft,
    recetas: &HashMap<String, ItemRecetaOpgg>,
) -> TftDeckItem {
    let dd_entry = dd.items.get(key);
    let receta = recetas.get(key);
    let name = receta
        .map(|r| r.name.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| dd_entry.map(|d| d.name.clone()))
        .unwrap_or_else(|| limpiar_nombre_clave(key));
    let icon_file = dd_entry
        .map(|d| d.icon_file.clone())
        .unwrap_or_else(|| format!("{}.png", key));
    let icon_url = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/img/tft-item/{}",
        dd.version, icon_file
    );
    let composition = receta.map(|r| r.composition.clone()).unwrap_or_default();

    TftDeckItem {
        key: key.to_string(),
        name,
        icon_url,
        composition,
    }
}

fn construir_unidad(
    u: &serde_json::Value,
    dd: &CatalogoDdragonTft,
    recetas: &HashMap<String, ItemRecetaOpgg>,
) -> Option<TftDeckUnit> {
    let key = u
        .get("key")
        .or_else(|| u.get("characterId"))
        .and_then(|v| v.as_str())?
        .to_string();

    let dd_champ = dd.champions.get(&key);
    let name = dd_champ
        .map(|c| c.name.clone())
        .unwrap_or_else(|| limpiar_nombre_clave(&key));
    let cost = dd_champ.map(|c| c.cost).unwrap_or(1);
    let icon_file = dd_champ
        .map(|c| c.icon_file.clone())
        .unwrap_or_else(|| format!("{}.png", key));
    let icon_url = format!(
        "https://ddragon.leagueoflegends.com/cdn/{}/img/tft-champion/{}",
        dd.version, icon_file
    );

    let star_tier = u.get("tier").and_then(|v| v.as_u64()).unwrap_or(2).clamp(1, 3) as u8;
    let cell_x = u
        .pointer("/cell/x")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .clamp(1, 7) as u8;
    let cell_y = u
        .pointer("/cell/y")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .clamp(1, 4) as u8;
    let is_core = u.get("isCore").and_then(|v| v.as_bool()).unwrap_or(false);
    let priority = u.get("priority").and_then(|v| v.as_u64()).map(|p| p as u8);

    let items: Vec<TftDeckItem> = u
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|iv| iv.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|ik| construir_item(ik, dd, recetas))
                .collect()
        })
        .unwrap_or_default();

    Some(TftDeckUnit {
        key,
        name,
        cost,
        star_tier,
        icon_url,
        items,
        cell_x,
        cell_y,
        is_core,
        priority,
    })
}

fn construir_rasgos(
    traits_val: Option<&serde_json::Value>,
    dd: &CatalogoDdragonTft,
) -> Vec<TftDeckTrait> {
    let mut lista: Vec<TftDeckTrait> = traits_val
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let key = t.get("key").and_then(|v| v.as_str())?.to_string();
                    let style = t.get("style").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
                    let num_units = t.get("numUnits").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
                    let dd_t = dd.traits.get(&key);
                    let name = dd_t
                        .map(|x| x.name.clone())
                        .unwrap_or_else(|| limpiar_nombre_clave(&key));
                    let icon_file = dd_t
                        .map(|x| x.icon_file.clone())
                        .unwrap_or_else(|| format!("{}.png", key));
                    let icon_url = format!(
                        "https://ddragon.leagueoflegends.com/cdn/{}/img/tft-trait/{}",
                        dd.version, icon_file
                    );
                    Some(TftDeckTrait {
                        key,
                        name,
                        icon_url,
                        style,
                        num_units,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    lista.sort_by(|a, b| b.style.cmp(&a.style).then_with(|| b.num_units.cmp(&a.num_units)));
    lista
}

fn construir_tablero_etapa(
    stage_val: Option<&serde_json::Value>,
    dd: &CatalogoDdragonTft,
    recetas: &HashMap<String, ItemRecetaOpgg>,
) -> Option<TftStageBoard> {
    let stage = stage_val?;
    if !stage.is_object() {
        return None;
    }
    let level = stage
        .get("level")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or(5) as u8;

    let units: Vec<TftDeckUnit> = stage
        .get("units")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|u| construir_unidad(u, dd, recetas))
                .collect()
        })
        .unwrap_or_default();

    if units.is_empty() {
        return None;
    }

    let traits = construir_rasgos(stage.get("traits"), dd);

    Some(TftStageBoard {
        level,
        units,
        traits,
    })
}

fn resolver_estilo_juego(badges: Option<&serde_json::Value>) -> (String, u8) {
    let mut playstyle = "Estándar".to_string();
    let mut difficulty = 2u8;

    if let Some(arr) = badges.and_then(|v| v.as_array()) {
        for b in arr {
            let key = b.get("key").and_then(|v| v.as_str()).unwrap_or("");
            match key {
                "reroll" => {
                    if let Some(lvl) = b.get("value").and_then(|v| v.as_u64()) {
                        playstyle = match lvl {
                            1..=6 => format!("Reroll Nv.{}", lvl),
                            7 => "Roll Nv.7".to_string(),
                            8 => "Fast 8".to_string(),
                            9..=10 => format!("Fast {}", lvl),
                            _ => format!("Nv.{}", lvl),
                        };
                    }
                }
                "difficulty" => {
                    if let Some(d) = b.get("value").and_then(|v| v.as_u64()) {
                        difficulty = d.clamp(1, 3) as u8;
                    }
                }
                _ => {}
            }
        }
    }

    (playstyle, difficulty)
}

fn normalizar_porcentaje(valor: f64) -> f64 {
    let pct = if valor <= 1.0 && valor > 0.0 {
        valor * 100.0
    } else {
        valor
    };
    (pct * 10.0).round() / 10.0
}

pub async fn obtener_meta_tft(
    http: &reqwest::Client,
    bd: &AlmacenamientoBd,
    forzar: bool,
) -> Result<TftMetaResponse, String> {
    if !forzar {
        if let Ok(Some(cached)) = bd.obtener_cache_modo(CACHE_KEY_META_DECKS, CACHE_TTL_META_SECS) {
            if let Ok(parsed) = serde_json::from_str::<TftMetaResponse>(&cached) {
                if !parsed.decks.is_empty() {
                    return Ok(parsed);
                }
            }
        }
    }

    let dd_version = obtener_version_ddragon(http, bd).await;

    let (decks_res, items_res, dd_catalog) = tokio::join!(
        invocar_opgg_mcp(http, "tft_list_meta_decks", serde_json::json!({})),
        invocar_opgg_mcp(
            http,
            "tft_list_item_combinations",
            serde_json::json!({ "lang": "es_MX" })
        ),
        obtener_catalogo_ddragon_tft(http, bd, &dd_version, forzar)
    );

    let decks_json = match decks_res {
        Ok(v) => v,
        Err(err) => {
            // Fallback a caché expirado si no hay red
            if let Ok(Some(stale)) = bd.obtener_cache_modo(CACHE_KEY_META_DECKS, 60 * 60 * 24 * 14) {
                if let Ok(mut parsed) = serde_json::from_str::<TftMetaResponse>(&stale) {
                    parsed.source = "cache_offline".to_string();
                    return Ok(parsed);
                }
            }
            return Err(err);
        }
    };

    let mut set_number: u32 = 19;
    let mut patch_str = "Live".to_string();
    let mut recetas: HashMap<String, ItemRecetaOpgg> = HashMap::new();

    if let Ok(items_json) = items_res {
        if let Some(s) = items_json.get("set").and_then(|v| v.as_u64()) {
            set_number = s as u32;
        }
        if let Some(v) = items_json.get("version").and_then(|v| v.as_str()) {
            if !v.trim().is_empty() {
                patch_str = v.to_string();
            }
        }
        if let Some(arr) = items_json.get("data").and_then(|v| v.as_array()) {
            for entry in arr {
                if let Some(api_name) = entry.get("apiName").and_then(|v| v.as_str()) {
                    let name = entry
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let composition = entry
                        .get("composition")
                        .and_then(|v| v.as_array())
                        .map(|c| {
                            c.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    recetas.insert(api_name.to_string(), ItemRecetaOpgg { name, composition });
                }
            }
        }
    }

    let raw_decks = decks_json
        .get("data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut decks: Vec<TftMetaDeck> = Vec::with_capacity(raw_decks.len());

    for d in &raw_decks {
        let id = match d.get("id").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };

        let name = d
            .pointer("/name/es_MX")
            .or_else(|| d.pointer("/name/es_ES"))
            .or_else(|| d.pointer("/name/es_AR"))
            .or_else(|| d.pointer("/name/en_US"))
            .and_then(|v| v.as_str())
            .unwrap_or("Composición TFT")
            .to_string();

        let team_code = d
            .get("teamCode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Inferir Set desde el teamCode si OP.GG items falló (ej. "...TFTSet19")
        if patch_str == "Live" {
            if let Some(idx) = team_code.rfind("TFTSet") {
                if let Ok(parsed_set) = team_code[idx + 6..].parse::<u32>() {
                    set_number = parsed_set;
                }
            }
        }

        let cost = d.get("cost").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let tier = d
            .pointer("/stat/opTier")
            .and_then(|v| v.as_str())
            .unwrap_or("A")
            .to_uppercase();
        let op_score = d
            .pointer("/stat/opScore")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);

        let stat_deck = d
            .pointer("/stat/deck")
            .or_else(|| d.pointer("/stat/label"));

        let avg_placement = stat_deck
            .and_then(|s| s.get("avgPlacement"))
            .and_then(|v| v.as_f64())
            .map(|v| (v * 100.0).round() / 100.0)
            .unwrap_or(4.0);
        let top4_rate = stat_deck
            .and_then(|s| s.get("top4Rate"))
            .and_then(|v| v.as_f64())
            .map(normalizar_porcentaje)
            .unwrap_or(50.0);
        let win_rate = stat_deck
            .and_then(|s| s.get("winRate"))
            .and_then(|v| v.as_f64())
            .map(normalizar_porcentaje)
            .unwrap_or(12.5);
        let pick_rate = stat_deck
            .and_then(|s| s.get("pickRate"))
            .and_then(|v| v.as_f64())
            .map(normalizar_porcentaje)
            .unwrap_or(1.0);
        let sample_size = stat_deck
            .and_then(|s| s.get("compsCount"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        let (playstyle, difficulty) = resolver_estilo_juego(d.get("badge"));

        let mut units: Vec<TftDeckUnit> = d
            .get("units")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|u| construir_unidad(u, &dd_catalog, &recetas))
                    .collect()
            })
            .unwrap_or_default();

        // Ordenar unidades mostrando primero los carries principales (isCore / prioridad) y mayor costo
        units.sort_by(|a, b| {
            b.is_core
                .cmp(&a.is_core)
                .then_with(|| {
                    a.priority
                        .unwrap_or(99)
                        .cmp(&b.priority.unwrap_or(99))
                })
                .then_with(|| b.cost.cmp(&a.cost))
                .then_with(|| a.name.cmp(&b.name))
        });

        let traits = construir_rasgos(d.get("traits"), &dd_catalog);
        let early = construir_tablero_etapa(d.get("early"), &dd_catalog, &recetas);
        let middle = construir_tablero_etapa(d.get("middle"), &dd_catalog, &recetas);

        decks.push(TftMetaDeck {
            id,
            name,
            tier,
            op_score,
            cost,
            team_code,
            playstyle,
            difficulty,
            avg_placement,
            top4_rate,
            win_rate,
            pick_rate,
            sample_size,
            units,
            traits,
            early,
            middle,
        });
    }

    // Ordenar compos por Tier (OP > S > A > B > C) y luego opScore descendente
    decks.sort_by(|a, b| {
        let peso = |t: &str| match t {
            "OP" => 5,
            "S" => 4,
            "A" => 3,
            "B" => 2,
            "C" => 1,
            _ => 0,
        };
        peso(&b.tier)
            .cmp(&peso(&a.tier))
            .then_with(|| {
                b.op_score
                    .partial_cmp(&a.op_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let response = TftMetaResponse {
        set_number,
        patch: patch_str,
        ddragon_version: dd_version,
        source: "opgg_mcp_live".to_string(),
        updated_at: ahora_ms(),
        decks,
    };

    if !response.decks.is_empty() {
        if let Ok(s) = serde_json::to_string(&response) {
            let _ = bd.guardar_cache_modo(CACHE_KEY_META_DECKS, &s);
        }
    }

    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_limpiar_nombre_clave() {
        assert_eq!(limpiar_nombre_clave("DA_Jhin19"), "Jhin");
        assert_eq!(limpiar_nombre_clave("DA_InfinityEdge"), "Infinity Edge");
        assert_eq!(limpiar_nombre_clave("DA_Virtuosos19"), "Virtuosos");
    }

    #[test]
    fn test_normalizar_porcentaje() {
        assert_eq!(normalizar_porcentaje(0.8534), 85.3);
        assert_eq!(normalizar_porcentaje(0.2901), 29.0);
        assert_eq!(normalizar_porcentaje(62.4), 62.4);
    }

    #[test]
    fn test_resolver_estilo_juego() {
        let badges = serde_json::json!([
            { "key": "difficulty", "value": 3 },
            { "key": "reroll", "value": 8 }
        ]);
        let (playstyle, diff) = resolver_estilo_juego(Some(&badges));
        assert_eq!(playstyle, "Fast 8");
        assert_eq!(diff, 3);
    }
}
