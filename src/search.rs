//! Búsqueda web sin JavaScript.
//!
//! El motor por defecto es DuckDuckGo en su versión HTML: unos 5 KB por
//! búsqueda, diez resultados con título, enlace y resumen, y se lee como
//! una página de texto más sin bajar ni un byte de más. Lo que llega se
//! pinta como artículo nativo (título enlazado + resumen + enlace).
//!
//! Bing (HTML móvil) queda como opción secundaria: pesa bastante más
//! (~150 KB) y en algunos casos devuelve resultados poco relacionados
//! (su RSS, más ligero, está roto: sirve resultados aleatorios).

use serde::{Deserialize, Serialize};

use crate::html::{Articulo, Bloque, Run};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Motor {
    #[default]
    DuckDuckGo,
    Bing,
}

impl Motor {
    pub const TODOS: [Motor; 2] = [Motor::DuckDuckGo, Motor::Bing];

    pub fn nombre(self) -> &'static str {
        match self {
            Motor::DuckDuckGo => "DuckDuckGo",
            Motor::Bing => "Bing (HTML)",
        }
    }

    pub fn nota(self) -> &'static str {
        match self {
            Motor::DuckDuckGo => "HTML ligero: ~5 KB por búsqueda y 10 resultados.",
            Motor::Bing => "HTML móvil: ~150 KB; a veces devuelve resultados raros.",
        }
    }
}

/// URL de resultados para una consulta.
pub fn url_busqueda(motor: Motor, consulta: &str) -> String {
    let q = codificar(consulta);
    match motor {
        Motor::DuckDuckGo => format!("https://html.duckduckgo.com/html/?q={q}"),
        Motor::Bing => format!("https://www.bing.com/search?q={q}&setlang=es"),
    }
}

/// Codifica una consulta para ponerla en una URL (`espacio` → `+`).
pub fn codificar(s: &str) -> String {
    let mut salida = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                salida.push(b as char)
            }
            b' ' => salida.push('+'),
            _ => salida.push_str(&format!("%{b:02X}")),
        }
    }
    salida
}

/// Convierte la respuesta del buscador en un artículo legible.
pub fn extraer(motor: Motor, cuerpo: &str, consulta: &str, url: &str) -> Articulo {
    let resultados = match motor {
        Motor::DuckDuckGo => resultados_ddg(cuerpo),
        Motor::Bing => resultados_bing(cuerpo),
    };
    let mut bloques = Vec::new();
    if resultados.is_empty() {
        bloques.push(Bloque::Parrafo(vec![Run {
            texto: match motor {
                Motor::DuckDuckGo => "DuckDuckGo no devolvió resultados: puede que pida captcha o JavaScript. Prueba con Bing en el menú.".into(),
                Motor::Bing => "Bing no devolvió resultados. Prueba con otras palabras o con DuckDuckGo en el menú.".into(),
            },
            ..Default::default()
        }]));
    } else {
        bloques.push(Bloque::Parrafo(vec![Run {
            texto: format!(
                "{} resultados de {} · prueba a pulsar un título",
                resultados.len(),
                motor.nombre()
            ),
            ..Default::default()
        }]));
        bloques.push(Bloque::Separador);
        for r in resultados {
            let mut titulo = vec![Run {
                texto: r.titulo.clone(),
                enlace: Some(r.enlace.clone()),
                ..Default::default()
            }];
            if r.titulo.is_empty() {
                titulo[0].texto = r.enlace.clone();
            }
            bloques.push(Bloque::Titulo {
                nivel: 3,
                runs: titulo,
            });
            if !r.resumen.is_empty() {
                bloques.push(Bloque::Parrafo(vec![Run {
                    texto: r.resumen.clone(),
                    ..Default::default()
                }]));
            }
            bloques.push(Bloque::Parrafo(vec![Run {
                texto: r.enlace.clone(),
                enlace: Some(r.enlace.clone()),
                ..Default::default()
            }]));
            bloques.push(Bloque::Separador);
        }
    }
    Articulo {
        titulo: format!("Búsqueda: {consulta}"),
        url: url.to_string(),
        bloques,
        truncado: false,
        necesita_js: false,
    }
}

struct Resultado {
    titulo: String,
    enlace: String,
    resumen: String,
}

// --- Bing (HTML móvil) ------------------------------------------------------

/// Bing pinta cada resultado orgánico en un `<li class="b_algo">` con un
/// `<h2>` (título y enlace) y, debajo, un `<div class="b_caption">` con
/// el resumen. Los `<li>` de navegación también llevan `b_algo` pero no
/// tienen `<h2>`; se descartan solos.
fn resultados_bing(html: &str) -> Vec<Resultado> {
    let mut salida = Vec::new();
    let mut desde = 0;
    while let Some(pos) = html[desde..].find("<li") {
        let ini = desde + pos;
        let Some(rel_fin) = html[ini..].find('>') else {
            break;
        };
        let fin_etq = ini + rel_fin;
        let etiqueta = &html[ini..=fin_etq];
        desde = fin_etq + 1;
        if !etiqueta.contains("b_algo") {
            continue;
        }
        // Fin del resultado: el siguiente `<li>` de otro bloque o el cierre
        // de la lista. Los estilos embebidos pueden alargar el bloque;
        // 40 KB son de sobra para un resultado.
        let resto = &html[desde..];
        let tope = (ini + 40_000).min(html.len());
        let fin = [
            resto.find("<li class=\"b_algo"),
            resto.find("<li class=\"b_ans"),
            resto.find("<li class=\"b_ad"),
            resto.find("</ol>"),
        ]
        .into_iter()
        .flatten()
        .min()
        .map(|x| (desde + x).min(tope))
        .unwrap_or(tope);
        let frag = &html[ini..fin];
        desde = fin;
        let Some(h2) = frag.find("<h2") else {
            continue;
        };
        let Some(cierre_rel) = frag[h2..].find("</h2>") else {
            continue;
        };
        let cierre = h2 + cierre_rel + 5;
        // El enlace puede ir antes del `<h2>` (`<a href><h2>`) o dentro.
        let ventana_ini = frag[..h2]
            .char_indices()
            .rev()
            .nth(500)
            .map(|(i, _)| i)
            .unwrap_or(0);
        let href = extraer_href(&frag[ventana_ini..cierre]);
        if href.is_empty() {
            continue;
        }
        let href = crate::html::decodificar(&href);
        if !href.starts_with("http://") && !href.starts_with("https://") {
            continue;
        }
        let titulo = limpiar(&frag[h2..cierre]);
        let resumen = frag[cierre..]
            .find("<div class=\"b_caption\"")
            .filter(|x| *x < 8000)
            .and_then(|x| {
                let r = &frag[cierre + x..];
                let p = r.find("<p")?;
                let a = p + r[p..].find('>')? + 1;
                let b = r[a..].find("</p>")?;
                Some(limpiar(&r[a..a + b]))
            })
            .unwrap_or_default();
        if titulo.is_empty() && resumen.is_empty() {
            continue;
        }
        salida.push(Resultado {
            titulo,
            enlace: href,
            resumen,
        });
        if salida.len() >= 12 {
            break;
        }
    }
    salida
}

fn limpiar(s: &str) -> String {
    let sin = quitar_etiquetas(s);
    let dec = crate::html::decodificar(&sin);
    dec.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quita etiquetas HTML de un texto (los resúmenes traen `<b>` o `<strong>`).
fn quitar_etiquetas(s: &str) -> String {
    let mut salida = String::with_capacity(s.len());
    let mut dentro = false;
    for c in s.chars() {
        match c {
            '<' => dentro = true,
            '>' => {
                dentro = false;
                salida.push(' ');
            }
            _ if !dentro => salida.push(c),
            _ => {}
        }
    }
    salida
}

// --- DuckDuckGo HTML --------------------------------------------------------

fn resultados_ddg(html: &str) -> Vec<Resultado> {
    let mut salida = Vec::new();
    let mut desde = 0;
    let mut pendiente: Option<Resultado> = None;
    // Recorremos los enlaces de resultado y, justo después de cada uno,
    // buscamos su resumen.
    while let Some(pos) = html[desde..].find("result__a") {
        let p = desde + pos;
        let etiqueta_ini = html[..p].rfind('<').unwrap_or(p);
        let etiqueta_fin = html[p..].find('>').map(|x| p + x).unwrap_or(p);
        let etiqueta = &html[etiqueta_ini..=etiqueta_fin];
        let href = crate::html::decodificar(&extraer_href(etiqueta));
        let href = desenmascarar_ddg(&href);
        // El texto del enlace va hasta </a>.
        let ini_texto = etiqueta_fin + 1;
        let fin_texto = html[ini_texto..]
            .find("</a>")
            .map(|x| ini_texto + x)
            .unwrap_or(ini_texto);
        let titulo = limpiar(&html[ini_texto..fin_texto]);
        // El resumen suele aparecer justo después.
        let resumen = html[fin_texto..]
            .find("result__snippet")
            .filter(|x| *x < 1500)
            .and_then(|x| {
                let r = &html[fin_texto + x..];
                let a = r.find('>')? + 1;
                let b = r[a..].find("</a>").or_else(|| r[a..].find("</td>"))?;
                Some(limpiar(&r[a..a + b]))
            })
            .unwrap_or_default();
        if !href.is_empty()
            && (href.starts_with("http://") || href.starts_with("https://"))
            && let Some(anterior) = pendiente.replace(Resultado {
                titulo,
                enlace: href,
                resumen,
            })
        {
            salida.push(anterior);
        }
        desde = fin_texto + 4;
    }
    if let Some(ultimo) = pendiente {
        salida.push(ultimo);
    }
    salida
}

fn extraer_href(etiqueta: &str) -> String {
    let bajo = etiqueta.to_ascii_lowercase();
    let Some(i) = bajo.find("href=") else {
        return String::new();
    };
    let resto = etiqueta[i + 5..].trim_start();
    match resto.chars().next() {
        Some(c) if c == '"' || c == '\'' => {
            let fin = resto[1..].find(c).unwrap_or(resto.len() - 1);
            resto[1..1 + fin].to_string()
        }
        _ => resto.split_whitespace().next().unwrap_or("").to_string(),
    }
}

/// DuckDuckGo envuelve los enlaces en `//duckduckgo.com/l/?uddg=<destino>`.
fn desenmascarar_ddg(href: &str) -> String {
    let href = href.trim();
    let href = if href.starts_with("//") {
        format!("https:{href}")
    } else {
        href.to_string()
    };
    if let Some(i) = href.find("uddg=") {
        let v = &href[i + 5..];
        let v = v.split('&').next().unwrap_or(v);
        return decodificar_porcentaje(v);
    }
    href
}

fn decodificar_porcentaje(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut salida: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            salida.push(v);
            i += 3;
            continue;
        }
        salida.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&salida).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codifica_consultas() {
        assert_eq!(
            codificar("noticias venezuela ñ"),
            "noticias+venezuela+%C3%B1"
        );
    }

    #[test]
    fn parsea_bing_html() {
        let html = r#"<ol id="b_results">
        <li class="b_algo b_nav"><style>.b_algo { color: red }</style></li>
        <li class="b_algo" data-id><div class="b_algoheader"><a href="https://ejemplo.com/arepas"><h2>Arepas <strong>venezolanas</strong></h2></a></div>
        <div class="b_caption"><p>Receta f&#225;cil &amp; tradicional de arepas.</p></div></li>
        <li class="b_algo"><h2><a href="https://otro.example/nota">Otra nota</a></h2></li>
        </ol>"#;
        let res = resultados_bing(html);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].titulo, "Arepas venezolanas");
        assert_eq!(res[0].enlace, "https://ejemplo.com/arepas");
        assert_eq!(res[0].resumen, "Receta fácil & tradicional de arepas.");
        assert_eq!(res[1].enlace, "https://otro.example/nota");
        assert_eq!(res[1].resumen, "");
        let a = extraer(Motor::Bing, html, "arepas", "https://bing.com/");
        assert_eq!(a.enlaces(), 4); // título + enlace de cada resultado
    }

    #[test]
    fn desenvuelve_enlaces_ddg() {
        let href = "//duckduckgo.com/l/?uddg=https%3A%2F%2Fejemplo.com%2Fnota%3Fa%3D1&rut=abc";
        assert_eq!(desenmascarar_ddg(href), "https://ejemplo.com/nota?a=1");
    }

    #[test]
    fn mensaje_si_no_hay_resultados() {
        let a = extraer(Motor::DuckDuckGo, "<html>captcha</html>", "hola", "x");
        let t = a.texto_plano();
        assert!(t.contains("captcha"));
        let a = extraer(Motor::Bing, "<html>nada</html>", "hola", "x");
        assert!(a.texto_plano().contains("no devolvió resultados"));
    }
}
