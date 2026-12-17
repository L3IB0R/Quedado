//! Quedado — navegador de texto.
//!
//! Uso:
//!   quedado                 → arranca en blanco
//!   quedado "url o texto"   → abre esa dirección o la busca
//!   quedado --selftest      → prueba la descarga y el lector en vivo
//!   quedado --help          → muestra este resumen y no arranca
//!
//! La lógica vive en la biblioteca `quedado`; este binario es solo la
//! puerta de entrada de escritorio (Android tiene la suya en `android_main`).

use anyhow::Result;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        return quedado::selftest::correr();
    }
    if let Some(i) = args.iter().position(|a| a == "--dump") {
        let Some(url) = args.get(i + 1) else {
            anyhow::bail!("uso: quedado --dump URL");
        };
        return quedado::selftest::volcar(url);
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        for linea in [
            "Quedado — navegador de texto (sin imágenes, vídeo, JS ni anuncios)",
            "",
            "  quedado                 arranca en blanco",
            "  quedado \"url o texto\"   abre una dirección o busca",
            "  quedado --selftest      prueba la descarga y el lector en vivo",
            "  quedado --dump URL      imprime el texto extraído de una página",
            "  quedado --help          este resumen (también -h)",
            "",
            "Ajustes: ~/QuedadoData  ·  Licencia: MIT",
            &format!("Versión {}", env!("CARGO_PKG_VERSION")),
        ] {
            println!("{linea}");
        }
        return Ok(());
    }
    let inicial = args.get(1).cloned();
    quedado::run(inicial).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}
