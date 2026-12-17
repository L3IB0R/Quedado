//! `quedado --selftest`: prueba en vivo la descarga, la limpieza y la
//! búsqueda, y enseña cuántos bytes y cuánto texto sale de cada página.
//! Sirve para ajustar el lector sin tener que mirar el teléfono.

use std::time::Instant;

use crate::fetch;
use crate::html;
use crate::search::{self, Motor};

const PAGINAS: &[&str] = &[
    "https://es.wikipedia.org/wiki/Venezuela",
    "https://www.bbc.com/mundo",
    "https://www.elnacional.com/",
    "https://www.lapatilla.com/",
    "https://es.wikipedia.org/wiki/Android",
    "https://www.gnu.org/philosophy/free-sw.es.html",
];

pub fn correr() -> anyhow::Result<()> {
    println!("Quedado {} — prueba de lectura\n", crate::app::VERSION);

    println!("== Páginas ==");
    for url in PAGINAS {
        let t0 = Instant::now();
        match fetch::bajar(url) {
            Ok(r) => {
                let tipo = fetch::clasificar(&r.tipo);
                let ms = t0.elapsed().as_millis();
                if tipo != fetch::TipoContenido::Html {
                    println!(
                        "{url}\n  {} · {} · no HTML ({:?})\n",
                        r.estado,
                        crate::app::fmt_bytes(r.bytes),
                        tipo
                    );
                    continue;
                }
                let cs = fetch::charset_de_cabecera(&r.tipo)
                    .or_else(|| fetch::charset_de_html(&r.cuerpo));
                let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
                let a = html::extraer(&texto, &r.url);
                let plano = a.texto_plano();
                let muestra: String = plano.chars().take(110).collect();
                println!(
                    "{url}\n  HTTP {} · HTML {} · {} chars · {} enlaces · {} ms{}",
                    r.estado,
                    crate::app::fmt_bytes(r.bytes),
                    a.caracteres(),
                    a.enlaces(),
                    ms,
                    if a.necesita_js { " · NECESITA JS" } else { "" }
                );
                println!(
                    "  título: {}\n  texto: {}\n",
                    a.titulo,
                    muestra.replace('\n', " ")
                );
            }
            Err(e) => println!("{url}\n  ERROR: {e}\n"),
        }
    }

    println!("== Búsqueda ==");
    for motor in Motor::TODOS {
        let consulta = "noticias venezuela";
        let url = search::url_busqueda(motor, consulta);
        let t0 = Instant::now();
        match fetch::bajar(&url) {
            Ok(r) => {
                let cs = fetch::charset_de_cabecera(&r.tipo);
                let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
                let a = search::extraer(motor, &texto, consulta, &r.url);
                println!(
                    "{}: HTTP {} · {} · {} chars · {} enlaces · {} ms",
                    motor.nombre(),
                    r.estado,
                    crate::app::fmt_bytes(r.bytes),
                    a.caracteres(),
                    a.enlaces(),
                    t0.elapsed().as_millis()
                );
                let muestra: String = a.texto_plano().chars().take(140).collect();
                println!("  {}\n", muestra.replace('\n', " "));
            }
            Err(e) => println!("{}: ERROR: {e}\n", motor.nombre()),
        }
    }

    println!("== Pruebas locales del lector ==");
    pruebas_locales();
    println!("\nListo.");
    Ok(())
}

/// `quedado --dump URL`: baja una página y escupe el texto extraído.
/// Es la forma más rápida de afinar el lector sin abrir la interfaz.
pub fn volcar(url: &str) -> anyhow::Result<()> {
    let r = fetch::bajar(url)?;
    let cs = fetch::charset_de_cabecera(&r.tipo).or_else(|| fetch::charset_de_html(&r.cuerpo));
    let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
    let a = html::extraer(&texto, &r.url);
    println!(
        "# {} | {} | red {} | html {} | {} chars | {} enlaces | js={} | truncado={}",
        a.titulo,
        r.url,
        crate::app::fmt_bytes(r.bytes),
        crate::app::fmt_bytes(r.bytes_html),
        a.caracteres(),
        a.enlaces(),
        a.necesita_js,
        a.truncado
    );
    let plano = a.texto_plano();
    let max: usize = std::env::var("QUEDADO_DUMP_CHARS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    println!("{}", plano.chars().take(max).collect::<String>());
    Ok(())
}

fn pruebas_locales() {
    let html_prueba = r#"<html><head><title>Prueba</title><script>malo()</script></head>
        <body><nav><a href="/">Inicio</a> <a href="/x">X</a> <a href="/y">Y</a></nav>
        <article><h1>Hola</h1><p>Uno con <a href="/dos">enlace</a>.</p><ul><li>a</li><li>b</li></ul></article>
        </body></html>"#;
    let a = html::extraer(html_prueba, "https://ejemplo.com/p");
    println!(
        "extracción local: «{}» · {} chars · {} enlaces · necesita_js={}",
        a.titulo,
        a.caracteres(),
        a.enlaces(),
        a.necesita_js
    );
    let solo_js = html::extraer(
        "<html><body><div id=app></div><noscript>Please enable JavaScript</noscript></body></html>",
        "https://x.com",
    );
    println!(
        "página solo-JS: necesita_js={} · {} chars",
        solo_js.necesita_js,
        solo_js.caracteres()
    );
}
