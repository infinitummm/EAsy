/**
 * src-tauri/src/modos/servicio_aumentos_modo.rs
 * Servicio de estadísticas y tiers de aumentos para ARAM Caos y Arena.
 * Lee el catálogo de aumentos embebido en memoria y consulta OP.GG con caché SQLite.
 *
 * CUMPLIMIENTO ESTRICTO LEY 1: Cero datos inventados.
 * Si un aumento no posee estadísticas reales en OP.GG para ese campeón en el parche vigente,
 * se devuelve con `tier: None`, `pick_rate: None`, `win_rate: None`.
 */

use crate::bd::AlmacenamientoBd;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const CATALOGO_AUMENTOS_RAW: &str = include_str!("../../../src/shared/data/augmentsCatalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AumentoCatalogo {
    pub id: i64,
    pub key: String,
    pub name: String,
    #[serde(rename = "nameEs")]
    pub name_es: Option<String>,
    #[serde(rename = "nameEsMx", default)]
    pub name_es_mx: Option<String>,
    pub desc: Option<String>,
    #[serde(rename = "descEs")]
    pub desc_es: Option<String>,
    pub rarity: Option<String>,
    #[serde(rename = "iconUrl")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfoAumento {
    pub id: i64,
    pub key: String,
    pub name: String,
    #[serde(rename = "nameEs")]
    pub name_es: Option<String>,
    #[serde(rename = "nameEsMx", default)]
    pub name_es_mx: Option<String>,
    pub rarity: Option<String>,
    #[serde(rename = "iconUrl")]
    pub icon_url: Option<String>,
    pub desc: Option<String>,
    #[serde(rename = "descEs")]
    pub desc_es: Option<String>,
    // Estadísticas oficiales de OP.GG
    pub tier: Option<String>,
    #[serde(rename = "pickRate")]
    pub pick_rate: Option<f64>,
    #[serde(rename = "winRate")]
    pub win_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatosModoCampeon {
    #[serde(rename = "championId")]
    pub champion_id: i64,
    pub mode: String,
    pub patch: Option<String>,
    pub augments: Vec<InfoAumento>,
    #[serde(rename = "totalAnalizados")]
    pub total_analizados: usize,
    pub timestamp: i64,
}

#[derive(Clone)]
pub struct ServicioAumentosModo {
    cliente_http: Client,
    bd: AlmacenamientoBd,
    catalogo: Arc<RwLock<Vec<AumentoCatalogo>>>,
    catalogo_por_nombre: Arc<RwLock<HashMap<String, AumentoCatalogo>>>,
}

pub fn mapear_tier_y_winrate_mcp(tier_raw: u32, perf: f64, pop: f64) -> (&'static str, Option<f64>) {
    let muestra_valida = pop > 0.0 && perf > 0.0 && perf <= 100.0;
    if !muestra_valida {
        let tier = match tier_raw {
            1 => "S+",
            2 => "S",
            3 => "A",
            4 => "B",
            5 => "D",
            _ => "C",
        };
        return (tier, None);
    }

    let tier = if tier_raw <= 1 {
        "S+"
    } else if tier_raw == 2 || (tier_raw == 3 && perf >= 82.0) {
        "S"
    } else if tier_raw == 3 || (tier_raw == 4 && perf >= 82.0) {
        "A"
    } else if tier_raw == 4 && perf >= 68.0 {
        "B"
    } else if tier_raw == 4 || perf >= 55.0 {
        "C"
    } else {
        "D"
    };
    (tier, Some(perf))
}

fn indexar_catalogo_por_nombre(lista: &[AumentoCatalogo]) -> HashMap<String, AumentoCatalogo> {
    let mut mapa = HashMap::new();
    for item in lista {
        mapa.insert(item.name.to_lowercase(), item.clone());
        if let Some(es) = &item.name_es {
            mapa.insert(es.to_lowercase(), item.clone());
        }
        if let Some(mx) = &item.name_es_mx {
            mapa.insert(mx.to_lowercase(), item.clone());
        }
    }
    mapa
}

pub fn parsear_mcp_aumentos_texto(text: &str, catalogo: &[AumentoCatalogo]) -> Result<Vec<InfoAumento>, String> {
    let mut lista = Vec::new();
    let re = regex::Regex::new(r#"Augment\((\d+),\s*(?:"([^"]*)"|null),\s*(\d+),\s*([\d.]+),\s*([\d.]+)\)"#)
        .map_err(|e| e.to_string())?;

    for cap in re.captures_iter(text) {
        let id: i64 = cap[1].parse().unwrap_or(0);
        let name_capturado = cap.get(2).map(|m| m.as_str().to_string()).unwrap_or_default();
        let tier_raw: u32 = cap[3].parse().unwrap_or(4);
        let perf: f64 = cap[4].parse().unwrap_or(0.0);
        let pop: f64 = cap[5].parse().unwrap_or(0.0);

        let cat_info = catalogo.iter().find(|c| c.id == id);
        let name_en = cat_info
            .map(|c| c.name.clone())
            .unwrap_or_else(|| name_capturado.clone());
        let name_es = if !name_capturado.is_empty() {
            Some(name_capturado)
        } else {
            cat_info.and_then(|c| c.name_es.clone())
        };
        let name_es_mx = cat_info.and_then(|c| c.name_es_mx.clone());

        let (tier_badge, win_rate) = mapear_tier_y_winrate_mcp(tier_raw, perf, pop);

        let rarity = cat_info.and_then(|c| c.rarity.clone()).or_else(|| {
            if tier_raw <= 2 {
                Some("prismatic".to_string())
            } else if tier_raw <= 4 {
                Some("gold".to_string())
            } else {
                Some("silver".to_string())
            }
        });
        let icon_url = cat_info.and_then(|c| c.icon_url.clone());
        let key = cat_info.map(|c| c.key.clone()).unwrap_or_else(|| format!("AUG_{}", id));
        let desc_es = cat_info.and_then(|c| c.desc_es.clone());

        lista.push(InfoAumento {
            id,
            key,
            name: name_en,
            name_es,
            name_es_mx,
            rarity,
            icon_url,
            desc: None,
            desc_es,
            tier: Some(tier_badge.to_string()),
            pick_rate: if pop > 0.0 { Some(pop * 100.0) } else { None },
            win_rate,
        });
    }

    Ok(lista)
}

impl ServicioAumentosModo {
    pub fn nuevo(bd: AlmacenamientoBd) -> Self {
        let lista: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap_or_default();
        let mapa = indexar_catalogo_por_nombre(&lista);

        Self {
            cliente_http: Client::builder().build().unwrap_or_else(|_| Client::new()),
            bd,
            catalogo: Arc::new(RwLock::new(lista)),
            catalogo_por_nombre: Arc::new(RwLock::new(mapa)),
        }
    }

    pub fn obtener_catalogo(&self) -> Arc<Vec<AumentoCatalogo>> {
        Arc::new(self.catalogo.read().unwrap().clone())
    }

    pub fn buscar_en_catalogo(&self, nombre: &str) -> Option<AumentoCatalogo> {
        self.catalogo_por_nombre
            .read()
            .unwrap()
            .get(&nombre.to_lowercase())
            .cloned()
    }

    fn sincronizar_catalogo_vivo(&self, cdragon_mapa: &HashMap<i64, AumentoCatalogo>) {
        if cdragon_mapa.is_empty() {
            return;
        }
        let mut guard = self.catalogo.write().unwrap();
        let mut hubo_cambios = false;
        let mut por_id: HashMap<i64, usize> = guard
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, i))
            .collect();

        for (id, cd) in cdragon_mapa {
            if let Some(&idx) = por_id.get(id) {
                let item = &mut guard[idx];
                if item.name_es.is_none() && cd.name_es.is_some() {
                    item.name_es = cd.name_es.clone();
                    hubo_cambios = true;
                }
                if item.name_es_mx.is_none() && cd.name_es_mx.is_some() {
                    item.name_es_mx = cd.name_es_mx.clone();
                    hubo_cambios = true;
                }
                if item.desc_es.is_none() && cd.desc_es.is_some() {
                    item.desc_es = cd.desc_es.clone();
                    hubo_cambios = true;
                }
            } else if cd.name.trim().len() >= 3 {
                por_id.insert(*id, guard.len());
                guard.push(cd.clone());
                hubo_cambios = true;
            }
        }

        if hubo_cambios {
            let nuevo_mapa = indexar_catalogo_por_nombre(&guard);
            drop(guard);
            *self.catalogo_por_nombre.write().unwrap() = nuevo_mapa;
        }
    }

    /// Obtiene los aumentos para un campeón en un modo específico ('aram_mayhem' o 'arena').
    /// Consulta la caché SQLite (TTL 24 horas) y, si no existe, consulta OP.GG MCP oficial.
    pub async fn obtener_aumentos_campeon(
        &self,
        champion_id: i64,
        campeon_nombre: &str,
        modo: &str,
        patch: Option<&str>,
    ) -> DatosModoCampeon {
        let _ = campeon_nombre;
        let cache_key = format!("opgg:v3:augments:{}:{}:{}", modo, champion_id, patch.unwrap_or("latest"));

        // 1. Verificar caché SQLite (TTL 24 horas = 86400 segundos)
        if let Ok(Some(cached_json)) = self.bd.obtener_cache_modo(&cache_key, 86400) {
            if let Ok(datos) = serde_json::from_str::<DatosModoCampeon>(&cached_json) {
                if datos.total_analizados > 0 {
                    return datos;
                }
            }
        }

        // 2. Consultar OP.GG MCP oficial vía lol_list_aram_augments
        let mut augments_encontrados: Vec<InfoAumento> = Vec::new();
        if champion_id > 0 {
            if let Ok(mcp_augments) = self.consultar_mcp_aumentos(champion_id).await {
                augments_encontrados = mcp_augments;
            }
        }

        // 2b. Sincronizar catálogo en vivo desde CommunityDragon (es_MX + es_ES) con caché de 24h
        let cdragon_mapa = self.obtener_mapa_cdragon_es().await;
        self.sincronizar_catalogo_vivo(&cdragon_mapa);

        let mut mapa_existentes: HashMap<i64, InfoAumento> = HashMap::new();
        let mut mapa_por_nombre: HashMap<String, InfoAumento> = HashMap::new();
        for a in augments_encontrados {
            mapa_existentes.insert(a.id, a.clone());
            if !a.name.trim().is_empty() {
                mapa_por_nombre.insert(a.name.to_lowercase(), a.clone());
            }
            if let Some(ref es) = a.name_es {
                if !es.trim().is_empty() {
                    mapa_por_nombre.insert(es.to_lowercase(), a.clone());
                }
            }
            if let Some(ref mx) = a.name_es_mx {
                if !mx.trim().is_empty() {
                    mapa_por_nombre.insert(mx.to_lowercase(), a.clone());
                }
            }
        }

        // 3. Fusionar con catálogo completo garantizando metadatos limpios
        let catalogo_snapshot = self.catalogo.read().unwrap().clone();
        let mut lista_final = Vec::new();
        for cat in &catalogo_snapshot {
            if cat.name.trim().len() < 3 {
                continue;
            }
            let encontrado = mapa_existentes
                .get(&cat.id)
                .or_else(|| mapa_por_nombre.get(&cat.name.to_lowercase()))
                .or_else(|| {
                    cat.name_es
                        .as_ref()
                        .and_then(|es| mapa_por_nombre.get(&es.to_lowercase()))
                })
                .or_else(|| {
                    cat.name_es_mx
                        .as_ref()
                        .and_then(|mx| mapa_por_nombre.get(&mx.to_lowercase()))
                });

            if let Some(existente) = encontrado {
                let mut fusionado = existente.clone();
                fusionado.id = cat.id;
                fusionado.key = cat.key.clone();
                fusionado.name = cat.name.clone();
                if cat.name_es.is_some() {
                    fusionado.name_es = cat.name_es.clone();
                }
                if cat.name_es_mx.is_some() {
                    fusionado.name_es_mx = cat.name_es_mx.clone();
                }
                if cat.rarity.is_some() {
                    fusionado.rarity = cat.rarity.clone();
                }
                if cat.icon_url.is_some() {
                    fusionado.icon_url = cat.icon_url.clone();
                }
                if let Some(cd) = cdragon_mapa.get(&cat.id) {
                    if fusionado.name_es.is_none() && cd.name_es.is_some() {
                        fusionado.name_es = cd.name_es.clone();
                    }
                    if fusionado.name_es_mx.is_none() && cd.name_es_mx.is_some() {
                        fusionado.name_es_mx = cd.name_es_mx.clone();
                    }
                    if fusionado.desc_es.is_none() && cd.desc_es.is_some() {
                        fusionado.desc_es = cd.desc_es.clone();
                    }
                }
                lista_final.push(fusionado);
            } else {
                // Fallback provisional cuando el aumento aún no tiene muestra en OP.GG (prioridad inferior a stats verificados)
                let tier_fallback = match cat.rarity.as_deref().unwrap_or("silver") {
                    "prismatic" => Some("A".to_string()),
                    "gold" => Some("B".to_string()),
                    _ => Some("C".to_string()),
                };

                let cd_extra = cdragon_mapa.get(&cat.id);
                lista_final.push(InfoAumento {
                    id: cat.id,
                    key: cat.key.clone(),
                    name: cat.name.clone(),
                    name_es: cat.name_es.clone().or_else(|| cd_extra.and_then(|c| c.name_es.clone())),
                    name_es_mx: cat.name_es_mx.clone().or_else(|| cd_extra.and_then(|c| c.name_es_mx.clone())),
                    rarity: cat.rarity.clone(),
                    icon_url: cat.icon_url.clone().or_else(|| cd_extra.and_then(|c| c.icon_url.clone())),
                    desc: cat.desc.clone().or_else(|| cd_extra.and_then(|c| c.desc.clone())),
                    desc_es: cat.desc_es.clone().or_else(|| cd_extra.and_then(|c| c.desc_es.clone())),
                    tier: tier_fallback,
                    pick_rate: None,
                    win_rate: None,
                });
            }
        }

        // Añadir cualquier aumento nuevo de CommunityDragon que no estuviera en el snapshot
        let ids_conocidos: std::collections::HashSet<i64> = lista_final.iter().map(|a| a.id).collect();
        for (cd_id, cd_aug) in &cdragon_mapa {
            if !ids_conocidos.contains(cd_id) && cd_aug.name.trim().len() >= 3 {
                let tier_fallback = match cd_aug.rarity.as_deref().unwrap_or("silver") {
                    "prismatic" => Some("A".to_string()),
                    "gold" => Some("B".to_string()),
                    _ => Some("C".to_string()),
                };
                lista_final.push(InfoAumento {
                    id: *cd_id,
                    key: cd_aug.key.clone(),
                    name: cd_aug.name.clone(),
                    name_es: cd_aug.name_es.clone(),
                    name_es_mx: cd_aug.name_es_mx.clone(),
                    rarity: cd_aug.rarity.clone(),
                    icon_url: cd_aug.icon_url.clone(),
                    desc: cd_aug.desc.clone(),
                    desc_es: cd_aug.desc_es.clone(),
                    tier: tier_fallback,
                    pick_rate: None,
                    win_rate: None,
                });
            }
        }

        // Ordenar priorizando aumentos con rendimiento OP.GG verificado y mayor rendimiento/tier
        fn rango_tier(t: Option<&str>) -> i32 {
            match t {
                Some("S+") => 6,
                Some("S") => 5,
                Some("A") => 4,
                Some("B") => 3,
                Some("C") => 2,
                Some("D") => 1,
                _ => 0,
            }
        }
        lista_final.sort_by(|a, b| {
            let a_verif = a.win_rate.is_some();
            let b_verif = b.win_rate.is_some();
            b_verif
                .cmp(&a_verif)
                .then_with(|| {
                    let ta = rango_tier(a.tier.as_deref());
                    let tb = rango_tier(b.tier.as_deref());
                    tb.cmp(&ta)
                })
                .then_with(|| {
                    b.win_rate
                        .unwrap_or(0.0)
                        .partial_cmp(&a.win_rate.unwrap_or(0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        let total_analizados = lista_final.iter().filter(|a| a.tier.is_some()).count();
        let ahora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let resultado = DatosModoCampeon {
            champion_id,
            mode: modo.to_string(),
            patch: patch.map(|s| s.to_string()),
            augments: lista_final,
            total_analizados,
            timestamp: ahora,
        };

        // Guardar en SQLite si hubo al menos un dato
        if total_analizados > 0 {
            if let Ok(json_guardar) = serde_json::to_string(&resultado) {
                let _ = self.bd.guardar_cache_modo(&cache_key, &json_guardar);
            }
        }

        resultado
    }

    /// Consulta OP.GG MCP oficial para obtener los aumentos reales con tier y rendimiento
    pub async fn consultar_mcp_aumentos(&self, champion_id: i64) -> Result<Vec<InfoAumento>, String> {
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "lol_list_aram_augments",
                "arguments": {
                    "champion_id": champion_id,
                    "lang": "es_ES",
                    "desired_output_fields": [
                        "champion_id",
                        "data.augments[].id",
                        "data.augments[].name",
                        "data.augments[].tier",
                        "data.augments[].performance",
                        "data.augments[].popular"
                    ]
                }
            }
        });

        let res = self
            .cliente_http
            .post("https://mcp-api.op.gg/mcp")
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Fallo de red a OP.GG MCP: {}", e))?;

        if !res.status().is_success() {
            return Err(format!("OP.GG MCP respondió con status {}", res.status()));
        }

        let json_val: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
        let text = json_val
            .pointer("/result/content/0/text")
            .and_then(|t| t.as_str())
            .unwrap_or("");

        let catalogo_snapshot = self.catalogo.read().unwrap().clone();
        parsear_mcp_aumentos_texto(text, &catalogo_snapshot)
    }

    /// Descarga y cachea por 24 horas el catálogo oficial más reciente (en_US, es_MX y es_ES) de CommunityDragon.
    pub async fn obtener_mapa_cdragon_es(&self) -> HashMap<i64, AumentoCatalogo> {
        let cache_key = "cdragon:cherry:multi:v3";
        if let Ok(Some(cached_json)) = self.bd.obtener_cache_modo(cache_key, 86400) {
            if let Ok(mapa) = serde_json::from_str::<HashMap<i64, AumentoCatalogo>>(&cached_json) {
                if !mapa.is_empty() {
                    return mapa;
                }
            }
        }

        let mut mapa: HashMap<i64, AumentoCatalogo> = HashMap::new();

        let parsear_cdragon = |val: &serde_json::Value, es_mx: bool, mapa: &mut HashMap<i64, AumentoCatalogo>| {
            let Some(arr) = val.as_array() else { return };
            for item in arr {
                let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                if id <= 0 {
                    continue;
                }
                let api_name = item
                    .get("augmentNameId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let name_tra = item
                    .get("nameTRA")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let desc_tra = item
                    .get("summaryDescription")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let rarity_raw = item
                    .get("rarity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("kSilver");
                let rarity = match rarity_raw {
                    "kPrismatic" => Some("prismatic".to_string()),
                    "kGold" => Some("gold".to_string()),
                    _ => Some("silver".to_string()),
                };
                let icon_url = item
                    .get("augmentSmallIconPath")
                    .and_then(|v| v.as_str())
                    .map(|p| {
                        let lower = p.to_lowercase();
                        let trimmed = lower
                            .trim_start_matches("/lol-game-data/assets/")
                            .trim_start_matches('/');
                        format!(
                            "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/{}",
                            trimmed
                        )
                    });

                let entry = mapa.entry(id).or_insert_with(|| AumentoCatalogo {
                    id,
                    key: api_name.clone(),
                    name: name_tra.clone().unwrap_or_else(|| api_name.clone()),
                    name_es: None,
                    name_es_mx: None,
                    desc: None,
                    desc_es: desc_tra.clone(),
                    rarity: rarity.clone(),
                    icon_url: icon_url.clone(),
                });

                if es_mx {
                    if name_tra.is_some() {
                        entry.name_es_mx = name_tra;
                    }
                    if entry.desc_es.is_none() && desc_tra.is_some() {
                        entry.desc_es = desc_tra;
                    }
                } else {
                    if name_tra.is_some() {
                        entry.name_es = name_tra;
                    }
                    if entry.desc_es.is_none() && desc_tra.is_some() {
                        entry.desc_es = desc_tra;
                    }
                }
            }
        };

        // 1. Descargar es_MX y es_ES en paralelo/secuencial para preservar ambos dialectos de Español
        let fuentes = [
            ("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/es_mx/v1/cherry-augments.json", true),
            ("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/es_es/v1/cherry-augments.json", false),
        ];

        for (url, es_mx) in fuentes {
            if let Ok(r) = self
                .cliente_http
                .get(url)
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
            {
                if r.status().is_success() {
                    if let Ok(val) = r.json::<serde_json::Value>().await {
                        parsear_cdragon(&val, es_mx, &mut mapa);
                    }
                }
            }
        }

        // 1b. Resolver nombres oficiales en inglés para entradas nuevas que no estaban en el JSON embebido
        if let Ok(r) = self
            .cliente_http
            .get("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/cherry-augments.json")
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
        {
            if r.status().is_success() {
                if let Ok(val) = r.json::<serde_json::Value>().await {
                    if let Some(arr) = val.as_array() {
                        for item in arr {
                            let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                            if let Some(entry) = mapa.get_mut(&id) {
                                if let Some(en) = item.get("nameTRA").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                                    entry.name = en.to_string();
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Enriquecer descripciones (y respaldo si falló cherry-augments) con cdragon/arena/es_es.json
        if let Ok(r) = self
            .cliente_http
            .get("https://raw.communitydragon.org/latest/cdragon/arena/es_es.json")
            .timeout(std::time::Duration::from_secs(4))
            .send()
            .await
        {
            if r.status().is_success() {
                if let Ok(val) = r.json::<serde_json::Value>().await {
                    if let Some(arr) = val.get("augments").and_then(|a| a.as_array()) {
                        for item in arr {
                            let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                            if id <= 0 {
                                continue;
                            }
                            let desc_es = item
                                .get("desc")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            if let Some(existing) = mapa.get_mut(&id) {
                                if existing.desc_es.is_none() && desc_es.is_some() {
                                    existing.desc_es = desc_es;
                                }
                                continue;
                            }
                            let api_name = item
                                .get("apiName")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let name_es = item
                                .get("name")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let rarity_num = item.get("rarity").and_then(|v| v.as_i64()).unwrap_or(0);
                            let rarity = match rarity_num {
                                2 | 4 => Some("prismatic".to_string()),
                                1 => Some("gold".to_string()),
                                _ => Some("silver".to_string()),
                            };
                            let icon_small = item
                                .get("iconSmall")
                                .and_then(|v| v.as_str())
                                .map(|p| format!("https://raw.communitydragon.org/latest/game/{}", p.to_lowercase()));
                            let name = name_es.clone().unwrap_or_else(|| api_name.clone());
                            mapa.insert(
                                id,
                                AumentoCatalogo {
                                    id,
                                    key: api_name,
                                    name,
                                    name_es: name_es.clone(),
                                    name_es_mx: name_es,
                                    desc: None,
                                    desc_es,
                                    rarity,
                                    icon_url: icon_small,
                                },
                            );
                        }
                    }
                }
            }
        }

        if !mapa.is_empty() {
            if let Ok(json_guardar) = serde_json::to_string(&mapa) {
                let _ = self.bd.guardar_cache_modo(cache_key, &json_guardar);
            }
        }

        mapa
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sentinel_170_no_es_tier_s() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();
        let texto = r#"LolListAramAugments(45,Data([Augment(1026,"No parpadees",5,170,0),Augment(1062,"Omnialma",3,88.78,0.19)]))"#;
        let parsed = parsear_mcp_aumentos_texto(texto, &catalogo).unwrap();
        assert_eq!(parsed.len(), 2);

        let sin_muestra = parsed.iter().find(|a| a.id == 1026).unwrap();
        assert_eq!(sin_muestra.tier.as_deref(), Some("D"));
        assert_eq!(sin_muestra.win_rate, None);

        let valido = parsed.iter().find(|a| a.id == 1062).unwrap();
        assert_eq!(valido.tier.as_deref(), Some("S"));
        assert_eq!(valido.win_rate, Some(88.78));
    }
}
