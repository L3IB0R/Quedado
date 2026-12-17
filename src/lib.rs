//! Quedado — navegador de texto para Android (y escritorio para probar).
//!
//! Baja solo HTML, lo limpia y lo pinta sin imágenes, vídeo, CSS, JS,
//! fuentes ni audio. Una pestaña, sin historial persistente, sin cuentas.

pub mod app;
pub mod fetch;
pub mod html;
pub mod paths;
pub mod search;
pub mod selftest;

/// Puente con Android (intents y portapapeles). Solo compila allí.
#[cfg(target_os = "android")]
pub mod android;

use eframe::egui;

/// Opciones de ventana comunes. En Android el tamaño lo pone el sistema.
fn native_options() -> eframe::NativeOptions {
    #[cfg(not(target_os = "android"))]
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([460.0, 760.0])
        .with_min_inner_size([340.0, 420.0])
        .with_title("Quedado");
    #[cfg(target_os = "android")]
    let viewport = egui::ViewportBuilder::default();

    eframe::NativeOptions {
        viewport,
        ..Default::default()
    }
}

/// Arranca la aplicación de escritorio.
pub fn run(inicial: Option<String>) -> eframe::Result {
    eframe::run_native(
        "Quedado",
        native_options(),
        Box::new(move |cc| Ok(Box::new(app::QuedadoApp::new(cc, inicial)) as Box<dyn eframe::App>)),
    )
}

/// Punto de entrada Android (`android-activity` lo llama desde su glue).
///
/// Las trazas de `eprintln!` llegan a `adb logcat` (etiqueta `RustStdoutStderr`).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    // Datos y ajustes en el almacenamiento privado de la app.
    if let Some(dir) = app.internal_data_path() {
        paths::set_android_files(dir);
    }
    android::guardar_actividad(app.activity_as_ptr());
    android::guardar_app(app.clone());
    // ¿Nos abrieron para compartir un enlace o abrir una URL?
    let compartido = android::enlace_compartido();
    let mut opts = native_options();
    opts.android_app = Some(app);
    if let Err(e) = eframe::run_native(
        "Quedado",
        opts,
        Box::new(move |cc| {
            Ok(Box::new(app::QuedadoApp::new(cc, compartido)) as Box<dyn eframe::App>)
        }),
    ) {
        eprintln!("quedado: no pude arrancar: {e}");
    }
}
