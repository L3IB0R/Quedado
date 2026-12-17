//! Rutas de datos, conscientes de la plataforma.
//!
//! En escritorio usamos `~/QuedadoData`; en Android, el almacenamiento
//! privado de la app que el sistema nos entrega al arrancar.
//!
//! Quedado no guarda historial ni páginas: aquí solo viven los ajustes
//! (tamaño de letra, tema y buscador).

use std::path::PathBuf;

#[cfg(target_os = "android")]
static ANDROID_FILES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Registra el directorio interno de la app en Android (`.../files`).
#[cfg(target_os = "android")]
pub fn set_android_files(dir: PathBuf) {
    let _ = ANDROID_FILES.set(dir);
}

/// Raíz de los datos persistentes.
pub fn data_root() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_FILES.get() {
        return dir.join("QuedadoData");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("QuedadoData")
}
