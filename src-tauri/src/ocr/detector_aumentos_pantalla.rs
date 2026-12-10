/**
 * src-tauri/src/ocr/detector_aumentos_pantalla.rs
 * Motor de reconocimiento óptico de caracteres (OCR) para leer las 3 cartas de aumentos en pantalla.
 * Aplica escalado x3, binarización invertida (letras negras sobre fondo blanco) y matching difuso
 * mediante distancia Damerau-Levenshtein contra el catálogo oficial de aumentos.
 */

use crate::modos::servicio_aumentos_modo::{AumentoCatalogo, InfoAumento};
use image::{imageops, ImageBuffer, Rgba, RgbaImage};
use std::path::PathBuf;
use strsim::normalized_damerau_levenshtein;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResultadoCartaOcr {
    pub card_index: u8, // 1, 2 o 3
    pub augment: Option<InfoAumento>,
    pub raw_text: String,
    pub confidence: f64,
    pub crop_preview_data_url: Option<String>,
    pub error: Option<String>,
    #[serde(rename = "posXPct")]
    pub pos_x_pct: f32,
    #[serde(rename = "posYPct")]
    pub pos_y_pct: f32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResultadoEscaneoAugments {
    pub cards: [ResultadoCartaOcr; 3],
    pub best_card_index: Option<u8>,
    pub detected_at: u64,
    pub is_analyzing: bool,
}

/// Coordenadas porcentuales normalizadas para las 3 columnas sobre la caja 16:9
/// Centros exactos: 0.295 (Carta 1), 0.500 (Carta 2), 0.705 (Carta 3)
pub const COLUMNAS_CARTAS: [(f32, f32); 3] = [
    (0.215, 0.395), // Carta 1 (Izquierda)
    (0.410, 0.590), // Carta 2 (Centro)
    (0.605, 0.785), // Carta 3 (Derecha)
];

/// Sub-bandas verticales Y de título sobre la caja 16:9 (cubre tanto Arena como ARAM Caos)
pub const BANDAS_Y_TITULO: [(f32, f32); 2] = [
    (0.385, 0.495), // Banda Primaria exacta (Solo Título de la carta)
    (0.320, 0.520), // Banda Extendida (Título + margen superior/inferior)
];

/// Límites de la banda unificada de títulos sobre la caja 16:9
const BANDA_UNIFICADA_X: (f32, f32) = (0.12, 0.88);
const BANDA_UNIFICADA_Y: (f32, f32) = (0.32, 0.54);
const CENTROS_X_NOMINALES_PCT: [f32; 3] = [30.8, 50.0, 69.2];

#[derive(Debug, Clone)]
pub struct LineaOcr {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

/// Preprocesa el recorte aplicando escalado x3 suave (Triangle) e inversión de luminancia con estiramiento de contraste
pub fn preprocesar_recorte_suave_3x(recorte: &RgbaImage) -> RgbaImage {
    let nuevo_ancho = recorte.width() * 3;
    let nuevo_alto = recorte.height() * 3;
    let reescalado = imageops::resize(
        recorte,
        nuevo_ancho,
        nuevo_alto,
        imageops::FilterType::Triangle,
    );

    let mut dest: RgbaImage = ImageBuffer::new(nuevo_ancho, nuevo_alto);
    for (x, y, pixel) in reescalado.enumerate_pixels() {
        let lum = 0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
        // Estiramiento de contraste suave: fondo oscuro (< 65) -> 255 (blanco), letras claras (> 165) -> 0 (negro)
        let norm = ((lum - 65.0) / 100.0).clamp(0.0, 1.0);
        let inv = ((1.0 - norm) * 255.0).round() as u8;
        dest.put_pixel(x, y, Rgba([inv, inv, inv, 255]));
    }
    dest
}

/// Preprocesa el recorte aplicando escalado x3 y binarización invertida (letras negras '0' sobre fondo blanco '255')
pub fn preprocesar_recorte_invertido(recorte: &RgbaImage, escala: u32) -> RgbaImage {
    let nuevo_ancho = recorte.width() * escala;
    let nuevo_alto = recorte.height() * escala;

    let reescalado = imageops::resize(
        recorte,
        nuevo_ancho,
        nuevo_alto,
        imageops::FilterType::Nearest,
    );

    // Calcular histograma de luminancias para umbral adaptativo
    let mut lums: Vec<f32> = Vec::with_capacity((nuevo_ancho * nuevo_alto) as usize);
    for pixel in reescalado.pixels() {
        let lum = 0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
        lums.push(lum);
    }
    lums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx_p78 = (lums.len() as f32 * 0.75) as usize;
    let umbral = lums.get(idx_p78).cloned().unwrap_or(110.0).clamp(90.0, 160.0);

    let mut dest: RgbaImage = ImageBuffer::new(nuevo_ancho, nuevo_alto);
    for (x, y, pixel) in reescalado.enumerate_pixels() {
        let r = pixel[0];
        let g = pixel[1];
        let b = pixel[2];
        let lum = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;

        let es_dorado = r >= 130 && g >= 100 && r > b.saturating_add(15);
        let es_brillante = es_dorado || lum >= umbral;

        // INVERSIÓN: Letras brillantes -> NEGRO (0), Fondo oscuro -> BLANCO (255)
        let val = if es_brillante { 0u8 } else { 255u8 };
        dest.put_pixel(x, y, Rgba([val, val, val, 255]));
    }

    dest
}

/// Limpia puntuaciones y caracteres espurios de los bordes del texto OCR
pub fn limpiar_texto_ocr(texto: &str) -> String {
    let limpio = texto
        .replace(['\r', '\n', '|', '_', '~', '[', ']', '{', '}', '(', ')', '<', '>', '«', '»', '—', '°'], " ")
        .replace("  ", " ");
    limpio.trim().to_string()
}

/// Normaliza tildes y diacríticos para que errores menores de acentuación OCR no penalicen el emparejamiento
fn normalizar_sin_tildes(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            _ => c,
        })
        .collect()
}

/// Normalización tolerante a errores frecuentes de fuentes del juego en Windows OCR (`l`/`1`/`|` -> `i`, `0` -> `o`, `5` -> `s`)
pub fn normalizar_forma_ocr(texto: &str) -> String {
    normalizar_sin_tildes(texto)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            'l' | '1' | '|' => 'i',
            '0' => 'o',
            '5' => 's',
            _ => c,
        })
        .collect()
}

fn similitud_variante_nombre(linea_norm: &str, linea_forma: &str, cat_norm: &str) -> f64 {
    if cat_norm.is_empty() {
        return 0.0;
    }
    if linea_norm == cat_norm {
        return 1.0;
    }

    let contiene = if (cat_norm.len() >= 5 && linea_norm.contains(cat_norm))
        || (linea_norm.len() >= 8
            && linea_norm.len() * 10 >= cat_norm.len() * 7
            && cat_norm.contains(linea_norm))
    {
        0.88
    } else {
        0.0
    };

    let max_len = linea_norm.len().max(cat_norm.len());
    let min_len = linea_norm.len().min(cat_norm.len());
    if contiene == 0.0 && min_len * 100 < max_len * 58 {
        return 0.0;
    }

    let sim_base = normalized_damerau_levenshtein(linea_norm, cat_norm);
    let sim_forma = if sim_base >= 0.45 && sim_base < 0.90 && !linea_forma.is_empty() {
        let cat_forma = normalizar_forma_ocr(cat_norm);
        if !cat_forma.is_empty() {
            normalized_damerau_levenshtein(linea_forma, &cat_forma)
        } else {
            0.0
        }
    } else {
        0.0
    };

    sim_base.max(sim_forma).max(contiene)
}

fn mejor_similitud_normalizada(
    linea_norm: &str,
    linea_forma: &str,
    name_en: &str,
    name_es: &str,
    name_mx: &str,
) -> f64 {
    let s_en = similitud_variante_nombre(linea_norm, linea_forma, name_en);
    let s_es = if !name_es.is_empty() && name_es != name_en {
        similitud_variante_nombre(linea_norm, linea_forma, name_es)
    } else {
        0.0
    };
    let s_mx = if !name_mx.is_empty() && name_mx != name_es && name_mx != name_en {
        similitud_variante_nombre(linea_norm, linea_forma, name_mx)
    } else {
        0.0
    };
    s_en.max(s_es).max(s_mx)
}

fn mejor_similitud_item(
    linea_norm: &str,
    linea_forma: &str,
    item: &AumentoCatalogo,
) -> Option<f64> {
    let name_en = normalizar_sin_tildes(item.name.trim());
    if name_en.len() < 3 {
        return None;
    }
    let name_es = normalizar_sin_tildes(item.name_es.as_deref().unwrap_or("").trim());
    if name_es.contains("blankname") || name_es.contains("_generic_") {
        return None;
    }
    let name_mx = normalizar_sin_tildes(item.name_es_mx.as_deref().unwrap_or("").trim());

    Some(mejor_similitud_normalizada(
        linea_norm,
        linea_forma,
        &name_en,
        &name_es,
        &name_mx,
    ))
}

/// Empareja un texto crudo de OCR contra el catálogo de aumentos usando matching de líneas y Damerau-Levenshtein (en_US + es_ES + es_MX)
pub fn emparejar_aumento_en_catalogo(
    texto_crudo: &str,
    catalogo: &[AumentoCatalogo],
    rareza_visual: Option<&str>,
) -> (Option<AumentoCatalogo>, f64) {
    if texto_crudo.trim().is_empty() {
        return (None, 0.0);
    }

    let lineas: Vec<String> = texto_crudo
        .lines()
        .map(|l| normalizar_sin_tildes(&limpiar_texto_ocr(l)))
        .filter(|l| l.len() >= 4 && l.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .collect();

    if lineas.is_empty() {
        return (None, 0.0);
    }

    let texto_completo = normalizar_sin_tildes(&limpiar_texto_ocr(texto_crudo));
    let lineas_forma: Vec<String> = lineas.iter().map(|l| normalizar_forma_ocr(l)).collect();

    let mut mejor_aumento: Option<AumentoCatalogo> = None;
    let mut mejor_score = 0.0f64;

    for item in catalogo {
        let name_en = normalizar_sin_tildes(item.name.trim());
        let name_es = normalizar_sin_tildes(item.name_es.as_deref().unwrap_or("").trim());
        let name_mx = normalizar_sin_tildes(item.name_es_mx.as_deref().unwrap_or("").trim());

        if name_en.len() < 3 || name_es.contains("blankname") || name_es.contains("_generic_") {
            continue;
        }

        let mut item_max_sim = 0.0f64;

        // 1. Evaluar coincidencia línea por línea sin re-normalizar
        for (idx, linea) in lineas.iter().enumerate() {
            let best = mejor_similitud_normalizada(
                linea,
                &lineas_forma[idx],
                &name_en,
                &name_es,
                &name_mx,
            );
            if best > item_max_sim {
                item_max_sim = best;
            }
        }

        // 2. Si las 2 primeras líneas se combinaron (título de 2 renglones)
        if lineas.len() >= 2 {
            let combinadas = format!("{} {}", lineas[0], lineas[1]);
            let combinadas_forma = normalizar_forma_ocr(&combinadas);
            let best = mejor_similitud_normalizada(
                &combinadas,
                &combinadas_forma,
                &name_en,
                &name_es,
                &name_mx,
            );
            if best > item_max_sim {
                item_max_sim = best;
            }
        }

        // 3. Contención exacta del nombre completo (>= 6 caracteres) en el texto
        for cand in [&name_en, &name_es, &name_mx] {
            if cand.len() >= 6 && texto_completo.contains(cand.as_str()) {
                item_max_sim = item_max_sim.max(0.85);
            }
        }

        let refuerzo_rareza = if let (Some(r_vis), Some(r_cat)) = (rareza_visual, item.rarity.as_deref()) {
            if r_vis.eq_ignore_ascii_case(r_cat) { 0.05 } else { 0.0 }
        } else {
            0.0
        };

        let score_final = item_max_sim + refuerzo_rareza;
        if score_final > mejor_score {
            mejor_score = score_final;
            mejor_aumento = Some(item.clone());
        }
    }

    // Umbral estricto para evitar que ruido del mapa coincida con aumentos reales
    let umbral_minimo = 0.72;
    if mejor_score >= umbral_minimo {
        (mejor_aumento, mejor_score)
    } else {
        (None, mejor_score)
    }
}

fn mejor_item_para_linea(
    texto_limpio: &str,
    catalogo: &[AumentoCatalogo],
    umbral: f64,
    omitir_ids: &[i64],
) -> Option<(AumentoCatalogo, f64)> {
    let linea_norm = normalizar_sin_tildes(texto_limpio);
    if linea_norm.len() < 4 || linea_norm.chars().filter(|c| c.is_alphabetic()).count() < 4 {
        return None;
    }
    let linea_forma = normalizar_forma_ocr(&linea_norm);

    let mut mejor: Option<(AumentoCatalogo, f64)> = None;
    for item in catalogo {
        if omitir_ids.contains(&item.id) {
            continue;
        }
        let Some(sim) = mejor_similitud_item(&linea_norm, &linea_forma, item) else {
            continue;
        };
        let min_len = item
            .name
            .len()
            .min(item.name_es.as_ref().map(|s| s.len()).unwrap_or(usize::MAX))
            .min(item.name_es_mx.as_ref().map(|s| s.len()).unwrap_or(usize::MAX));
        let req = if min_len < 6 { umbral.max(0.85) } else { umbral };
        if sim >= req && mejor.as_ref().map(|m| sim > m.1).unwrap_or(true) {
            mejor = Some((item.clone(), sim));
        }
    }
    mejor
}

/// Empareja todas las líneas leídas en la banda unificada de títulos filtrando por fila alineada
/// y columnas diferenciadas. Devuelve `(slot_idx 0..=2, AumentoCatalogo, score, x_norm, y_norm, raw_text)`.
pub fn emparejar_lineas_banda_titulo(
    lineas: &[LineaOcr],
    catalogo: &[AumentoCatalogo],
) -> Vec<(usize, AumentoCatalogo, f64, f32, f32, String)> {
    #[derive(Clone)]
    struct Hit {
        item: AumentoCatalogo,
        score: f64,
        x: f32,
        y: f32,
        h: f32,
        raw: String,
    }

    let mut hits: Vec<Hit> = Vec::new();
    for (i, l) in lineas.iter().enumerate() {
        let limpio = limpiar_texto_ocr(&l.text);
        let mut mejor_hit: Option<Hit> = mejor_item_para_linea(&limpio, catalogo, 0.72, &[]).map(
            |(item, score)| Hit {
                item,
                score,
                x: l.x,
                y: l.y,
                h: l.h,
                raw: l.text.clone(),
            },
        );

        // Soportar títulos divididos en 2 renglones consecutivos dentro de la misma columna
        if let Some(next) = lineas.get(i + 1) {
            if (next.x - l.x).abs() < 0.10 && (next.y - l.y).abs() < l.h.max(0.05) * 2.8 {
                let comb = limpiar_texto_ocr(&format!("{} {}", l.text, next.text));
                if let Some((item2, score2)) = mejor_item_para_linea(&comb, catalogo, 0.72, &[]) {
                    if mejor_hit.as_ref().map(|h| score2 > h.score).unwrap_or(true) {
                        mejor_hit = Some(Hit {
                            item: item2,
                            score: score2,
                            x: (l.x + next.x) * 0.5,
                            y: l.y,
                            h: l.h,
                            raw: comb,
                        });
                    }
                }
            }
        }

        if let Some(h) = mejor_hit {
            hits.push(h);
        }
    }

    // Deduplicar por ID conservando el mejor score
    let mut por_id: std::collections::HashMap<i64, Hit> = std::collections::HashMap::new();
    for h in hits {
        por_id
            .entry(h.item.id)
            .and_modify(|prev| {
                if h.score > prev.score {
                    *prev = h.clone();
                }
            })
            .or_insert(h);
    }

    let mut ordenados: Vec<Hit> = por_id.into_values().collect();
    ordenados.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));

    // Agrupar por columna (`|x1 - x2| < 0.12`)
    let mut cols: Vec<Hit> = Vec::new();
    for h in ordenados {
        if let Some(last) = cols.last_mut() {
            if (h.x - last.x).abs() < 0.12 {
                if h.score > last.score {
                    *last = h;
                }
                continue;
            }
        }
        cols.push(h);
    }

    let misma_fila = |a: &Hit, b: &Hit| -> bool {
        (a.y - b.y).abs() <= a.h.max(b.h).max(0.07) * 2.2
    };

    // Seleccionar la fila horizontal con mayor cantidad de cartas (máximo 3)
    let mut mejor_fila: Vec<usize> = Vec::new();
    let mut mejor_suma = -1.0f64;
    for anchor in &cols {
        let fila: Vec<usize> = (0..cols.len())
            .filter(|&idx| misma_fila(anchor, &cols[idx]))
            .collect();
        let suma: f64 = fila.iter().map(|&idx| cols[idx].score).sum();
        if fila.len() > mejor_fila.len() || (fila.len() == mejor_fila.len() && suma > mejor_suma) {
            mejor_fila = fila;
            mejor_suma = suma;
        }
    }

    let mut seleccionados: Vec<Hit> = mejor_fila
        .into_iter()
        .map(|idx| cols[idx].clone())
        .take(3)
        .collect();

    // Recuperación de 3ª carta cuando ya hay 2 alineadas en la misma fila
    if seleccionados.len() == 2 {
        let a = &seleccionados[0];
        let b = &seleccionados[1];
        let omitir = [a.item.id, b.item.id];
        let mut tercera: Option<Hit> = None;

        for l in lineas {
            let dummy = Hit {
                item: a.item.clone(),
                score: 0.0,
                x: l.x,
                y: l.y,
                h: l.h,
                raw: l.text.clone(),
            };
            if misma_fila(&dummy, a)
                && misma_fila(&dummy, b)
                && (l.x - a.x).abs() >= 0.12
                && (l.x - b.x).abs() >= 0.12
            {
                let limpio = limpiar_texto_ocr(&l.text);
                if let Some((item3, score3)) = mejor_item_para_linea(&limpio, catalogo, 0.62, &omitir) {
                    if tercera.as_ref().map(|t| score3 > t.score).unwrap_or(true) {
                        tercera = Some(Hit {
                            item: item3,
                            score: score3,
                            x: l.x,
                            y: l.y,
                            h: l.h,
                            raw: l.text.clone(),
                        });
                    }
                }
            }
        }
        if let Some(t) = tercera {
            seleccionados.push(t);
            seleccionados.sort_by(|x, y| x.x.partial_cmp(&y.x).unwrap_or(std::cmp::Ordering::Equal));
        }
    }

    // Asignar slots únicos (0=izq < 0.37, 1=centro 0.37..0.63, 2=der >= 0.63), evitando colisiones
    let mut usados = [false; 3];
    let mut salida = Vec::with_capacity(seleccionados.len());
    for h in seleccionados {
        let deseado = if h.x < 0.37 {
            0usize
        } else if h.x < 0.63 {
            1usize
        } else {
            2usize
        };
        let slot = if !usados[deseado] {
            deseado
        } else {
            // Elegir el slot libre más cercano
            [0usize, 1, 2]
                .into_iter()
                .filter(|&s| !usados[s])
                .min_by(|&s1, &s2| {
                    let c1 = match s1 {
                        0 => 0.25f32,
                        1 => 0.50f32,
                        _ => 0.75f32,
                    };
                    let c2 = match s2 {
                        0 => 0.25f32,
                        1 => 0.50f32,
                        _ => 0.75f32,
                    };
                    (h.x - c1)
                        .abs()
                        .partial_cmp(&(h.x - c2).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(deseado)
        };
        usados[slot] = true;
        salida.push((slot, h.item, h.score, h.x, h.y, h.raw));
    }

    salida
}

/// Guarda en scratch/ocr-debug/ la captura y los recortes preprocesados si está habilitado el modo debug
pub fn guardar_debug_ocr(
    nombre_archivo: &str,
    img_binarizada: &RgbaImage,
) {
    let dir = PathBuf::from("scratch/ocr-debug");
    std::fs::create_dir_all(&dir).ok();
    let ruta = dir.join(nombre_archivo);
    img_binarizada.save(&ruta).ok();
}

/// Ejecuta OCR sobre una imagen binarizada utilizando Windows.Media.Ocr en Windows 10/11
#[cfg(target_os = "windows")]
fn reconocer_con_idioma_opcional(img: &RgbaImage, idioma_bcp47: Option<&str>) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    let engine = if let Some(tag) = idioma_bcp47 {
        let h_tag = HSTRING::from(tag);
        let lang = Language::CreateLanguage(&h_tag)
            .map_err(|e| format!("Idioma {} inválido: {}", tag, e))?;
        if !OcrEngine::IsLanguageSupported(&lang).unwrap_or(false) {
            return Err(format!("Idioma OCR {} no instalado", tag));
        }
        OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|e| format!("Error OcrEngine {}: {}", tag, e))?
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("Error OcrEngine perfil: {}", e))?
    };

    let ancho = img.width();
    let alto = img.height();

    let mut bgra_bytes = Vec::with_capacity((ancho * alto * 4) as usize);
    for pixel in img.pixels() {
        bgra_bytes.push(pixel[2]); // B
        bgra_bytes.push(pixel[1]); // G
        bgra_bytes.push(pixel[0]); // R
        bgra_bytes.push(pixel[3]); // A
    }

    let writer = DataWriter::new().map_err(|e| format!("Error creando DataWriter: {}", e))?;
    writer
        .WriteBytes(&bgra_bytes)
        .map_err(|e| format!("Error escribiendo bytes: {}", e))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| format!("Error DetachBuffer: {}", e))?;

    let software_bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        ancho as i32,
        alto as i32,
    )
    .map_err(|e| format!("Error SoftwareBitmap: {}", e))?;

    let op = engine
        .RecognizeAsync(&software_bitmap)
        .map_err(|e| e.to_string())?;
    let resultado = op.get().map_err(|e| e.to_string())?;
    let texto = resultado.Text().map_err(|e| e.to_string())?.to_string();

    Ok(texto)
}

#[cfg(target_os = "windows")]
pub fn reconocer_texto_windows_ocr(img: &RgbaImage) -> Result<String, String> {
    if let Ok(txt) = reconocer_con_idioma_opcional(img, None) {
        if !txt.trim().is_empty() {
            return Ok(txt);
        }
    }
    for tag in ["en-US", "es-MX", "es-ES"] {
        if let Ok(txt) = reconocer_con_idioma_opcional(img, Some(tag)) {
            if !txt.trim().is_empty() {
                return Ok(txt);
            }
        }
    }
    reconocer_con_idioma_opcional(img, None)
}

#[cfg(target_os = "windows")]
fn reconocer_lineas_con_idioma(img: &RgbaImage, idioma_bcp47: Option<&str>) -> Result<Vec<LineaOcr>, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    let engine = if let Some(tag) = idioma_bcp47 {
        let h_tag = HSTRING::from(tag);
        let lang = Language::CreateLanguage(&h_tag)
            .map_err(|e| format!("Idioma {} inválido: {}", tag, e))?;
        if !OcrEngine::IsLanguageSupported(&lang).unwrap_or(false) {
            return Err(format!("Idioma OCR {} no instalado", tag));
        }
        OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|e| format!("Error OcrEngine {}: {}", tag, e))?
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("Error OcrEngine perfil: {}", e))?
    };

    let ancho = img.width();
    let alto = img.height();
    if ancho == 0 || alto == 0 {
        return Ok(vec![]);
    }

    let mut bgra_bytes = Vec::with_capacity((ancho * alto * 4) as usize);
    for pixel in img.pixels() {
        bgra_bytes.push(pixel[2]); // B
        bgra_bytes.push(pixel[1]); // G
        bgra_bytes.push(pixel[0]); // R
        bgra_bytes.push(pixel[3]); // A
    }

    let writer = DataWriter::new().map_err(|e| format!("Error creando DataWriter: {}", e))?;
    writer
        .WriteBytes(&bgra_bytes)
        .map_err(|e| format!("Error escribiendo bytes: {}", e))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| format!("Error DetachBuffer: {}", e))?;

    let software_bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        ancho as i32,
        alto as i32,
        BitmapAlphaMode::Ignore,
    )
    .map_err(|e| format!("Error SoftwareBitmap: {}", e))?;

    let op = engine
        .RecognizeAsync(&software_bitmap)
        .map_err(|e| e.to_string())?;
    let resultado = op.get().map_err(|e| e.to_string())?;
    let mut out = Vec::new();

    if let Ok(lines) = resultado.Lines() {
        for line in lines {
            let text = line.Text().map(|t| t.to_string()).unwrap_or_default();
            if text.trim().is_empty() {
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, 0.0f32, 0.0f32);
            if let Ok(words) = line.Words() {
                for word in words {
                    if let Ok(r) = word.BoundingRect() {
                        x0 = x0.min(r.X);
                        y0 = y0.min(r.Y);
                        x1 = x1.max(r.X + r.Width);
                        y1 = y1.max(r.Y + r.Height);
                    }
                }
            }
            if x1 > 0.0 {
                out.push(LineaOcr {
                    text,
                    x: (x0 + x1) * 0.5 / ancho as f32,
                    y: (y0 + y1) * 0.5 / alto as f32,
                    h: (y1 - y0).max(1.0) / alto as f32,
                });
            }
        }
    }

    Ok(out)
}

#[cfg(target_os = "windows")]
pub fn reconocer_lineas_windows_ocr(img: &RgbaImage) -> Result<Vec<LineaOcr>, String> {
    if let Ok(lineas) = reconocer_lineas_con_idioma(img, None) {
        if !lineas.is_empty() {
            return Ok(lineas);
        }
    }
    for tag in ["en-US", "es-MX", "es-ES"] {
        if let Ok(lineas) = reconocer_lineas_con_idioma(img, Some(tag)) {
            if !lineas.is_empty() {
                return Ok(lineas);
            }
        }
    }
    reconocer_lineas_con_idioma(img, None)
}

#[cfg(not(target_os = "windows"))]
pub fn reconocer_texto_windows_ocr(_img: &RgbaImage) -> Result<String, String> {
    Ok("".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn reconocer_lineas_windows_ocr(_img: &RgbaImage) -> Result<Vec<LineaOcr>, String> {
    Ok(vec![])
}

fn construir_info_aumento(
    c: AumentoCatalogo,
    aumentos_campeon: Option<&[InfoAumento]>,
) -> InfoAumento {
    let tier_por_rareza = match c.rarity.as_deref().unwrap_or("silver") {
        "prismatic" => "A".to_string(),
        "gold" => "B".to_string(),
        _ => "C".to_string(),
    };

    let (tier_calc, pick_rate_calc, win_rate_calc) = if let Some(stats) = aumentos_campeon {
        let coincide = |a: &&InfoAumento| {
            a.id == c.id
                || a.name.eq_ignore_ascii_case(&c.name)
                || (a.name_es.is_some() && a.name_es == c.name_es)
                || (a.name_es_mx.is_some() && a.name_es_mx == c.name_es_mx)
        };
        if let Some(encontrado) = stats
            .iter()
            .find(|a| coincide(a) && a.win_rate.is_some())
            .or_else(|| stats.iter().find(coincide))
        {
            (
                encontrado.tier.clone().or(Some(tier_por_rareza)),
                encontrado.pick_rate,
                encontrado.win_rate,
            )
        } else {
            (Some(tier_por_rareza), None, None)
        }
    } else {
        (Some(tier_por_rareza), None, None)
    };

    InfoAumento {
        id: c.id,
        key: c.key,
        name: c.name,
        name_es: c.name_es,
        name_es_mx: c.name_es_mx,
        rarity: c.rarity,
        icon_url: c.icon_url,
        desc: c.desc,
        desc_es: c.desc_es,
        tier: tier_calc,
        pick_rate: pick_rate_calc,
        win_rate: win_rate_calc,
    }
}

/// Escanea una sola carta (índice 0, 1 o 2) en pantalla como respaldo ante animación o brillo extremo
pub fn escanear_carta_individual_en_pantalla(
    img: &RgbaImage,
    caja16a9: crate::ocr::detector_panel_aumentos::Rectangulo,
    idx: usize,
    pos_x_pct: f32,
    pos_y_pct: f32,
    catalogo: &[AumentoCatalogo],
    aumentos_campeon: Option<&[InfoAumento]>,
) -> ResultadoCartaOcr {
    let card_index = (idx + 1) as u8;
    let (x_min_f, x_max_f) = COLUMNAS_CARTAS[idx];

    let crop_x = (caja16a9.x as f32 + x_min_f * caja16a9.width as f32).round() as u32;
    let crop_w = ((x_max_f - x_min_f) * caja16a9.width as f32).round() as u32;

    // Banda Primaria exacta del título
    let y_min_p = BANDAS_Y_TITULO[0].0;
    let y_max_p = BANDAS_Y_TITULO[0].1;
    let crop_y_p = (caja16a9.y as f32 + y_min_p * caja16a9.height as f32).round() as u32;
    let crop_h_p = ((y_max_p - y_min_p) * caja16a9.height as f32).round() as u32;

    let safe_x = crop_x.min(img.width().saturating_sub(1));
    let safe_w = crop_w.min(img.width().saturating_sub(safe_x));
    let safe_y_p = crop_y_p.min(img.height().saturating_sub(1));
    let safe_h_p = crop_h_p.min(img.height().saturating_sub(safe_y_p));

    if safe_w < 10 || safe_h_p < 10 {
        return ResultadoCartaOcr {
            card_index,
            augment: None,
            raw_text: String::new(),
            confidence: 0.0,
            crop_preview_data_url: None,
            error: Some("Área de recorte inválida".to_string()),
            pos_x_pct,
            pos_y_pct,
        };
    }

    // Pasada 1: Recorte primario en color suave (sin destrucción por umbral)
    let recorte_primario = imageops::crop_imm(img, safe_x, safe_y_p, safe_w, safe_h_p).to_image();
    let escala_color = (220.0 / safe_h_p as f32).clamp(1.2, 2.5);
    let recorte_color_3x = imageops::resize(
        &recorte_primario,
        ((safe_w as f32 * escala_color).round() as u32).max(16),
        ((safe_h_p as f32 * escala_color).round() as u32).max(16),
        imageops::FilterType::Triangle,
    );

    let mut mejor_raw_text = String::new();
    let mut mejor_match: Option<AumentoCatalogo> = None;
    let mut mejor_conf = 0.0f64;
    let mut ultimo_err: Option<String> = None;

    match reconocer_texto_windows_ocr(&recorte_color_3x) {
        Ok(txt) => {
            let (m, c) = emparejar_aumento_en_catalogo(&txt, catalogo, None);
            mejor_raw_text = txt;
            mejor_match = m;
            mejor_conf = c;
        }
        Err(e) => {
            ultimo_err = Some(e);
        }
    }

    // Pasada 2: Estiramiento suave x3 si la confianza aún es < 0.78
    if mejor_conf < 0.78 {
        let prep_suave = preprocesar_recorte_suave_3x(&recorte_primario);
        if let Ok(txt_s) = reconocer_texto_windows_ocr(&prep_suave) {
            let (m_s, c_s) = emparejar_aumento_en_catalogo(&txt_s, catalogo, None);
            if c_s > mejor_conf {
                mejor_raw_text = txt_s;
                mejor_match = m_s;
                mejor_conf = c_s;
            }
        }
    }

    // Pasada 3 (Fallback): Banda extendida con binarización adaptativa x3
    if mejor_conf < 0.78 {
        let y_min_e = BANDAS_Y_TITULO[1].0;
        let y_max_e = BANDAS_Y_TITULO[1].1;
        let crop_y_e = (caja16a9.y as f32 + y_min_e * caja16a9.height as f32).round() as u32;
        let crop_h_e = ((y_max_e - y_min_e) * caja16a9.height as f32).round() as u32;
        let safe_y_e = crop_y_e.min(img.height().saturating_sub(1));
        let safe_h_e = crop_h_e.min(img.height().saturating_sub(safe_y_e));

        if safe_h_e >= 10 {
            let recorte_ext = imageops::crop_imm(img, safe_x, safe_y_e, safe_w, safe_h_e).to_image();
            let prep_bin = preprocesar_recorte_invertido(&recorte_ext, 3);
            if let Ok(txt2) = reconocer_texto_windows_ocr(&prep_bin) {
                let (m2, c2) = emparejar_aumento_en_catalogo(&txt2, catalogo, None);
                if c2 > mejor_conf {
                    mejor_raw_text = txt2;
                    mejor_match = m2;
                    mejor_conf = c2;
                }
            }
        }
    }

    let augment_info = mejor_match.map(|c| construir_info_aumento(c, aumentos_campeon));

    ResultadoCartaOcr {
        card_index,
        augment: augment_info,
        raw_text: mejor_raw_text,
        confidence: mejor_conf,
        crop_preview_data_url: None,
        error: if mejor_conf > 0.0 { None } else { ultimo_err },
        pos_x_pct,
        pos_y_pct,
    }
}

/// Calcula el índice (1, 2 o 3) del mejor aumento entre las 3 cartas según tier y winRate de OP.GG
pub fn recalcular_mejor_carta(cartas: &[ResultadoCartaOcr; 3]) -> Option<u8> {
    let mut best_card_index = None;
    let mut max_score = -1.0f64;

    fn calcular_peso_tier(tier: Option<&str>, win_rate: Option<f64>) -> f64 {
        let base_tier = match tier {
            Some("S+") => 95.0,
            Some("S") => 90.0,
            Some("A") => 75.0,
            Some("B") => 60.0,
            Some("C") => 45.0,
            Some("D") => 30.0,
            Some("F") => 15.0,
            _ => 50.0,
        };
        if let Some(wr) = win_rate {
            // Priorizar aumentos con estadísticas reales de OP.GG para este campeón sobre estimaciones sin muestra
            let bonus_opgg = if base_tier >= 60.0 { 22.0 } else { 8.0 };
            base_tier * 0.55 + wr * 0.65 + bonus_opgg
        } else {
            base_tier * 0.85
        }
    }

    for c in cartas {
        if let Some(aug) = &c.augment {
            let score = calcular_peso_tier(aug.tier.as_deref(), aug.win_rate);
            if score > max_score {
                max_score = score;
                best_card_index = Some(c.card_index);
            }
        }
    }

    best_card_index
}

/// Realiza el escaneo de las 3 cartas visibles usando banda unificada de títulos + respaldo por columna
pub fn escanear_tres_cartas_en_pantalla(
    img: &RgbaImage,
    caja16a9: crate::ocr::detector_panel_aumentos::Rectangulo,
    catalogo: &[AumentoCatalogo],
    aumentos_campeon: Option<&[InfoAumento]>,
) -> ResultadoEscaneoAugments {
    let bx = (caja16a9.x as f32 + BANDA_UNIFICADA_X.0 * caja16a9.width as f32).round() as u32;
    let bw = ((BANDA_UNIFICADA_X.1 - BANDA_UNIFICADA_X.0) * caja16a9.width as f32).round() as u32;
    let by = (caja16a9.y as f32 + BANDA_UNIFICADA_Y.0 * caja16a9.height as f32).round() as u32;
    let bh = ((BANDA_UNIFICADA_Y.1 - BANDA_UNIFICADA_Y.0) * caja16a9.height as f32).round() as u32;

    let safe_bx = bx.min(img.width().saturating_sub(1));
    let safe_bw = bw.min(img.width().saturating_sub(safe_bx));
    let safe_by = by.min(img.height().saturating_sub(1));
    let safe_bh = bh.min(img.height().saturating_sub(safe_by));

    let mut cards: [Option<ResultadoCartaOcr>; 3] = [None, None, None];
    let mut top_y_detectado: Option<f32> = None;
    let mut hits_banda_count = 0usize;

    // Etapa 1: Escaneo completo de la banda de títulos en color suave (máx 2400px de ancho)
    if safe_bw >= 64 && safe_bh >= 24 && img.width() > 0 && img.height() > 0 {
        let recorte_banda = imageops::crop_imm(img, safe_bx, safe_by, safe_bw, safe_bh).to_image();
        let escala = (320.0 / safe_bh as f32)
            .clamp(0.75, 2.0)
            .min(2400.0 / safe_bw as f32);
        let nw = ((safe_bw as f32 * escala).round() as u32).max(64);
        let nh = ((safe_bh as f32 * escala).round() as u32).max(32);
        let banda_escalada = imageops::resize(&recorte_banda, nw, nh, imageops::FilterType::Triangle);

        if let Ok(lineas) = reconocer_lineas_windows_ocr(&banda_escalada) {
            let matches = emparejar_lineas_banda_titulo(&lineas, catalogo);
            hits_banda_count = matches.len();
            for (slot, item, score, norm_x, norm_y, raw_text) in matches {
                if slot < 3 {
                    let abs_x_px = safe_bx as f32 + norm_x * safe_bw as f32;
                    let abs_y_px = safe_by as f32 + norm_y * safe_bh as f32;
                    let pos_x_pct = (abs_x_px / img.width() as f32) * 100.0;
                    let title_y_pct = (abs_y_px / img.height() as f32) * 100.0;
                    let pos_y_pct = (title_y_pct - 19.0).clamp(17.5, 27.5);
                    top_y_detectado = Some(pos_y_pct);

                    cards[slot] = Some(ResultadoCartaOcr {
                        card_index: (slot + 1) as u8,
                        augment: Some(construir_info_aumento(item, aumentos_campeon)),
                        raw_text,
                        confidence: score,
                        crop_preview_data_url: None,
                        error: None,
                        pos_x_pct,
                        pos_y_pct,
                    });
                }
            }
        }
    }

    // Etapa 2: Respaldo dirigido únicamente para los slots faltantes (sin solapar el juego)
    let fallback_y = top_y_detectado.unwrap_or(23.0);
    if hits_banda_count < 3 {
        for idx in 0..3 {
            if cards[idx].is_none() {
                cards[idx] = Some(escanear_carta_individual_en_pantalla(
                    img,
                    caja16a9,
                    idx,
                    CENTROS_X_NOMINALES_PCT[idx],
                    fallback_y,
                    catalogo,
                    aumentos_campeon,
                ));
            }
        }
    }

    let c0 = cards[0].take().unwrap_or_else(|| {
        escanear_carta_individual_en_pantalla(
            img,
            caja16a9,
            0,
            CENTROS_X_NOMINALES_PCT[0],
            fallback_y,
            catalogo,
            aumentos_campeon,
        )
    });
    let c1 = cards[1].take().unwrap_or_else(|| {
        escanear_carta_individual_en_pantalla(
            img,
            caja16a9,
            1,
            CENTROS_X_NOMINALES_PCT[1],
            fallback_y,
            catalogo,
            aumentos_campeon,
        )
    });
    let c2 = cards[2].take().unwrap_or_else(|| {
        escanear_carta_individual_en_pantalla(
            img,
            caja16a9,
            2,
            CENTROS_X_NOMINALES_PCT[2],
            fallback_y,
            catalogo,
            aumentos_campeon,
        )
    });

    let final_cards = [c0, c1, c2];
    let best_card_index = recalcular_mejor_carta(&final_cards);

    let detected_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    ResultadoEscaneoAugments {
        cards: final_cards,
        best_card_index,
        detected_at,
        is_analyzing: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modos::CATALOGO_AUMENTOS_RAW;
    use std::time::Instant;

    #[test]
    fn test_preprocesamiento_invertido_letras_negras_fondo_blanco() {
        let w = 40;
        let h = 20;
        let mut img: RgbaImage = ImageBuffer::new(w, h);

        // Fondo oscuro (RGB 20, 25, 35)
        for pixel in img.pixels_mut() {
            *pixel = Rgba([20, 25, 35, 255]);
        }

        // Título con texto claro dorado en el centro (RGB 240, 220, 160)
        for x in 10..30 {
            for y in 8..12 {
                img.put_pixel(x, y, Rgba([240, 220, 160, 255]));
            }
        }

        let preprocesada = preprocesar_recorte_invertido(&img, 2);

        // Verificar polaridad:
        // Las letras deben ser NEGRAS (0, 0, 0)
        let pixel_letra = preprocesada.get_pixel(30, 20);
        assert_eq!(pixel_letra[0], 0);
        assert_eq!(pixel_letra[1], 0);
        assert_eq!(pixel_letra[2], 0);

        // El fondo debe ser BLANCO (255, 255, 255)
        let pixel_fondo = preprocesada.get_pixel(2, 2);
        assert_eq!(pixel_fondo[0], 255);
        assert_eq!(pixel_fondo[1], 255);
        assert_eq!(pixel_fondo[2], 255);
    }

    #[test]
    fn test_emparejamiento_real_catalogo_damerau_levenshtein() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();
        assert!(catalogo.len() >= 500, "El catálogo oficial debe contener > 500 aumentos");

        let t0 = Instant::now();
        // Prueba con nombre en español con leve ruido OCR
        let (match_es, score_es) = emparejar_aumento_en_catalogo("Verdugo de gigantes", &catalogo, None);
        let elapsed = t0.elapsed();

        assert!(match_es.is_some());
        assert!(score_es >= 0.85, "El score debe ser >= 0.85");
        assert!(elapsed.as_millis() < 100, "El emparejamiento debe tardar < 100ms en modo debug (tardó {:?})", elapsed);

        // Prueba con nombre en inglés exacto
        let (match_en, score_en) = emparejar_aumento_en_catalogo("Hybrid", &catalogo, Some("silver"));
        assert!(match_en.is_some());
        assert_eq!(match_en.unwrap().name, "Hybrid");
        assert!(score_en >= 0.90);
    }

    #[test]
    fn test_emparejamiento_cartas_reales_screenshot_multilinea() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();

        // Carta 1: Spin Me Right Round
        let raw_c1 = "Spin Me Right Round\nGeneral\nReplace a Summoner Spell with Heroic Swing.";
        let (match_c1, score_c1) = emparejar_aumento_en_catalogo(raw_c1, &catalogo, Some("silver"));
        assert!(match_c1.is_some(), "Debe emparejar Spin Me Right Round");
        assert_eq!(match_c1.unwrap().name, "Spin Me Right Round");
        assert!(score_c1 >= 0.85);

        // Carta 2: Kill Secured
        let raw_c2 = "Kill Secured\nSpeed\nGain increased Movement Speed towards enemies at low Health.";
        let (match_c2, score_c2) = emparejar_aumento_en_catalogo(raw_c2, &catalogo, Some("silver"));
        assert!(match_c2.is_some(), "Debe emparejar Kill Secured");
        assert_eq!(match_c2.unwrap().name, "Kill Secured");
        assert!(score_c2 >= 0.85);

        // Carta 3: Veil of Warding
        let raw_c3 = "Veil of Warding\nUtility\nGain a Spell Shield every 30 seconds that blocks the next enemy Ability.";
        let (match_c3, score_c3) = emparejar_aumento_en_catalogo(raw_c3, &catalogo, Some("silver"));
        assert!(match_c3.is_some(), "Debe emparejar Veil of Warding");
        assert_eq!(match_c3.unwrap().name, "Veil of Warding");
        assert!(score_c3 >= 0.85);
    }

    #[test]
    fn test_rechazo_ruido_ocr_corto_sin_falso_positivo_yunque() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();

        // Fragmentos cortos de ruido que antes activaban `name_es.contains(linea)` contra "Obtienes 1 yunque de estadísticas"
        for ruido in ["obt", "1 y", "est", "de ", "uno", "110 743", "enemy", "slain"] {
            let (m, score) = emparejar_aumento_en_catalogo(ruido, &catalogo, None);
            assert!(
                m.is_none(),
                "El fragmento de ruido '{}' no debe emparejar ningún aumento (emparejó {:?} con score {})",
                ruido,
                m.map(|x| x.name),
                score
            );
        }
    }

    #[test]
    fn test_emparejamiento_nombres_latam_es_mx() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();

        let (m1, s1) = emparejar_aumento_en_catalogo("Daño Habilidoso", &catalogo, None);
        assert!(m1.is_some(), "Debe reconocer Daño Habilidoso (es_MX)");
        let m1_item = m1.unwrap();
        assert_eq!(m1_item.name, "ADAPt");
        assert!([205, 1205].contains(&m1_item.id));
        assert!(s1 >= 0.85);

        let (m2, s2) = emparejar_aumento_en_catalogo("Grandes jugadas", &catalogo, None);
        assert!(m2.is_some(), "Debe reconocer Grandes jugadas (es_MX)");
        let m2_item = m2.unwrap();
        assert_eq!(m2_item.name, "Big Brain");
        assert!([180, 1180].contains(&m2_item.id));
        assert!(s2 >= 0.85);

        let (m3, s3) = emparejar_aumento_en_catalogo("Baile de Duelista", &catalogo, None);
        assert!(m3.is_some(), "Debe reconocer Baile de Duelista (es_MX)");
        let m3_item = m3.unwrap();
        assert_eq!(m3_item.name, "Blade Waltz");
        assert!([6, 1006].contains(&m3_item.id));
        assert!(s3 >= 0.85);
    }

    #[test]
    fn test_banda_unificada_con_recuperacion_tercera_carta_y_rechazo_chat() {
        let catalogo: Vec<AumentoCatalogo> = serde_json::from_str(CATALOGO_AUMENTOS_RAW).unwrap();
        let lineas = vec![
            // Ruido superior de chat en otra altura Y (debe ser descartado por no compartir fila)
            LineaOcr { text: "Pacto ominoso".into(), x: 0.15, y: 0.10, h: 0.05 },
            // Fila real de las 3 cartas en es_MX (3a carta ligeramente degradada para probar recuperación)
            LineaOcr { text: "Daño Habilidoso".into(), x: 0.24, y: 0.50, h: 0.06 },
            LineaOcr { text: "Grandes jugadas".into(), x: 0.50, y: 0.50, h: 0.06 },
            LineaOcr { text: "Balle de Duelis".into(), x: 0.76, y: 0.50, h: 0.06 },
        ];

        let res = emparejar_lineas_banda_titulo(&lineas, &catalogo);
        assert_eq!(res.len(), 3, "Debe recuperar las 3 cartas alineadas y descartar la línea de chat");
        assert_eq!(res[0].0, 0);
        assert_eq!(res[0].1.name, "ADAPt");
        assert!([205, 1205].contains(&res[0].1.id));
        assert_eq!(res[1].0, 1);
        assert_eq!(res[1].1.name, "Big Brain");
        assert!([180, 1180].contains(&res[1].1.id));
        assert_eq!(res[2].0, 2);
        assert_eq!(res[2].1.name, "Blade Waltz");
        assert!([6, 1006].contains(&res[2].1.id));
    }
}
