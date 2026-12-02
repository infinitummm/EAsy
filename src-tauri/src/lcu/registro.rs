use std::fs;
use std::io::Write;
use std::path::PathBuf;

const MAX_LOG_BYTES: u64 = 512 * 1024; // 512 KB

/// Registra trazas de automatización en %LOCALAPPDATA%\EAsy\logs\automatizacion.log con rotación automática
pub fn registrar_automatizacion(mensaje: &str) {
    let duracion = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duracion.as_secs();
    let linea = format!("[Timestamp: {}] {}\n", secs, mensaje);

    println!("[AUTOMATIZACION] {}", mensaje);

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("APPDATA")) {
        let dir = PathBuf::from(local_app_data).join("EAsy").join("logs");
        let _ = fs::create_dir_all(&dir);
        let ruta_archivo = dir.join("automatizacion.log");
        let truncar = fs::metadata(&ruta_archivo)
            .map(|m| m.len() > MAX_LOG_BYTES)
            .unwrap_or(false);
        let mut opts = fs::OpenOptions::new();
        opts.create(true).write(true);
        if truncar {
            opts.truncate(true);
        } else {
            opts.append(true);
        }
        if let Ok(mut archivo) = opts.open(ruta_archivo) {
            let _ = archivo.write_all(linea.as_bytes());
        }
    }
}
