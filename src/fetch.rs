//! Descarga de páginas: una sola petición HTTP por página.
//!
//! Pedimos solo HTML con `Save-Data: on`, `Accept` sin imágenes ni vídeo
//! y compresión gzip/brotli. No hay subrecursos: ni CSS, ni JS, ni fuentes,
//! ni imágenes. Lo que llega se corta a [`MAX_BYTES`] para que una web
//! enorme no se coma los datos ni la memoria.

use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Result, anyhow};

/// Tope de HTML que aceptamos de una página (3 MB ya descomprimidos).
/// En modo texto casi ninguna página útil pasa de unos cientos de KB.
pub const MAX_BYTES: usize = 3 * 1024 * 1024;

/// User-agent de móvil corriente: muchos sitios sirven su versión ligera.
pub const UA: &str = "Mozilla/5.0 (Linux; Android 10; Mobile) AppleWebKit/537.36 \
(KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36 Quedado/0.1";

/// Lo que recibimos del servidor.
pub struct Respuesta {
    /// URL final tras redirecciones.
    pub url: String,
    pub estado: u16,
    /// `Content-Type` en minúsculas, tal cual.
    pub tipo: String,
    /// Cuerpo ya descomprimido (HTML, texto…).
    pub cuerpo: Vec<u8>,
    /// Bytes que de verdad viajaron por la red (comprimidos si el sitio usa gzip/br).
    pub bytes: u64,
    pub truncada: bool,
    /// Tamaño del cuerpo descomprimido.
    pub bytes_html: u64,
}

fn agente() -> &'static ureq::Agent {
    static AGENTE: OnceLock<ureq::Agent> = OnceLock::new();
    AGENTE.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .redirects(8)
            .user_agent(UA)
            .build()
    })
}

/// Baja una URL. Los errores HTTP se traducen a frases cortas y claras.
pub fn bajar(url: &str) -> Result<Respuesta> {
    let peticion = agente()
        .get(url)
        .set(
            "Accept",
            "text/html,application/xhtml+xml,text/plain;q=0.9,application/rss+xml;q=0.7,*/*;q=0.1",
        )
        .set("Accept-Language", "es-VE,es;q=0.9,en;q=0.6")
        .set("Accept-Encoding", "gzip, br")
        .set("Save-Data", "on");
    let resp = match peticion.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(codigo, _)) => return Err(anyhow!(explicar_http(codigo))),
        Err(ureq::Error::Transport(t)) => return Err(anyhow!(explicar_red(&t.to_string()))),
    };
    let estado = resp.status();
    let url_final = resp.get_url().to_string();
    let tipo = resp
        .header("content-type")
        .unwrap_or("")
        .to_ascii_lowercase();

    let codificacion = resp
        .header("content-encoding")
        .unwrap_or("")
        .to_ascii_lowercase();

    // Leemos los bytes crudos: eso es lo que gasta de verdad la conexión.
    let mut crudo = Vec::new();
    resp.into_reader()
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut crudo)?;
    let mut truncada = false;
    if crudo.len() > MAX_BYTES {
        crudo.truncate(MAX_BYTES);
        truncada = true;
    }
    let bytes_red = crudo.len() as u64;

    // Descomprimimos con tope: una web maliciosa no nos llena la memoria.
    let cod = codificacion.split(',').next().unwrap_or("").trim();
    let (cuerpo, truncada_tam) = match cod {
        "gzip" | "x-gzip" => leer_con_tope(flate2::read::GzDecoder::new(&crudo[..]), &crudo),
        "br" => leer_con_tope(
            brotli_decompressor::Decompressor::new(&crudo[..], 4096),
            &crudo,
        ),
        "deflate" => leer_con_tope(flate2::read::DeflateDecoder::new(&crudo[..]), &crudo),
        _ => (crudo.clone(), false),
    };
    let bytes_html = cuerpo.len() as u64;
    Ok(Respuesta {
        url: url_final,
        estado,
        tipo,
        cuerpo,
        bytes: bytes_red,
        truncada: truncada || truncada_tam,
        bytes_html,
    })
}

/// Lee hasta `MAX_BYTES + 1` del lector; si la descompresión falla,
/// devuelve lo crudo para no quedarnos sin nada.
fn leer_con_tope<R: Read>(lector: R, crudo: &[u8]) -> (Vec<u8>, bool) {
    let mut cuerpo = Vec::new();
    let mut limitado = lector.take((MAX_BYTES + 1) as u64);
    match limitado.read_to_end(&mut cuerpo) {
        Ok(_) => {
            let truncada = cuerpo.len() > MAX_BYTES;
            if truncada {
                cuerpo.truncate(MAX_BYTES);
            }
            (cuerpo, truncada)
        }
        Err(_) => {
            let mut c = crudo.to_vec();
            let truncada = c.len() > MAX_BYTES;
            if truncada {
                c.truncate(MAX_BYTES);
            }
            (c, truncada)
        }
    }
}

fn explicar_http(codigo: u16) -> String {
    let pista = match codigo {
        401 | 403 => "el sitio no nos deja entrar",
        404 | 410 => "esa página no existe",
        429 => "el sitio pide que esperemos un rato",
        500..=599 => "el servidor del sitio falló",
        _ => "el sitio respondió con un error",
    };
    format!("HTTP {codigo}: {pista}")
}

fn explicar_red(error: &str) -> String {
    let e = error.to_ascii_lowercase();
    if e.contains("dns") || e.contains("resolve") {
        "no pude encontrar ese dominio (¿está bien escrito?)".into()
    } else if e.contains("timed out") || e.contains("timeout") {
        "el sitio tardó demasiado en responder".into()
    } else if e.contains("certificate") || e.contains("tls") || e.contains("ssl") {
        "el certificado del sitio no es válido".into()
    } else if e.contains("refused") {
        "el sitio rechazó la conexión".into()
    } else if e.contains("network") || e.contains("unreachable") || e.contains("offline") {
        "no hay conexión o el sitio no responde; inténtalo otra vez".into()
    } else {
        format!("no pude conectar con el sitio ({error})")
    }
}

/// Clasifica el `Content-Type` en algo que entendemos: `html`, `texto` u `otro`.
pub fn clasificar(tipo: &str) -> TipoContenido {
    let t = tipo.split(';').next().unwrap_or("").trim();
    if t == "text/html"
        || t == "application/xhtml+xml"
        || t == "application/rss+xml"
        || t == "application/xml"
        || t == "text/xml"
    {
        TipoContenido::Html
    } else if t == "text/plain" {
        TipoContenido::Texto
    } else if t.is_empty() {
        // Sin cabecera: lo tratamos como HTML y que el lector decida.
        TipoContenido::Html
    } else {
        TipoContenido::Otro(t.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TipoContenido {
    Html,
    Texto,
    Otro(String),
}

impl TipoContenido {
    /// Nombre humano para la pantalla de «no compatible».
    pub fn nombre_legible(&self) -> String {
        match self {
            TipoContenido::Html => "HTML".into(),
            TipoContenido::Texto => "texto plano".into(),
            TipoContenido::Otro(t) => {
                if t.starts_with("image/") {
                    "una imagen".into()
                } else if t.starts_with("video/") {
                    "un vídeo".into()
                } else if t.starts_with("audio/") {
                    "un audio".into()
                } else if t == "application/pdf" {
                    "un PDF".into()
                } else {
                    format!("contenido no web ({t})")
                }
            }
        }
    }
}

/// Saca el charset de la cabecera `Content-Type`, si lo trae.
pub fn charset_de_cabecera(tipo: &str) -> Option<String> {
    let idx = tipo.to_ascii_lowercase().find("charset=")?;
    let resto = &tipo[idx + 8..];
    let valor = resto
        .split([';', ' ', '"', '\''])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if valor.is_empty() { None } else { Some(valor) }
}

/// Saca el charset del `<meta charset>` o `http-equiv` del HTML.
pub fn charset_de_html(cuerpo: &[u8]) -> Option<String> {
    let muestra = &cuerpo[..cuerpo.len().min(4096)];
    let texto = String::from_utf8_lossy(muestra).to_ascii_lowercase();
    for marca in ["charset=", "charset ="] {
        if let Some(i) = texto.find(marca) {
            let resto = &texto[i + marca.len()..];
            let valor: String = resto
                .trim_start_matches(['"', '\''])
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !valor.is_empty() {
                return Some(valor);
            }
        }
    }
    None
}

/// Convierte bytes en texto probando UTF-8 y, si falla, windows-1252.
pub fn a_texto(cuerpo: &[u8], charset: Option<&str>) -> String {
    let cs = charset.unwrap_or("").to_ascii_lowercase();
    let es_latin = matches!(
        cs.as_str(),
        "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "latin-1" | "iso8859-1"
    );
    if es_latin {
        return decodificar_cp1252(cuerpo);
    }
    match std::str::from_utf8(cuerpo) {
        Ok(s) => s.to_string(),
        Err(_) => {
            if cs.is_empty() || cs == "utf-8" || cs == "utf8" {
                // ¿Es solo un corte a mitad de un carácter al final?
                let corte = cuerpo.len().saturating_sub(3);
                if let Ok(s) = std::str::from_utf8(&cuerpo[..corte]) {
                    return format!("{s}\u{fffd}");
                }
            }
            decodificar_cp1252(cuerpo)
        }
    }
}

/// Decodifica windows-1252 (cubre los bytes 0x80–0x9F que latin-1 no define).
fn decodificar_cp1252(bytes: &[u8]) -> String {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    let mut salida = String::with_capacity(bytes.len());
    for &b in bytes {
        let c = match b {
            0x00..=0x7f => b as char,
            0x80..=0x9f => ALTOS[(b - 0x80) as usize],
            _ => b as char,
        };
        salida.push(c);
    }
    salida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica_content_types() {
        assert_eq!(clasificar("text/html; charset=utf-8"), TipoContenido::Html);
        assert_eq!(clasificar("text/plain"), TipoContenido::Texto);
        assert_eq!(
            clasificar("application/pdf"),
            TipoContenido::Otro("application/pdf".into())
        );
        assert_eq!(clasificar("video/mp4").nombre_legible(), "un vídeo");
    }

    #[test]
    fn saca_charsets() {
        assert_eq!(
            charset_de_cabecera("text/html; charset=ISO-8859-1"),
            Some("iso-8859-1".into())
        );
        assert_eq!(
            charset_de_html(b"<html><head><meta charset=\"windows-1252\">"),
            Some("windows-1252".into())
        );
    }

    #[test]
    fn decodifica_latin1() {
        // "mañana" en windows-1252
        let texto = a_texto(b"ma\xf1ana", Some("windows-1252"));
        assert_eq!(texto, "mañana");
        // UTF-8 roto cae a cp1252 sin pánico
        assert!(!a_texto(&[0xff, 0xfe, 0x41], None).is_empty());
    }

    #[test]
    fn mensajes_de_error_utiles() {
        assert!(explicar_http(404).contains("no existe"));
        assert!(explicar_red("dns error: failed to lookup").contains("dominio"));
        assert!(explicar_red("timed out").contains("tardó"));
    }
}
