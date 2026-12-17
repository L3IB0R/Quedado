//! Quedado — navegador de texto. Aquí vive el estado, la navegación y la
//! interfaz (egui): barra de dirección, lector, menú y contador de datos.

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::fetch::{self, TipoContenido};
use crate::html::{self, Articulo, Bloque, Run};
use crate::paths;
use crate::search::{self, Motor};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// Ajustes persistentes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tema {
    #[default]
    Menta,
    Papel,
    Sepia,
    AltoContraste,
    NocheOled,
    AzulNoche,
}

impl Tema {
    const TODOS: [Tema; 6] = [
        Tema::Menta,
        Tema::Papel,
        Tema::Sepia,
        Tema::AltoContraste,
        Tema::NocheOled,
        Tema::AzulNoche,
    ];

    fn nombre(self) -> &'static str {
        match self {
            Tema::Menta => "Menta",
            Tema::Papel => "Papel",
            Tema::Sepia => "Sepia",
            Tema::AltoContraste => "Alto contraste",
            Tema::NocheOled => "Noche OLED",
            Tema::AzulNoche => "Azul noche",
        }
    }

    fn es_oscuro(self) -> bool {
        !matches!(self, Tema::Papel | Tema::Sepia)
    }

    fn paleta(self) -> Paleta {
        match self {
            Tema::Menta => Paleta {
                fondo: Color32::from_rgb(15, 18, 17),
                barra: Color32::from_rgb(22, 28, 26),
                campo: Color32::from_rgb(10, 13, 12),
                texto: Color32::from_rgb(230, 232, 228),
                tenue: Color32::from_rgb(180, 194, 187),
                enlace: Color32::from_rgb(110, 231, 168),
                linea: Color32::from_rgb(42, 59, 52),
            },
            Tema::Papel => Paleta {
                fondo: Color32::from_rgb(251, 247, 238),
                barra: Color32::from_rgb(242, 235, 221),
                campo: Color32::from_rgb(255, 255, 255),
                texto: Color32::from_rgb(42, 38, 32),
                tenue: Color32::from_rgb(94, 86, 76),
                enlace: Color32::from_rgb(14, 107, 71),
                linea: Color32::from_rgb(221, 210, 190),
            },
            Tema::Sepia => Paleta {
                fondo: Color32::from_rgb(244, 232, 208),
                barra: Color32::from_rgb(234, 219, 187),
                campo: Color32::from_rgb(251, 243, 226),
                texto: Color32::from_rgb(59, 47, 30),
                tenue: Color32::from_rgb(95, 76, 49),
                enlace: Color32::from_rgb(11, 90, 85),
                linea: Color32::from_rgb(210, 191, 155),
            },
            Tema::AltoContraste => Paleta {
                fondo: Color32::from_rgb(0, 0, 0),
                barra: Color32::from_rgb(10, 10, 10),
                campo: Color32::from_rgb(0, 0, 0),
                texto: Color32::from_rgb(255, 255, 255),
                tenue: Color32::from_rgb(224, 224, 224),
                enlace: Color32::from_rgb(255, 255, 0),
                linea: Color32::from_rgb(255, 255, 255),
            },
            Tema::NocheOled => Paleta {
                fondo: Color32::from_rgb(0, 0, 0),
                barra: Color32::from_rgb(11, 14, 13),
                campo: Color32::from_rgb(5, 8, 7),
                texto: Color32::from_rgb(232, 240, 236),
                tenue: Color32::from_rgb(169, 189, 180),
                enlace: Color32::from_rgb(110, 231, 168),
                linea: Color32::from_rgb(31, 43, 38),
            },
            Tema::AzulNoche => Paleta {
                fondo: Color32::from_rgb(11, 18, 32),
                barra: Color32::from_rgb(17, 27, 46),
                campo: Color32::from_rgb(7, 13, 24),
                texto: Color32::from_rgb(221, 231, 245),
                tenue: Color32::from_rgb(163, 180, 204),
                enlace: Color32::from_rgb(124, 196, 255),
                linea: Color32::from_rgb(38, 54, 80),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ancho {
    Estrecho,
    #[default]
    Medio,
    Amplio,
}

impl Ancho {
    const TODOS: [Ancho; 3] = [Ancho::Estrecho, Ancho::Medio, Ancho::Amplio];

    fn nombre(self) -> &'static str {
        match self {
            Ancho::Estrecho => "Estrecho",
            Ancho::Medio => "Medio",
            Ancho::Amplio => "Amplio",
        }
    }

    /// Ancho máximo de la columna de lectura para el espacio disponible.
    fn columna(self, disponible: f32) -> f32 {
        match self {
            Ancho::Estrecho => (disponible * 0.80).min(560.0),
            Ancho::Medio => (disponible * 0.94).min(760.0),
            Ancho::Amplio => (disponible * 0.98).min(980.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Interlineado {
    Compacto,
    #[default]
    Normal,
    Amplio,
}

impl Interlineado {
    const TODOS: [Interlineado; 3] = [
        Interlineado::Compacto,
        Interlineado::Normal,
        Interlineado::Amplio,
    ];

    fn nombre(self) -> &'static str {
        match self {
            Interlineado::Compacto => "Compacto",
            Interlineado::Normal => "Normal",
            Interlineado::Amplio => "Amplio",
        }
    }

    /// Altura de línea explícita para un tamaño de letra, si toca cambiarla.
    fn altura(self, tam: f32) -> Option<f32> {
        match self {
            Interlineado::Compacto => Some(tam * 1.22),
            Interlineado::Normal => None,
            Interlineado::Amplio => Some(tam * 1.75),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Ajustes {
    letra: f32,
    tema: Tema,
    motor: Motor,
    ancho: Ancho,
    interlineado: Interlineado,
    espaciado: bool,
    mono: bool,
    enlaces_fuertes: bool,
    controles_grandes: bool,
    pantalla_encendida: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            letra: 17.0,
            tema: Tema::default(),
            motor: Motor::default(),
            ancho: Ancho::default(),
            interlineado: Interlineado::default(),
            espaciado: false,
            mono: false,
            enlaces_fuertes: false,
            controles_grandes: false,
            pantalla_encendida: false,
        }
    }
}

impl Ajustes {
    fn cargar() -> Self {
        let ruta = paths::data_root().join("ajustes.json");
        std::fs::read_to_string(ruta)
            .map(|s| Self::desde_json(&s))
            .unwrap_or_default()
    }

    fn desde_json(texto: &str) -> Self {
        let Ok(valor) = serde_json::from_str::<serde_json::Value>(texto) else {
            return Self::default();
        };
        // Migración del ajuste viejo `oscuro: true/false` cuando aún no
        // existe un tema guardado.
        let tema_viejo = if valor.get("tema").is_none() {
            valor
                .get("oscuro")
                .and_then(|v| v.as_bool())
                .map(|oscuro| if oscuro { Tema::Menta } else { Tema::Papel })
        } else {
            None
        };
        let mut a: Ajustes = serde_json::from_value(valor).unwrap_or_default();
        if let Some(t) = tema_viejo {
            a.tema = t;
        }
        a.letra = a.letra.clamp(13.0, 32.0);
        a
    }

    fn guardar(&self) {
        let dir = paths::data_root();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("ajustes.json"), s);
        }
    }

    /// Restablece solo la apariencia; conserva el buscador y la pantalla.
    fn restablecer_apariencia(&mut self) {
        let motor = self.motor;
        let pantalla_encendida = self.pantalla_encendida;
        *self = Self {
            motor,
            pantalla_encendida,
            ..Default::default()
        };
    }
}

// ---------------------------------------------------------------------------
// Paleta
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Paleta {
    fondo: Color32,
    barra: Color32,
    campo: Color32,
    texto: Color32,
    tenue: Color32,
    enlace: Color32,
    linea: Color32,
}

// ---------------------------------------------------------------------------
// Navegación: destinos, cargas e historial
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destino {
    Url(String),
    Buscar { motor: Motor, consulta: String },
}

/// Decide si lo que escribió la usuaria es una dirección o una búsqueda.
pub fn destino_de(entrada: &str) -> Option<Destino> {
    let t = entrada.trim();
    if t.is_empty() {
        return None;
    }
    if t.chars().any(char::is_whitespace) {
        return Some(Destino::Buscar {
            motor: Motor::default(),
            consulta: t.to_string(),
        });
    }
    if let Ok(u) = url::Url::parse(t) {
        if u.scheme() == "http" || u.scheme() == "https" {
            return Some(Destino::Url(t.to_string()));
        }
        if u.scheme() == "javascript" || u.scheme() == "data" || u.scheme() == "file" {
            return None;
        }
    }
    // ¿Parece un dominio? («wikipedia.org», «www.x.com/algo», «localhost:8080»)
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('.') && !host.starts_with('.') && !host.ends_with('.') {
        return Some(Destino::Url(format!("https://{t}")));
    }
    Some(Destino::Buscar {
        motor: Motor::default(),
        consulta: t.to_string(),
    })
}

/// Saca el primer enlace de un texto compartido; si no hay, devuelve el
/// texto entero (para buscar o abrir como dominio).
pub fn interpretar_compartido(texto: &str) -> Option<String> {
    let t = texto.trim();
    if t.is_empty() {
        return None;
    }
    for marca in ["https://", "http://"] {
        if let Some(i) = t.find(marca) {
            let resto = &t[i..];
            let fin = resto
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
                .unwrap_or(resto.len());
            let url = resto[..fin]
                .trim_end_matches(|c: char| {
                    matches!(c, '.' | ',' | ';' | ':' | ')' | ']' | '}' | '!' | '?')
                })
                .to_string();
            if url.len() > marca.len() + 3 {
                return Some(url);
            }
        }
    }
    Some(t.to_string())
}

struct Carga {
    /// URL real de la página.
    url: String,
    bytes: u64,
    pagina: Pagina,
}

enum Pagina {
    Articulo(Articulo),
    Incompatible { tipo: String },
    Error(String),
}

#[derive(Clone)]
struct Entrada {
    /// Lo que se muestra en la barra de dirección (la URL o la consulta).
    mostrar: String,
    url: String,
    articulo: Articulo,
    bytes: u64,
}

enum Estado {
    Inicio,
    Cargando { mostrar: String, inicio: Instant },
    Leyendo(Articulo),
    Incompatible { url: String, tipo: String },
    Error { url: String, mensaje: String },
}

enum Accion {
    Cancelar,
    Reintentar,
    Abrir(String),
    Volver,
    Compartir(String),
    Copiar(String),
    CopiarDireccion(String),
    IrInicio,
}

// ---------------------------------------------------------------------------
// Búsqueda dentro de la página (solo en memoria, sin red)
// ---------------------------------------------------------------------------

const MAX_COINCIDENCIAS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parte {
    Bloque,
    Item(usize),
    Celda { fila: usize, celda: usize },
    Termino,
    Definicion,
}

#[derive(Clone, Debug)]
struct Coincidencia {
    bloque: usize,
    parte: Parte,
    /// Rango en índices de caracteres dentro del texto de esa parte.
    rango: Range<usize>,
}

#[derive(Default)]
struct Busqueda {
    abierta: bool,
    consulta: String,
    coincidencias: Vec<Coincidencia>,
    actual: usize,
    truncada: bool,
    /// Índice de la coincidencia a la que queremos saltar.
    pendiente: Option<usize>,
    /// Posición vertical (en coordenadas del contenido) de cada coincidencia,
    /// calculada al pintar el último fotograma. `None` si aún no se conoce.
    posiciones: Vec<Option<f32>>,
    /// Desplazamiento a aplicar en el próximo fotograma.
    desplazamiento: Option<f32>,
    enfocar: bool,
}

#[derive(Default)]
struct AccionBusqueda {
    consulta_cambio: bool,
    siguiente: bool,
    anterior: bool,
    cerrar: bool,
}

fn lanzar(destino: Destino) -> Receiver<Carga> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(ejecutar(&destino));
    });
    rx
}

fn ejecutar(destino: &Destino) -> Carga {
    match destino {
        Destino::Url(url) => match fetch::bajar(url) {
            Ok(r) => {
                let bytes = r.bytes;
                let pagina = match fetch::clasificar(&r.tipo) {
                    TipoContenido::Html => {
                        let cs = fetch::charset_de_cabecera(&r.tipo)
                            .or_else(|| fetch::charset_de_html(&r.cuerpo));
                        let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
                        let mut a = html::extraer(&texto, &r.url);
                        a.url = r.url.clone();
                        if r.truncada {
                            a.truncado = true;
                        }
                        Pagina::Articulo(a)
                    }
                    TipoContenido::Texto => {
                        let cs = fetch::charset_de_cabecera(&r.tipo);
                        let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
                        let a = html::de_texto_plano(&texto, &r.url);
                        Pagina::Articulo(a)
                    }
                    TipoContenido::Otro(t) => Pagina::Incompatible { tipo: t },
                };
                Carga {
                    url: r.url,
                    bytes,
                    pagina,
                }
            }
            Err(e) => Carga {
                url: url.clone(),
                bytes: 0,
                pagina: Pagina::Error(e.to_string()),
            },
        },
        Destino::Buscar { motor, consulta } => {
            let url = search::url_busqueda(*motor, consulta);
            match fetch::bajar(&url) {
                Ok(r) => {
                    let cs = fetch::charset_de_cabecera(&r.tipo);
                    let texto = fetch::a_texto(&r.cuerpo, cs.as_deref());
                    let a = search::extraer(*motor, &texto, consulta, &r.url);
                    Carga {
                        url: r.url,
                        bytes: r.bytes,
                        pagina: Pagina::Articulo(a),
                    }
                }
                Err(e) => Carga {
                    url,
                    bytes: 0,
                    pagina: Pagina::Error(e.to_string()),
                },
            }
        }
    }
}

// ---------------------------------------------------------------------------
// La app
// ---------------------------------------------------------------------------

pub struct QuedadoApp {
    ajustes: Ajustes,
    campo: String,
    estado: Estado,
    historial: Vec<Entrada>,
    pos: usize,
    rx: Option<Receiver<Carga>>,
    pendiente_mostrar: String,
    pendiente_push: bool,
    datos_sesion: u64,
    pagina_bytes: u64,
    menu: bool,
    aviso: Option<(String, Instant)>,
    scroll_arriba: bool,
    tema_aplicado: bool,
    busqueda: Busqueda,
    progreso: f32,
    pantalla_activa: bool,
    cuerpo_cambio_progreso: bool,
}

impl QuedadoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, inicial: Option<String>) -> Self {
        let ajustes = Ajustes::cargar();
        let mut app = Self {
            ajustes,
            campo: String::new(),
            estado: Estado::Inicio,
            historial: Vec::new(),
            pos: 0,
            rx: None,
            pendiente_mostrar: String::new(),
            pendiente_push: true,
            datos_sesion: 0,
            pagina_bytes: 0,
            menu: false,
            aviso: None,
            scroll_arriba: false,
            tema_aplicado: false,
            busqueda: Busqueda::default(),
            progreso: 0.0,
            pantalla_activa: false,
            cuerpo_cambio_progreso: false,
        };
        app.aplicar_tema(&cc.egui_ctx);
        if let Some(inicio) = inicial
            && let Some(texto) = interpretar_compartido(&inicio)
        {
            app.navegar(&texto, true, &cc.egui_ctx);
        }
        app
    }

    fn paleta(&self) -> Paleta {
        self.ajustes.tema.paleta()
    }

    fn aplicar_tema(&mut self, ctx: &egui::Context) {
        let p = self.paleta();
        let mut v = if self.ajustes.tema.es_oscuro() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = p.fondo;
        v.window_fill = p.barra;
        v.window_stroke = Stroke::new(1.0, p.linea);
        v.window_corner_radius = egui::CornerRadius::same(10);
        v.extreme_bg_color = p.campo;
        v.faint_bg_color = p.barra;
        v.override_text_color = Some(p.texto);
        v.selection.bg_fill = p.enlace.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.enlace);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.linea);
        v.widgets.noninteractive.bg_fill = p.barra;
        v.widgets.noninteractive.weak_bg_fill = p.barra;
        v.widgets.inactive.fg_stroke.color = p.texto;
        v.widgets.inactive.bg_fill = p.campo;
        v.widgets.inactive.weak_bg_fill = p.campo;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.linea);
        v.widgets.hovered.fg_stroke.color = p.enlace;
        v.widgets.hovered.bg_fill = p.linea;
        v.widgets.hovered.weak_bg_fill = p.linea;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.enlace);
        v.widgets.active.fg_stroke.color = p.enlace;
        v.widgets.active.bg_fill = p.enlace.gamma_multiply(0.35);
        v.widgets.active.weak_bg_fill = p.enlace.gamma_multiply(0.35);
        v.widgets.open.fg_stroke.color = p.texto;
        v.widgets.open.bg_fill = p.barra;
        v.widgets.open.weak_bg_fill = p.barra;
        ctx.set_visuals(v);
        // «Letra monoespaciada» vale para todo el texto de la app, no solo
        // para el artículo: también la barra, el menú y los botones.
        let mono = self.ajustes.mono;
        ctx.all_styles_mut(|style| {
            for font in style.text_styles.values_mut() {
                font.family = if mono {
                    egui::FontFamily::Monospace
                } else {
                    egui::FontFamily::Proportional
                };
            }
        });
        self.tema_aplicado = true;
    }

    fn reiniciar_busqueda(&mut self) {
        self.busqueda = Busqueda::default();
        self.progreso = 0.0;
    }

    /// Recalcula las coincidencias de la página actual con la consulta actual.
    fn recalcular_busqueda(&mut self) {
        self.busqueda.coincidencias.clear();
        self.busqueda.actual = 0;
        self.busqueda.truncada = false;
        self.busqueda.pendiente = None;
        self.busqueda.posiciones.clear();
        self.busqueda.desplazamiento = None;
        let consulta = self.busqueda.consulta.trim().to_string();
        if consulta.is_empty() {
            return;
        }
        if let Estado::Leyendo(a) = &self.estado {
            let (coincidencias, truncada) = buscar_en_articulo(a, &consulta);
            self.busqueda.truncada = truncada;
            if !coincidencias.is_empty() {
                self.busqueda.posiciones = vec![None; coincidencias.len()];
                self.busqueda.coincidencias = coincidencias;
                self.busqueda.pendiente = Some(0);
            }
        }
    }

    fn mover_coincidencia(&mut self, paso: isize) {
        let total = self.busqueda.coincidencias.len();
        if total == 0 {
            return;
        }
        let actual = self.busqueda.actual.min(total - 1);
        self.busqueda.actual = if paso >= 0 {
            (actual + 1) % total
        } else {
            (actual + total - 1) % total
        };
        self.busqueda.pendiente = Some(self.busqueda.actual);
    }

    fn cerrar_busqueda(&mut self) {
        self.busqueda = Busqueda::default();
    }

    fn avisar(&mut self, texto: impl Into<String>) {
        self.aviso = Some((texto.into(), Instant::now()));
    }

    /// URL de la página actual, si hay alguna.
    fn url_actual(&self) -> Option<String> {
        match &self.estado {
            Estado::Leyendo(a) => Some(a.url.clone()),
            Estado::Incompatible { url, .. } | Estado::Error { url, .. } => Some(url.clone()),
            _ => None,
        }
    }

    fn puede_atras(&self) -> bool {
        self.pos > 0
            || (!matches!(self.estado, Estado::Leyendo(_) | Estado::Inicio)
                && !self.historial.is_empty())
    }

    fn puede_adelante(&self) -> bool {
        self.pos + 1 < self.historial.len() && !matches!(self.estado, Estado::Inicio)
    }

    fn navegar(&mut self, entrada: &str, empujar: bool, ctx: &egui::Context) {
        let Some(mut destino) = destino_de(entrada) else {
            return;
        };
        self.reiniciar_busqueda();
        // El buscador elegido en ajustes manda sobre las consultas.
        if let Destino::Buscar { motor, .. } = &mut destino {
            *motor = self.ajustes.motor;
        }
        let mostrar = match &destino {
            Destino::Url(u) => u.clone(),
            Destino::Buscar { consulta, .. } => consulta.clone(),
        };
        self.campo = mostrar.clone();
        self.estado = Estado::Cargando {
            mostrar: mostrar.clone(),
            inicio: Instant::now(),
        };
        self.pendiente_mostrar = mostrar;
        self.pendiente_push = empujar;
        self.pagina_bytes = 0;
        self.rx = Some(lanzar(destino));
        self.scroll_arriba = true;
        self.menu = false;
        ctx.request_repaint();
    }

    fn mostrar_historial(&mut self) {
        if let Some(e) = self.historial.get(self.pos).cloned() {
            self.campo = e.mostrar.clone();
            self.articulo_visible(e.articulo, e.bytes);
        }
    }

    fn articulo_visible(&mut self, articulo: Articulo, bytes: u64) {
        self.pagina_bytes = bytes;
        self.estado = Estado::Leyendo(articulo);
        self.scroll_arriba = true;
        self.rx = None;
        self.reiniciar_busqueda();
    }

    fn atras(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
            self.mostrar_historial();
        } else if !matches!(self.estado, Estado::Leyendo(_) | Estado::Inicio)
            && !self.historial.is_empty()
        {
            self.mostrar_historial();
        }
    }

    fn adelante(&mut self) {
        if self.pos + 1 < self.historial.len() {
            self.pos += 1;
            self.mostrar_historial();
        }
    }

    fn recargar(&mut self, ctx: &egui::Context) {
        let entrada = self.campo.clone();
        if entrada.trim().is_empty() {
            return;
        }
        let empujar = !matches!(self.estado, Estado::Leyendo(_));
        self.navegar(&entrada, empujar, ctx);
    }

    fn recibir(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else {
            return;
        };
        match rx.try_recv() {
            Ok(carga) => {
                self.rx = None;
                self.datos_sesion = self.datos_sesion.saturating_add(carga.bytes);
                self.pagina_bytes = carga.bytes;
                match carga.pagina {
                    Pagina::Articulo(mut a) => {
                        a.url = carga.url.clone();
                        if self.pendiente_push {
                            self.historial.truncate(self.pos + 1);
                            self.historial.push(Entrada {
                                mostrar: self.pendiente_mostrar.clone(),
                                url: carga.url.clone(),
                                articulo: a.clone(),
                                bytes: carga.bytes,
                            });
                            // Como mucho 20 páginas en memoria (atrás/adelante).
                            while self.historial.len() > 20 {
                                self.historial.remove(0);
                            }
                            self.pos = self.historial.len() - 1;
                        } else if let Some(e) = self.historial.get_mut(self.pos) {
                            e.articulo = a.clone();
                            e.url = carga.url.clone();
                            e.bytes = carga.bytes;
                        }
                        self.estado = Estado::Leyendo(a);
                    }
                    Pagina::Incompatible { tipo } => {
                        self.estado = Estado::Incompatible {
                            url: carga.url,
                            tipo,
                        };
                        self.reiniciar_busqueda();
                    }
                    Pagina::Error(mensaje) => {
                        self.estado = Estado::Error {
                            url: carga.url,
                            mensaje,
                        };
                        self.reiniciar_busqueda();
                    }
                }
                self.scroll_arriba = true;
                ctx.request_repaint();
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.estado = Estado::Error {
                    url: self.campo.clone(),
                    mensaje: "la descarga se cortó de forma inesperada".into(),
                };
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Interfaz
// ---------------------------------------------------------------------------

impl eframe::App for QuedadoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.recibir(&ctx);
        if !self.tema_aplicado {
            self.aplicar_tema(&ctx);
        }
        if let Some((_, t)) = &self.aviso {
            if t.elapsed() > Duration::from_secs(3) {
                self.aviso = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        self.barra_superior(ui);
        self.barra_inferior(ui);
        self.cuerpo(ui);
        self.ventana_menu(&ctx);
        // Mantener la pantalla encendida solo mientras hay lectura en curso
        // (cargando o leyendo); en el inicio o en un error no hace falta.
        // Se revisa al final para que un cambio hecho en el menú surta efecto
        // en el mismo fotograma en que se toca la casilla.
        let pantalla = self.ajustes.pantalla_encendida
            && matches!(self.estado, Estado::Leyendo(_) | Estado::Cargando { .. });
        if pantalla != self.pantalla_activa {
            sincronizar_pantalla(pantalla);
            self.pantalla_activa = pantalla;
        }
        if self.cuerpo_cambio_progreso {
            self.cuerpo_cambio_progreso = false;
            ctx.request_repaint();
        }
    }
}

impl QuedadoApp {
    fn barra_superior(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.paleta();
        let grande = self.ajustes.controles_grandes;
        let alto = if grande { 44.0 } else { 34.0 };
        let lado_menu = if grande { 44.0 } else { 34.0 };
        let lado_limpiar = if grande { 36.0 } else { 26.0 };
        let marco = egui::Frame::NONE
            .fill(p.barra)
            .inner_margin(egui::Margin::symmetric(
                if grande { 8 } else { 6 },
                if grande { 8 } else { 6 },
            ));
        let mut ir_a: Option<String> = None;
        let mut accion: Option<Accion> = None;

        egui::Panel::top("arriba").frame(marco).show(ui, |ui| {
            if grande {
                // Con controles grandes la barra se parte en dos filas para
                // que el campo tenga sitio en pantallas estrechas.
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        self.botones_nav(ui, &p, grande, &mut accion);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let menu_texto = if self.menu { "×" } else { "☰" };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(menu_texto).size(22.0))
                                        .frame(false)
                                        .min_size(Vec2::new(lado_menu, alto)),
                                )
                                .clicked()
                            {
                                self.menu = !self.menu;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        let reserva = lado_limpiar + 6.0 + 46.0 + 6.0;
                        let ancho_campo = (ui.available_width() - reserva).max(80.0);
                        if let Some(entrada) = self.campo_direccion(ui, &p, true, ancho_campo) {
                            ir_a = Some(entrada);
                        }
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    self.botones_nav(ui, &p, grande, &mut accion);
                    let reserva = 80.0
                        + if self.campo.is_empty() {
                            0.0
                        } else {
                            lado_limpiar + 4.0
                        };
                    let ancho_campo = (ui.available_width() - reserva).max(70.0);
                    if let Some(entrada) = self.campo_direccion(ui, &p, false, ancho_campo) {
                        ir_a = Some(entrada);
                    }
                    let menu_texto = if self.menu { "×" } else { "☰" };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(menu_texto).size(18.0))
                                .frame(false)
                                .min_size(Vec2::new(lado_menu, alto)),
                        )
                        .clicked()
                    {
                        self.menu = !self.menu;
                    }
                });
            }
        });

        if let Some(entrada) = ir_a {
            self.navegar(&entrada, true, &ctx);
        }
        self.ejecutar_accion(accion, &ctx);
    }

    fn botones_nav(
        &mut self,
        ui: &mut egui::Ui,
        p: &Paleta,
        grande: bool,
        accion: &mut Option<Accion>,
    ) {
        if boton(ui, "◀", self.puede_atras(), p, grande).clicked() {
            self.atras();
        }
        if boton(ui, "▶", self.puede_adelante(), p, grande).clicked() {
            self.adelante();
        }
        if boton(ui, "⟳", !self.campo.trim().is_empty(), p, grande).clicked() {
            *accion = Some(Accion::Reintentar);
        }
    }

    /// Campo de dirección con su botón de limpiar y «Ir».
    fn campo_direccion(
        &mut self,
        ui: &mut egui::Ui,
        p: &Paleta,
        grande: bool,
        ancho_campo: f32,
    ) -> Option<String> {
        let alto = if grande { 44.0 } else { 34.0 };
        let icono = if grande { 19.0 } else { 16.0 };
        let texto_boton = if grande { 16.0 } else { 14.0 };
        let lado_limpiar = if grande { 36.0 } else { 26.0 };
        let campo = egui::TextEdit::singleline(&mut self.campo)
            .hint_text("Dirección o búsqueda")
            .desired_width(ancho_campo)
            .margin(Vec2::new(
                if grande { 10.0 } else { 8.0 },
                if grande { 10.0 } else { 7.0 },
            ));
        let resp = ui.add(campo);
        let campo_id = resp.id;
        // Al entrar en el campo seleccionamos todo: así se escribe
        // una dirección nueva encima de la anterior sin borrar a mano.
        if resp.gained_focus()
            && !self.campo.is_empty()
            && let Some(mut estado) =
                egui::widgets::text_edit::TextEditState::load(ui.ctx(), campo_id)
        {
            let fin = self.campo.chars().count();
            estado
                .cursor
                .set_char_range(Some(egui::text_selection::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(fin),
                )));
            estado.store(ui.ctx(), campo_id);
        }
        let mut ir_a = None;
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            ir_a = Some(self.campo.clone());
        }
        if !self.campo.is_empty() {
            let limpiar = egui::Button::new(RichText::new("×").size(icono).color(p.tenue))
                .frame(false)
                .min_size(Vec2::new(lado_limpiar, alto));
            if ui.add(limpiar).clicked() {
                self.campo.clear();
                ui.ctx().memory_mut(|m| m.surrender_focus(campo_id));
            }
        }
        if ui
            .add_enabled(
                !self.campo.trim().is_empty(),
                egui::Button::new(RichText::new("Ir").size(texto_boton))
                    .min_size(Vec2::new(if grande { 46.0 } else { 38.0 }, alto)),
            )
            .clicked()
        {
            ir_a = Some(self.campo.clone());
            ui.ctx().memory_mut(|m| m.surrender_focus(campo_id));
        }
        ir_a
    }

    fn barra_inferior(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.paleta();
        let grande = self.ajustes.controles_grandes;
        let tam = if grande { 14.0 } else { 12.5 };
        let marco = egui::Frame::NONE
            .fill(p.barra)
            .inner_margin(egui::Margin::symmetric(
                if grande { 12 } else { 10 },
                if grande { 8 } else { 6 },
            ));
        let mut accion: Option<Accion> = None;
        let url = self.url_actual();
        let info = self.texto_pie();

        egui::Panel::bottom("abajo").frame(marco).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some((aviso, _)) = &self.aviso {
                    ui.label(RichText::new(aviso).size(tam).color(p.enlace));
                } else {
                    ui.label(
                        RichText::new(info)
                            .size(if grande { 13.0 } else { 12.0 })
                            .color(p.tenue),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if let Some(u) = &url {
                        if !u.is_empty()
                            && !grande
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Abrir fuera").size(tam).color(p.enlace),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                        {
                            accion = Some(Accion::Abrir(u.clone()));
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Compartir").size(tam).color(p.enlace),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            accion = Some(Accion::Compartir(u.clone()));
                        }
                    }
                });
            });
        });

        self.ejecutar_accion(accion, &ctx);
    }

    fn texto_pie(&self) -> String {
        let sesion = fmt_bytes(self.datos_sesion);
        match &self.estado {
            Estado::Cargando { .. } => format!("buscando…  ·  sesión {sesion}"),
            Estado::Leyendo(_) => {
                format!(
                    "{}  ·  {:.0} %  ·  sesión {sesion}",
                    fmt_bytes(self.pagina_bytes),
                    self.progreso * 100.0
                )
            }
            Estado::Incompatible { .. } => format!("no compatible  ·  sesión {sesion}"),
            Estado::Error { .. } => format!("sin página  ·  sesión {sesion}"),
            Estado::Inicio => format!("listo para leer  ·  sesión {sesion}"),
        }
    }

    fn cuerpo(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.paleta();
        let mut ir_a: Option<String> = None;
        let mut accion: Option<Accion> = None;
        let mut accion_busqueda: Option<AccionBusqueda> = None;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.fondo)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| match &self.estado {
                Estado::Inicio => inicio_ui(ui, &p),
                Estado::Cargando { mostrar, inicio } => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.add(egui::Spinner::new().size(28.0).color(p.enlace));
                        ui.add_space(14.0);
                        ui.label(RichText::new("Cargando…").size(17.0).color(p.texto));
                        ui.add_space(4.0);
                        ui.label(RichText::new(mostrar).size(13.0).color(p.tenue));
                        ui.label(
                            RichText::new(format!(
                                "{} s · solo HTML, sin imágenes ni anuncios",
                                inicio.elapsed().as_secs()
                            ))
                            .size(12.0)
                            .color(p.tenue),
                        );
                        ui.add_space(18.0);
                        if ui.button("Cancelar").clicked() {
                            accion = Some(Accion::Cancelar);
                        }
                    });
                }
                Estado::Leyendo(articulo) => {
                    if self.busqueda.abierta {
                        ui.add_space(2.0);
                        accion_busqueda = Some(barra_busqueda(
                            ui,
                            &mut self.busqueda,
                            &self.ajustes,
                            &p,
                        ));
                        ui.add_space(4.0);
                    }
                    let (enlace, progreso) = lector_ui(
                        ui,
                        articulo,
                        &self.ajustes,
                        &p,
                        &mut self.scroll_arriba,
                        &mut self.busqueda,
                    );
                    if (self.progreso - progreso).abs() > 0.0005 {
                        self.cuerpo_cambio_progreso = true;
                    }
                    self.progreso = progreso;
                    if let Some(link) = enlace {
                        ir_a = Some(link);
                    }
                }
                Estado::Incompatible { url, tipo } => {
                    let nombre = fetch::TipoContenido::Otro(tipo.clone()).nombre_legible();
                    ui.vertical_centered(|ui| {
                        ui.add_space(50.0);
                        ui.label(RichText::new("Esto no es texto").size(24.0).color(p.texto));
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Lo que hay ahí es {nombre}."))
                                .size(15.0)
                                .color(p.tenue),
                        );
                        ui.label(
                            RichText::new("Quedado solo lee páginas HTML: ni imágenes, ni vídeo, ni PDF, ni audio.")
                                .size(13.0)
                                .color(p.tenue),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(url).size(12.5).color(p.texto));
                        ui.add_space(20.0);
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 260.0).max(0.0) / 2.0);
                            if ui.button("Abrir en el navegador").clicked() {
                                accion = Some(Accion::Abrir(url.clone()));
                            }
                            if ui.button("Volver").clicked() {
                                accion = Some(Accion::Volver);
                            }
                        });
                    });
                }
                Estado::Error { url, mensaje } => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(50.0);
                        ui.label(RichText::new("No se pudo cargar").size(24.0).color(p.texto));
                        ui.add_space(10.0);
                        ui.label(RichText::new(mensaje).size(15.0).color(p.tenue));
                        ui.add_space(8.0);
                        ui.label(RichText::new(url).size(12.5).color(p.texto));
                        ui.add_space(20.0);
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 300.0).max(0.0) / 2.0);
                            if ui.button("Reintentar").clicked() {
                                accion = Some(Accion::Reintentar);
                            }
                            if ui.button("Abrir fuera").clicked() {
                                accion = Some(Accion::Abrir(url.clone()));
                            }
                            if ui.button("Volver").clicked() {
                                accion = Some(Accion::Volver);
                            }
                        });
                    });
                }
            });

        if let Some(acc) = accion_busqueda {
            if acc.cerrar {
                self.cerrar_busqueda();
            } else {
                if acc.consulta_cambio {
                    self.recalcular_busqueda();
                    ctx.request_repaint();
                }
                if acc.siguiente {
                    self.mover_coincidencia(1);
                    ctx.request_repaint();
                }
                if acc.anterior {
                    self.mover_coincidencia(-1);
                    ctx.request_repaint();
                }
            }
        }
        if let Some(u) = ir_a {
            self.navegar(&u, true, &ctx);
        }
        self.ejecutar_accion(accion, &ctx);
    }

    fn ventana_menu(&mut self, ctx: &egui::Context) {
        if !self.menu {
            return;
        }
        let mut abierto = self.menu;
        let p = self.paleta();
        let mut cambio_tema = false;
        let mut cambios = false;
        let mut accion: Option<Accion> = None;
        let mut abrir_busqueda = false;
        let mut cerrar_busqueda = false;
        let url = self.url_actual();
        let texto_pagina = match &self.estado {
            Estado::Leyendo(a) => Some(a.texto_plano()),
            _ => None,
        };
        let leyendo = matches!(self.estado, Estado::Leyendo(_));
        let busqueda_abierta = self.busqueda.abierta;
        let grande = self.ajustes.controles_grandes;
        let alto_ventana = ctx.content_rect().height();

        egui::Window::new("Menú")
            .open(&mut abierto)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(310.0);
                ui.spacing_mut().interact_size.y = if grande { 38.0 } else { 26.0 };
                egui::ScrollArea::vertical()
                    .max_height((alto_ventana * 0.68).max(260.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Tema").size(13.0).color(p.tenue));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for t in Tema::TODOS {
                                let tp = t.paleta();
                                let seleccionado = self.ajustes.tema == t;
                                let texto =
                                    RichText::new(t.nombre()).size(13.5).color(tp.texto);
                                let boton = egui::Button::new(texto)
                                    .fill(tp.fondo)
                                    .stroke(Stroke::new(
                                        if seleccionado { 2.0 } else { 1.0 },
                                        if seleccionado { tp.enlace } else { tp.linea },
                                    ))
                                    .min_size(Vec2::new(
                                        138.0,
                                        if grande { 38.0 } else { 30.0 },
                                    ));
                                if ui.add(boton).clicked() && !seleccionado {
                                    self.ajustes.tema = t;
                                    cambio_tema = true;
                                }
                            }
                        });
                        ui.add_space(10.0);

                        ui.label(RichText::new("Tamaño de letra").size(13.0).color(p.tenue));
                        ui.horizontal(|ui| {
                            if ui.button("A−").clicked() {
                                self.ajustes.letra =
                                    (self.ajustes.letra - 1.0).clamp(13.0, 32.0);
                                cambios = true;
                            }
                            ui.label(
                                RichText::new(format!("{:.0} pt", self.ajustes.letra))
                                    .size(15.0)
                                    .color(p.texto),
                            );
                            if ui.button("A+").clicked() {
                                self.ajustes.letra =
                                    (self.ajustes.letra + 1.0).clamp(13.0, 32.0);
                                cambios = true;
                            }
                        });
                        ui.add_space(8.0);

                        ui.label(RichText::new("Ancho de columna").size(13.0).color(p.tenue));
                        ui.horizontal_wrapped(|ui| {
                            for a in Ancho::TODOS {
                                if ui
                                    .radio_value(&mut self.ajustes.ancho, a, a.nombre())
                                    .changed()
                                {
                                    cambios = true;
                                }
                            }
                        });
                        ui.add_space(6.0);

                        ui.label(RichText::new("Interlineado").size(13.0).color(p.tenue));
                        ui.horizontal_wrapped(|ui| {
                            for i in Interlineado::TODOS {
                                if ui
                                    .radio_value(
                                        &mut self.ajustes.interlineado,
                                        i,
                                        i.nombre(),
                                    )
                                    .changed()
                                {
                                    cambios = true;
                                }
                            }
                        });
                        ui.add_space(8.0);

                        if ui
                            .checkbox(&mut self.ajustes.espaciado, "Espaciado entre letras")
                            .changed()
                        {
                            cambios = true;
                        }
                        if ui
                            .checkbox(&mut self.ajustes.mono, "Letra monoespaciada")
                            .changed()
                        {
                            cambios = true;
                            cambio_tema = true;
                        }
                        if ui
                            .checkbox(
                                &mut self.ajustes.enlaces_fuertes,
                                "Enlaces más visibles",
                            )
                            .changed()
                        {
                            cambios = true;
                        }
                        if ui
                            .checkbox(&mut self.ajustes.controles_grandes, "Controles grandes")
                            .changed()
                        {
                            cambios = true;
                        }
                        if ui.button("Restablecer apariencia").clicked() {
                            self.ajustes.restablecer_apariencia();
                            cambios = true;
                            cambio_tema = true;
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(RichText::new("Buscador").size(13.0).color(p.tenue));
                        for m in Motor::TODOS {
                            if ui
                                .radio_value(&mut self.ajustes.motor, m, m.nombre())
                                .changed()
                            {
                                cambios = true;
                            }
                            ui.label(RichText::new(m.nota()).size(11.5).color(p.tenue));
                        }

                        if leyendo {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.label(RichText::new("Lectura").size(13.0).color(p.tenue));
                            let etiqueta_buscar = if busqueda_abierta {
                                "Cerrar búsqueda en la página"
                            } else {
                                "Buscar en la página"
                            };
                            if ui.button(etiqueta_buscar).clicked() {
                                if busqueda_abierta {
                                    cerrar_busqueda = true;
                                } else {
                                    abrir_busqueda = true;
                                }
                            }
                        }
                        if ui
                            .checkbox(
                                &mut self.ajustes.pantalla_encendida,
                                "Mantener pantalla encendida",
                            )
                            .changed()
                        {
                            cambios = true;
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(4.0);
                        if let Some(u) = url.as_ref().filter(|u| !u.is_empty()) {
                            if ui.button("Compartir enlace").clicked() {
                                accion = Some(Accion::Compartir(u.clone()));
                            }
                            if ui.button("Abrir en navegador externo").clicked() {
                                accion = Some(Accion::Abrir(u.clone()));
                            }
                            if ui.button("Copiar dirección").clicked() {
                                accion = Some(Accion::CopiarDireccion(u.clone()));
                            }
                        }
                        if let Some(t) = &texto_pagina
                            && ui.button("Copiar texto de la página").clicked()
                        {
                            accion = Some(Accion::Copiar(t.clone()));
                        }
                        if ui.button("Volver al inicio").clicked() {
                            accion = Some(Accion::IrInicio);
                        }
                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Quedado {VERSION} · MIT · sin cuentas ni rastreo\nSesión: {} descargados",
                                fmt_bytes(self.datos_sesion)
                            ))
                            .size(11.5)
                            .color(p.tenue),
                        );
                    });
            });

        self.menu = abierto;
        if cerrar_busqueda {
            self.busqueda = Busqueda::default();
        } else if abrir_busqueda {
            self.menu = false;
            self.busqueda = Busqueda {
                abierta: true,
                enfocar: true,
                ..Default::default()
            };
            ctx.request_repaint();
        }
        if cambio_tema {
            self.aplicar_tema(ctx);
        }
        if cambios {
            self.ajustes.guardar();
        }
        self.ejecutar_accion(accion, ctx);
    }

    fn ejecutar_accion(&mut self, accion: Option<Accion>, ctx: &egui::Context) {
        let Some(accion) = accion else {
            return;
        };
        match accion {
            Accion::Cancelar => {
                self.rx = None;
                self.estado = Estado::Inicio;
                self.avisar("Descarga cancelada");
            }
            Accion::Reintentar => self.recargar(ctx),
            Accion::Abrir(url) => match abrir_externo(&url) {
                Ok(()) => self.avisar("Abriendo en el navegador…"),
                Err(e) => self.avisar(format!("No pude abrir: {e}")),
            },
            Accion::Volver => self.atras(),
            Accion::Compartir(url) => {
                compartir_texto(&url, ctx);
                self.avisar("Enlace listo para compartir");
            }
            Accion::Copiar(texto) => {
                copiar_texto(&texto, ctx);
                self.avisar("Texto copiado");
            }
            Accion::CopiarDireccion(url) => {
                copiar_texto(&url, ctx);
                self.avisar("Dirección copiada");
            }
            Accion::IrInicio => {
                self.rx = None;
                self.menu = false;
                self.campo.clear();
                self.estado = Estado::Inicio;
                self.reiniciar_busqueda();
            }
        }
    }
}

fn inicio_ui(ui: &mut egui::Ui, p: &Paleta) {
    ui.vertical_centered(|ui| {
        ui.add_space(64.0);
        ui.label(RichText::new("Quedado").size(42.0).color(p.enlace));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Leer con los datos justos")
                .size(17.0)
                .color(p.texto),
        );
        ui.add_space(22.0);
        ui.label(
            RichText::new("Solo texto: sin imágenes, sin vídeo, sin JavaScript, sin anuncios.")
                .size(14.0)
                .color(p.tenue),
        );
        ui.label(
            RichText::new("Una pestaña, una petición por página, sin cuentas ni rastreo.")
                .size(14.0)
                .color(p.tenue),
        );
        ui.add_space(26.0);
        ui.label(
            RichText::new("Escribe una dirección o una búsqueda arriba")
                .size(14.0)
                .color(p.enlace),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new("O comparte un enlace con Quedado desde cualquier app.")
                .size(13.0)
                .color(p.tenue),
        );
    });
}

/// Botón compacto de la barra superior.
fn boton(ui: &mut egui::Ui, texto: &str, activo: bool, p: &Paleta, grande: bool) -> egui::Response {
    let color = if activo {
        p.texto
    } else {
        p.tenue.gamma_multiply(0.5)
    };
    let tam = if grande { 19.0 } else { 16.0 };
    let alto = if grande { 44.0 } else { 34.0 };
    let lado = if grande { 44.0 } else { 32.0 };
    ui.add_enabled(
        activo,
        egui::Button::new(RichText::new(texto).size(tam).color(color))
            .frame(false)
            .min_size(Vec2::new(lado, alto)),
    )
}

/// Barra de búsqueda dentro de la página (sin red: busca en el texto ya leído).
fn barra_busqueda(
    ui: &mut egui::Ui,
    b: &mut Busqueda,
    ajustes: &Ajustes,
    p: &Paleta,
) -> AccionBusqueda {
    let mut accion = AccionBusqueda::default();
    let grande = ajustes.controles_grandes;
    let alto = if grande { 42.0 } else { 34.0 };
    let tam = if grande { 15.0 } else { 13.5 };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let reserva = if grande { 190.0 } else { 158.0 };
        let ancho_campo = (ui.available_width() - reserva).max(80.0);
        let campo = egui::TextEdit::singleline(&mut b.consulta)
            .hint_text("Buscar en la página")
            .desired_width(ancho_campo)
            .margin(Vec2::new(8.0, if grande { 9.0 } else { 6.0 }));
        let resp = ui.add(campo);
        if b.enfocar {
            resp.request_focus();
            b.enfocar = false;
        }
        if resp.changed() {
            accion.consulta_cambio = true;
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            accion.siguiente = true;
        }
        let total = b.coincidencias.len();
        let hay = total > 0;
        let lado_flecha = if grande { 36.0 } else { 26.0 };
        let prev = egui::Button::new(RichText::new("◀").size(tam))
            .frame(false)
            .min_size(Vec2::new(lado_flecha, alto));
        if ui.add_enabled(hay, prev).clicked() {
            accion.anterior = true;
        }
        let next = egui::Button::new(RichText::new("▶").size(tam))
            .frame(false)
            .min_size(Vec2::new(lado_flecha, alto));
        if ui.add_enabled(hay, next).clicked() {
            accion.siguiente = true;
        }
        let etiqueta = if b.consulta.trim().is_empty() {
            String::new()
        } else if total == 0 {
            "0/0".to_string()
        } else {
            let extra = if b.truncada { "+" } else { "" };
            format!("{}/{}{}", b.actual.min(total - 1) + 1, total, extra)
        };
        if !etiqueta.is_empty() {
            ui.label(
                RichText::new(etiqueta)
                    .size(if grande { 14.0 } else { 12.0 })
                    .color(p.tenue),
            );
        }
        let cerrar = egui::Button::new(
            RichText::new("×")
                .size(if grande { 20.0 } else { 17.0 })
                .color(p.tenue),
        )
        .frame(false)
        .min_size(Vec2::new(if grande { 36.0 } else { 28.0 }, alto));
        if ui.add(cerrar).clicked() {
            accion.cerrar = true;
        }
    });
    accion
}

/// Busca `consulta` en `texto` sin distinguir mayúsculas. Devuelve rangos en
/// índices de caracteres y si se alcanzó el tope de coincidencias.
fn coincidencias_texto(texto: &str, consulta: &str, limite: usize) -> (Vec<Range<usize>>, bool) {
    let q: Vec<char> = consulta.chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() || limite == 0 {
        return (Vec::new(), false);
    }
    let mut plegado: Vec<char> = Vec::with_capacity(texto.chars().count());
    let mut mapa: Vec<usize> = Vec::with_capacity(texto.chars().count());
    for (i, c) in texto.chars().enumerate() {
        for lc in c.to_lowercase() {
            plegado.push(lc);
            mapa.push(i);
        }
    }
    let mut salida = Vec::new();
    let mut i = 0usize;
    while i + q.len() <= plegado.len() {
        if salida.len() >= limite {
            return (salida, true);
        }
        let mut coincide = true;
        for (k, qc) in q.iter().enumerate() {
            if plegado[i + k] != *qc {
                coincide = false;
                break;
            }
        }
        if coincide {
            salida.push(mapa[i]..mapa[i + q.len() - 1] + 1);
            i += q.len();
        } else {
            i += 1;
        }
    }
    (salida, false)
}

fn agregar_coincidencias(
    salida: &mut Vec<Coincidencia>,
    bloque: usize,
    parte: Parte,
    texto: &str,
    consulta: &str,
) -> bool {
    let limite = MAX_COINCIDENCIAS.saturating_sub(salida.len());
    if limite == 0 {
        return true;
    }
    let (rangos, truncada) = coincidencias_texto(texto, consulta, limite);
    for rango in rangos {
        salida.push(Coincidencia {
            bloque,
            parte,
            rango,
        });
    }
    truncada
}

/// El primer bloque se omite si repite el título de la página (que ya se
/// pinta como cabecera del lector).
fn bloque_omitido(a: &Articulo, i: usize, bloque: &Bloque) -> bool {
    if i != 0 {
        return false;
    }
    let Bloque::Titulo { runs, .. } = bloque else {
        return false;
    };
    let h = texto_de(runs).trim().to_lowercase();
    let t = a.titulo.trim().to_lowercase();
    !h.is_empty()
        && (t == h
            || t.starts_with(&format!("{h} "))
            || t.starts_with(&format!("{h} -"))
            || t.starts_with(&format!("{h} |")))
}

fn buscar_en_articulo(a: &Articulo, consulta: &str) -> (Vec<Coincidencia>, bool) {
    let mut salida = Vec::new();
    let mut truncada = false;
    'bloques: for (bi, b) in a.bloques.iter().enumerate() {
        if bloque_omitido(a, bi, b) {
            continue;
        }
        match b {
            Bloque::Titulo { runs, .. } | Bloque::Parrafo(runs) | Bloque::Cita(runs) => {
                let texto = texto_de(runs);
                if agregar_coincidencias(&mut salida, bi, Parte::Bloque, &texto, consulta) {
                    truncada = true;
                    break 'bloques;
                }
            }
            Bloque::Lista { items, .. } => {
                for (ii, item) in items.iter().enumerate() {
                    let texto = texto_de(item);
                    if agregar_coincidencias(&mut salida, bi, Parte::Item(ii), &texto, consulta) {
                        truncada = true;
                        break 'bloques;
                    }
                }
            }
            Bloque::Tabla { filas } => {
                for (fi, fila) in filas.iter().enumerate() {
                    for (ci, celda) in fila.iter().enumerate() {
                        let texto = texto_de(celda);
                        if agregar_coincidencias(
                            &mut salida,
                            bi,
                            Parte::Celda {
                                fila: fi,
                                celda: ci,
                            },
                            &texto,
                            consulta,
                        ) {
                            truncada = true;
                            break 'bloques;
                        }
                    }
                }
            }
            Bloque::Definicion {
                termino,
                definicion,
            } => {
                let texto = texto_de(termino);
                if agregar_coincidencias(&mut salida, bi, Parte::Termino, &texto, consulta) {
                    truncada = true;
                    break 'bloques;
                }
                let texto = texto_de(definicion);
                if agregar_coincidencias(&mut salida, bi, Parte::Definicion, &texto, consulta) {
                    truncada = true;
                    break 'bloques;
                }
            }
            Bloque::Pre(texto) => {
                if agregar_coincidencias(&mut salida, bi, Parte::Bloque, texto, consulta) {
                    truncada = true;
                    break 'bloques;
                }
            }
            Bloque::Separador => {}
        }
    }
    (salida, truncada)
}

/// Coincidencias que caen en una parte concreta de un bloque: índice global,
/// rango de caracteres y si es la coincidencia actual.
fn resaltes_de(
    busqueda: &Busqueda,
    bloque: usize,
    parte: Parte,
) -> Vec<(usize, Range<usize>, bool)> {
    if busqueda.coincidencias.is_empty() {
        return Vec::new();
    }
    busqueda
        .coincidencias
        .iter()
        .enumerate()
        .filter(|(_, c)| c.bloque == bloque && c.parte == parte)
        .map(|(i, c)| (i, c.rango.clone(), i == busqueda.actual))
        .collect()
}

// ---------------------------------------------------------------------------
// Lector: pintar bloques y detectar clics en enlaces
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ResultadoBloque {
    enlace: Option<String>,
    posiciones: Vec<(usize, f32)>,
}

#[allow(clippy::too_many_arguments)]
fn lector_ui(
    ui: &mut egui::Ui,
    a: &Articulo,
    ajustes: &Ajustes,
    p: &Paleta,
    scroll_arriba: &mut bool,
    busqueda: &mut Busqueda,
) -> (Option<String>, f32) {
    let mut enlace = None;
    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if *scroll_arriba {
        scroll = scroll.scroll_offset(Vec2::ZERO);
        *scroll_arriba = false;
    }
    // Si hay una coincidencia pendiente y ya tenemos su posición del
    // fotograma anterior, desplazamos el scroll hasta ella.
    if let Some(i) = busqueda.pendiente
        && let Some(Some(y)) = busqueda.posiciones.get(i).copied()
    {
        busqueda.pendiente = None;
        busqueda.desplazamiento = Some((y - 14.0).max(0.0));
    }
    if let Some(y) = busqueda.desplazamiento.take() {
        scroll = scroll.vertical_scroll_offset(y);
    }
    let letra = ajustes.letra;

    let mut posiciones_totales: Vec<(usize, f32)> = Vec::new();
    let salida = scroll.show(ui, |ui| {
        let disponible = ui.available_width();
        let ancho = ajustes.ancho.columna(disponible);
        let margen = ((disponible - ancho) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            if margen > 1.0 {
                ui.add_space(margen);
            }
            ui.vertical(|ui| {
                ui.set_max_width(ancho);

                let titulo = a.titulo.trim();
                if !titulo.is_empty() {
                    let mut rt = RichText::new(titulo)
                        .size((letra * 1.5).min(34.0))
                        .color(p.texto);
                    if ajustes.mono {
                        rt = rt.monospace();
                    }
                    ui.label(rt);
                    ui.add_space(3.0);
                }
                if let Ok(u) = url::Url::parse(&a.url)
                    && let Some(host) = u.host_str()
                {
                    let mut rt = RichText::new(host).size(letra * 0.72).color(p.tenue);
                    if ajustes.mono {
                        rt = rt.monospace();
                    }
                    ui.label(rt);
                }
                ui.add_space(10.0);

                for (i, bloque) in a.bloques.iter().enumerate() {
                    // No repetimos el título de la página al principio.
                    if bloque_omitido(a, i, bloque) {
                        continue;
                    }
                    let res = bloque_ui(ui, i, bloque, ajustes, p, ancho, busqueda);
                    if let Some(link) = res.enlace {
                        enlace = Some(link);
                    }
                    posiciones_totales.extend(res.posiciones);
                    ui.add_space(match bloque {
                        Bloque::Titulo { nivel, .. } => {
                            if *nivel <= 2 {
                                letra * 0.55
                            } else {
                                letra * 0.4
                            }
                        }
                        Bloque::Separador => letra * 0.3,
                        _ => letra * 0.65,
                    });
                }

                if a.truncado {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("… (la página era enorme y la corté aquí)")
                            .italics()
                            .size(letra * 0.85)
                            .color(p.tenue),
                    );
                }
                if a.necesita_js && !a.bloques.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "Puede que a esta página le falte contenido: casi todo se carga con JavaScript, y Quedado no lo ejecuta.",
                        )
                        .italics()
                        .size(letra * 0.82)
                        .color(p.tenue),
                    );
                }
                ui.add_space(30.0);
            });
        });
    });

    // Las posiciones se calcularon en coordenadas de pantalla; las pasamos a
    // coordenadas del contenido para poder saltar a ellas en el próximo
    // fotograma.
    let top = salida.inner_rect.top();
    let offset = salida.state.clamped_offset().y;
    let mut posiciones = vec![None; busqueda.coincidencias.len()];
    for (i, y) in posiciones_totales {
        if let Some(slot) = posiciones.get_mut(i) {
            *slot = Some(offset + (y - top));
        }
    }
    busqueda.posiciones = posiciones;
    let visible = salida.inner_rect.height();
    let max_scroll = (salida.content_size.y - visible).max(0.0);
    let progreso = if max_scroll > 1.0 {
        (offset / max_scroll).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if let Some(i) = busqueda.pendiente
        && let Some(Some(y)) = busqueda.posiciones.get(i).copied()
    {
        busqueda.pendiente = None;
        busqueda.desplazamiento = Some((y - 14.0).max(0.0));
        ui.ctx().request_repaint();
    }

    let rect_panel = salida.inner_rect;
    if max_scroll > 1.0 {
        let pintor = ui.painter();
        let base = egui::Rect::from_min_size(
            egui::pos2(rect_panel.left(), rect_panel.bottom() - 3.0),
            Vec2::new(rect_panel.width(), 3.0),
        );
        pintor.rect_filled(base, 0.0, p.linea);
        let avance = egui::Rect::from_min_size(base.min, Vec2::new(base.width() * progreso, 3.0));
        pintor.rect_filled(avance, 0.0, p.enlace);
    }

    if offset > 120.0 && max_scroll > 300.0 {
        let lado = if ajustes.controles_grandes {
            52.0
        } else {
            42.0
        };
        let rect = egui::Rect::from_min_size(
            egui::pos2(
                rect_panel.right() - lado - 10.0,
                rect_panel.bottom() - lado - 16.0,
            ),
            Vec2::new(lado, lado),
        );
        let resp = ui.interact(
            rect,
            ui.scope_id().with("volver_arriba"),
            egui::Sense::click(),
        );
        let centro = rect.center();
        let pintor = ui.painter();
        pintor.circle_filled(centro, lado / 2.0, p.barra);
        pintor.circle_stroke(centro, lado / 2.0, Stroke::new(1.0, p.linea));
        // La flecha se dibuja con trazos: la fuente de egui no trae «↑» y
        // saldría como un recuadro vacío en el teléfono.
        let alto = lado * 0.42;
        let ancho = lado * 0.34;
        let grosor = (lado * 0.055).max(2.0);
        let asta = Stroke::new(grosor, p.texto);
        let punta = centro + Vec2::new(0.0, -alto / 2.0);
        pintor.line_segment([centro + Vec2::new(0.0, alto / 2.0), punta], asta);
        pintor.line_segment([punta, punta + Vec2::new(-ancho / 2.0, ancho / 2.0)], asta);
        pintor.line_segment([punta, punta + Vec2::new(ancho / 2.0, ancho / 2.0)], asta);
        if resp.clicked() {
            *scroll_arriba = true;
            ui.ctx().request_repaint();
        }
    }
    (enlace, progreso)
}

fn texto_de(runs: &[Run]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.texto);
    }
    s
}

fn bloque_ui(
    ui: &mut egui::Ui,
    idx: usize,
    b: &Bloque,
    ajustes: &Ajustes,
    p: &Paleta,
    ancho: f32,
    busqueda: &Busqueda,
) -> ResultadoBloque {
    let letra = ajustes.letra;
    let mut resultado = ResultadoBloque::default();
    match b {
        Bloque::Titulo { nivel, runs } => {
            let factor = match nivel {
                1 => 1.42,
                2 => 1.28,
                3 => 1.12,
                4 => 1.05,
                _ => 1.0,
            };
            let tam = (letra * factor).min(30.0);
            let resaltes = resaltes_de(busqueda, idx, Parte::Bloque);
            let (job, rangos) = componer(
                runs, tam, p, ajustes, "", p.texto, false, false, ancho, &resaltes,
            );
            let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
            resultado.enlace = enlace;
            resultado.posiciones = pos;
        }
        Bloque::Parrafo(runs) => {
            let resaltes = resaltes_de(busqueda, idx, Parte::Bloque);
            let (job, rangos) = componer(
                runs, letra, p, ajustes, "", p.texto, false, false, ancho, &resaltes,
            );
            let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
            resultado.enlace = enlace;
            resultado.posiciones = pos;
        }
        Bloque::Cita(runs) => {
            let resaltes = resaltes_de(busqueda, idx, Parte::Bloque);
            let (job, rangos) = componer(
                runs, letra, p, ajustes, "› ", p.tenue, true, false, ancho, &resaltes,
            );
            let (enlace, pos) = pintar_galley(ui, job, rangos, p, 2, &resaltes);
            resultado.enlace = enlace;
            resultado.posiciones = pos;
        }
        Bloque::Definicion {
            termino,
            definicion,
        } => {
            let tam = (letra * 1.05).min(30.0);
            let resaltes = resaltes_de(busqueda, idx, Parte::Termino);
            let (job, rangos) = componer(
                termino, tam, p, ajustes, "", p.texto, false, false, ancho, &resaltes,
            );
            let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
            if let Some(l) = enlace {
                resultado.enlace = Some(l);
            }
            resultado.posiciones.extend(pos);
            let sangria = letra * 1.1;
            let resaltes = resaltes_de(busqueda, idx, Parte::Definicion);
            let (job, rangos) = componer(
                definicion,
                letra,
                p,
                ajustes,
                "",
                p.texto,
                false,
                false,
                (ancho - sangria).max(80.0),
                &resaltes,
            );
            ui.horizontal_top(|ui| {
                ui.add_space(sangria);
                let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
                if let Some(l) = enlace {
                    resultado.enlace = Some(l);
                }
                resultado.posiciones.extend(pos);
            });
        }
        Bloque::Lista { ordenada, items } => {
            for (ii, item) in items.iter().enumerate() {
                let prefijo = if *ordenada {
                    format!("{}. ", ii + 1)
                } else {
                    "• ".to_string()
                };
                let resaltes = resaltes_de(busqueda, idx, Parte::Item(ii));
                let (job, rangos) = componer(
                    item, letra, p, ajustes, &prefijo, p.texto, false, false, ancho, &resaltes,
                );
                let (enlace, pos) =
                    pintar_galley(ui, job, rangos, p, prefijo.chars().count(), &resaltes);
                if let Some(l) = enlace {
                    resultado.enlace = Some(l);
                }
                resultado.posiciones.extend(pos);
                ui.add_space(letra * 0.25);
            }
        }
        Bloque::Tabla { filas } => {
            for (fi, fila) in filas.iter().enumerate() {
                let mut enlace_fila = None;
                let columnas = fila.len().max(1) as f32;
                let ancho_celda =
                    (((ancho - 8.0 * (columnas - 1.0)) / columnas).max(60.0)).min(ancho);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
                    for (ci, celda) in fila.iter().enumerate() {
                        if ci > 0 {
                            ui.label(RichText::new("·").size(letra * 0.9).color(p.tenue));
                        }
                        let resaltes = resaltes_de(
                            busqueda,
                            idx,
                            Parte::Celda {
                                fila: fi,
                                celda: ci,
                            },
                        );
                        let (job, rangos) = componer(
                            celda,
                            letra,
                            p,
                            ajustes,
                            "",
                            p.texto,
                            false,
                            false,
                            ancho_celda,
                            &resaltes,
                        );
                        let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
                        if let Some(l) = enlace {
                            enlace_fila = Some(l);
                        }
                        resultado.posiciones.extend(pos);
                    }
                });
                if let Some(l) = enlace_fila {
                    resultado.enlace = Some(l);
                }
                if fi == 0 && filas.len() > 1 {
                    ui.add_space(2.0);
                    ui.separator();
                }
                ui.add_space(letra * 0.18);
            }
        }
        Bloque::Pre(texto) => {
            let resaltes = resaltes_de(busqueda, idx, Parte::Bloque);
            let (job, rangos) = componer_texto(
                texto,
                letra * 0.9,
                p,
                ajustes,
                p.tenue,
                true,
                ancho,
                &resaltes,
            );
            let (enlace, pos) = pintar_galley(ui, job, rangos, p, 0, &resaltes);
            resultado.enlace = enlace;
            resultado.posiciones = pos;
        }
        Bloque::Separador => {
            ui.add_space(4.0);
            ui.separator();
        }
    }
    resultado
}

/// Formato base de un trozo de texto con las preferencias de lectura.
fn formato_base(
    tam: f32,
    ajustes: &Ajustes,
    color: Color32,
    cursiva: bool,
    mono_forzado: bool,
) -> egui::TextFormat {
    let mono = mono_forzado || ajustes.mono;
    egui::TextFormat {
        font_id: if mono {
            FontId::monospace(tam * 0.94)
        } else {
            FontId::proportional(tam)
        },
        color,
        italics: cursiva,
        extra_letter_spacing: if ajustes.espaciado { tam * 0.045 } else { 0.0 },
        line_height: ajustes.interlineado.altura(tam),
        ..Default::default()
    }
}

fn formato_resaltado(base: &egui::TextFormat, actual: bool, p: &Paleta) -> egui::TextFormat {
    let mut f = base.clone();
    if actual {
        f.background = p.enlace;
        f.color = p.fondo;
        if f.underline != Stroke::NONE {
            f.underline = Stroke::new(f.underline.width, p.fondo);
        }
    } else {
        f.background =
            Color32::from_rgba_unmultiplied(p.enlace.r(), p.enlace.g(), p.enlace.b(), 58);
    }
    f
}

fn byte_de_char(s: &str, i: usize) -> usize {
    s.char_indices().nth(i).map(|(b, _)| b).unwrap_or(s.len())
}

fn slice_chars(s: &str, ini: usize, fin: usize) -> &str {
    &s[byte_de_char(s, ini)..byte_de_char(s, fin)]
}

/// Añade un texto a un `LayoutJob` partiéndolo si hace falta para pintar las
/// coincidencias de la búsqueda en la página.
#[allow(clippy::too_many_arguments)]
fn append_con_resaltes(
    job: &mut egui::text::LayoutJob,
    texto: &str,
    pos: &mut usize,
    formato: &egui::TextFormat,
    es_enlace: bool,
    enlace: Option<&str>,
    rangos: &mut Vec<(Range<usize>, String)>,
    resaltes: &[(usize, Range<usize>, bool)],
    p: &Paleta,
) {
    let n = texto.chars().count();
    if n == 0 {
        return;
    }
    let inicio = *pos;
    let mut local = 0usize;
    for (_, r, actual) in resaltes {
        if r.end <= inicio || r.start >= inicio + n {
            continue;
        }
        let ini = r.start.max(inicio) - inicio;
        let fin = r.end.min(inicio + n) - inicio;
        if ini >= fin {
            continue;
        }
        if ini > local {
            job.append(slice_chars(texto, local, ini), 0.0, formato.clone());
        }
        job.append(
            slice_chars(texto, ini, fin),
            0.0,
            formato_resaltado(formato, *actual, p),
        );
        local = fin;
    }
    if local < n {
        job.append(slice_chars(texto, local, n), 0.0, formato.clone());
    }
    if es_enlace && let Some(enlace) = enlace {
        rangos.push((inicio..inicio + n, enlace.to_string()));
    }
    *pos += n;
}

/// Construye el texto de un bloque con enlaces coloreados y devuelve los
/// rangos de caracteres que corresponden a cada enlace.
#[allow(clippy::too_many_arguments)]
fn componer(
    runs: &[Run],
    tam: f32,
    p: &Paleta,
    ajustes: &Ajustes,
    prefijo: &str,
    color: Color32,
    cursiva: bool,
    mono_forzado: bool,
    ancho: f32,
    resaltes: &[(usize, Range<usize>, bool)],
) -> (egui::text::LayoutJob, Vec<(Range<usize>, String)>) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ancho;
    let mut rangos = Vec::new();
    // El prefijo («› », «1. ») también ocupa caracteres en el galley: los
    // rangos de los enlaces se guardan en índices del texto completo.
    let mut pos = prefijo.chars().count();

    if !prefijo.is_empty() {
        let formato_prefijo = formato_base(
            tam,
            ajustes,
            if color == p.texto { p.tenue } else { color },
            cursiva,
            mono_forzado,
        );
        job.append(prefijo, 0.0, formato_prefijo);
    }

    for r in runs {
        let n = r.texto.chars().count();
        if n == 0 {
            continue;
        }
        let es_enlace = r.enlace.is_some();
        let mut formato = formato_base(
            tam,
            ajustes,
            if es_enlace { p.enlace } else { color },
            r.cursiva || cursiva,
            mono_forzado,
        );
        if es_enlace {
            formato.underline =
                Stroke::new(if ajustes.enlaces_fuertes { 2.0 } else { 1.0 }, p.enlace);
        }
        append_con_resaltes(
            &mut job,
            &r.texto,
            &mut pos,
            &formato,
            es_enlace,
            r.enlace.as_deref(),
            &mut rangos,
            resaltes,
            p,
        );
    }
    (job, rangos)
}

/// Variante de `componer` para un bloque de texto suelto (código o `.txt`).
#[allow(clippy::too_many_arguments)]
fn componer_texto(
    texto: &str,
    tam: f32,
    p: &Paleta,
    ajustes: &Ajustes,
    color: Color32,
    mono_forzado: bool,
    ancho: f32,
    resaltes: &[(usize, Range<usize>, bool)],
) -> (egui::text::LayoutJob, Vec<(Range<usize>, String)>) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ancho;
    let mut rangos = Vec::new();
    let mut pos = 0usize;
    let formato = formato_base(tam, ajustes, color, false, mono_forzado);
    append_con_resaltes(
        &mut job,
        texto,
        &mut pos,
        &formato,
        false,
        None,
        &mut rangos,
        resaltes,
        p,
    );
    (job, rangos)
}

/// Pinta un `LayoutJob`, devuelve la URL si se pulsó un enlace y la posición
/// en pantalla de cada resalte de búsqueda (con su índice global).
#[allow(clippy::too_many_arguments)]
fn pintar_galley(
    ui: &mut egui::Ui,
    job: egui::text::LayoutJob,
    rangos: Vec<(Range<usize>, String)>,
    p: &Paleta,
    desfase: usize,
    resaltes: &[(usize, Range<usize>, bool)],
) -> (Option<String>, Vec<(usize, f32)>) {
    if job.text.trim().is_empty() {
        return (None, Vec::new());
    }
    let galley = ui.painter().layout_job(job);
    let tam = galley.size();
    if tam.x <= 0.0 || tam.y <= 0.0 {
        return (None, Vec::new());
    }
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let mut posiciones = Vec::with_capacity(resaltes.len());
    for (i, r, _) in resaltes {
        let cursor = egui::text::CCursor::new(desfase + r.start);
        let rc = galley.pos_from_cursor(cursor);
        posiciones.push((*i, rect.min.y + rc.top()));
    }
    let mut enlace = None;
    if !rangos.is_empty() {
        let pos = if resp.clicked() {
            resp.interact_pointer_pos()
        } else {
            resp.hover_pos()
        };
        if let Some(pos) = pos {
            let idx: usize = usize::from(galley.cursor_from_pos(pos - rect.min).index);
            if let Some((_, url)) = rangos.iter().find(|(r, _)| r.contains(&idx)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    enlace = Some(url.clone());
                }
            }
        }
    }
    if ui.is_rect_visible(rect) {
        ui.painter().galley(rect.min, galley, p.texto);
    }
    (enlace, posiciones)
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

/// Formatea bytes en español: «824 B», «12,3 KB», «1,45 MB».
pub fn fmt_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0).replace('.', ",")
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0)).replace('.', ",")
    }
}

/// Pide a Android que mantenga la pantalla encendida mientras se lee (o lo
/// desactiva). En escritorio no hace nada.
fn sincronizar_pantalla(activa: bool) {
    #[cfg(target_os = "android")]
    {
        if let Err(e) = crate::android::mantener_pantalla_encendida(activa) {
            eprintln!("[quedado] pantalla encendida: {e:#}");
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = activa;
    }
}

fn abrir_externo(url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        crate::android::abrir_enlace(url).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn compartir_texto(texto: &str, _ctx: &egui::Context) {
    #[cfg(target_os = "android")]
    {
        let _ = crate::android::compartir(texto);
    }
    #[cfg(not(target_os = "android"))]
    {
        _ctx.copy_text(texto.to_string());
    }
}

fn copiar_texto(texto: &str, _ctx: &egui::Context) {
    #[cfg(target_os = "android")]
    {
        if crate::android::copiar(texto).is_err() {
            _ctx.copy_text(texto.to_string());
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        _ctx.copy_text(texto.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_entre_url_y_busqueda() {
        assert_eq!(
            destino_de("https://es.wikipedia.org/wiki/Rust"),
            Some(Destino::Url("https://es.wikipedia.org/wiki/Rust".into()))
        );
        assert_eq!(
            destino_de("wikipedia.org"),
            Some(Destino::Url("https://wikipedia.org".into()))
        );
        assert_eq!(
            destino_de("noticias venezuela"),
            Some(Destino::Buscar {
                motor: Motor::DuckDuckGo,
                consulta: "noticias venezuela".into()
            })
        );
        assert_eq!(
            destino_de("rust"),
            Some(Destino::Buscar {
                motor: Motor::DuckDuckGo,
                consulta: "rust".into()
            })
        );
        assert_eq!(destino_de("   "), None);
        assert_eq!(destino_de("javascript:alert(1)"), None);
    }

    #[test]
    fn entiende_texto_compartido() {
        assert_eq!(
            interpretar_compartido("Mira esto: https://ejemplo.com/nota?x=1. Está bueno"),
            Some("https://ejemplo.com/nota?x=1".into())
        );
        assert_eq!(
            interpretar_compartido("  https://ejemplo.com  "),
            Some("https://ejemplo.com".into())
        );
        assert_eq!(
            interpretar_compartido("receta de arepas"),
            Some("receta de arepas".into())
        );
        assert_eq!(interpretar_compartido("   "), None);
    }

    #[test]
    fn formatea_bytes() {
        assert_eq!(fmt_bytes(824), "824 B");
        assert_eq!(fmt_bytes(12_595), "12,3 KB");
        assert_eq!(fmt_bytes(1_520_000), "1,45 MB");
    }

    fn luminancia(c: Color32) -> f32 {
        fn lineal(v: u8) -> f32 {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lineal(c.r()) + 0.7152 * lineal(c.g()) + 0.0722 * lineal(c.b())
    }

    fn contraste(a: Color32, b: Color32) -> f32 {
        let la = luminancia(a);
        let lb = luminancia(b);
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn mezclar(fg: Color32, bg: Color32, alpha: f32) -> Color32 {
        let f = |x: u8, y: u8| (x as f32 * alpha + y as f32 * (1.0 - alpha)).round() as u8;
        Color32::from_rgb(f(fg.r(), bg.r()), f(fg.g(), bg.g()), f(fg.b(), bg.b()))
    }

    #[test]
    fn todos_los_temas_cumplen_contraste_aa() {
        for t in Tema::TODOS {
            let p = t.paleta();
            for (nombre, fg) in [("texto", p.texto), ("tenue", p.tenue), ("enlace", p.enlace)] {
                for (fondo_nombre, bg) in
                    [("fondo", p.fondo), ("barra", p.barra), ("campo", p.campo)]
                {
                    let r = contraste(fg, bg);
                    assert!(
                        r >= 4.5,
                        "{}: {nombre} sobre {fondo_nombre} da {r:.2} (< 4,5)",
                        t.nombre()
                    );
                }
            }
            // La coincidencia actual usa el color de enlace de fondo con el
            // texto del fondo encima; comprobamos también ese par.
            let r = contraste(p.fondo, p.enlace);
            assert!(r >= 4.5, "{}: resalte actual da {r:.2}", t.nombre());
        }
    }

    #[test]
    fn contraste_extra_en_resaltes_y_seleccion() {
        let alpha_resalte = 58.0 / 255.0;
        for t in Tema::TODOS {
            let p = t.paleta();
            let fondo_resalte = mezclar(p.enlace, p.fondo, alpha_resalte);
            let rt = contraste(p.texto, fondo_resalte);
            let rtenue = contraste(p.tenue, fondo_resalte);
            assert!(
                rt >= 4.5 && rtenue >= 4.5,
                "{}: texto sobre resalte da {rt:.2} / {rtenue:.2}",
                t.nombre()
            );
            for (nombre, bg) in [("fondo", p.fondo), ("barra", p.barra), ("campo", p.campo)] {
                let sel = mezclar(p.enlace, bg, 0.35);
                let r = contraste(p.texto, sel);
                assert!(
                    r >= 4.5,
                    "{}: texto seleccionado sobre {nombre} da {r:.2}",
                    t.nombre()
                );
            }
        }
    }

    #[test]
    fn migra_el_tema_oscuro_antiguo() {
        let oscuro = Ajustes::desde_json(r#"{"letra": 20.0, "oscuro": true}"#);
        assert_eq!(oscuro.tema, Tema::Menta);
        assert_eq!(oscuro.letra, 20.0);
        let claro = Ajustes::desde_json(r#"{"letra": 15.0, "oscuro": false, "motor": "Bing"}"#);
        assert_eq!(claro.tema, Tema::Papel);
        assert_eq!(claro.motor, Motor::Bing);
        // Si ya hay tema guardado, manda el tema.
        let nuevo = Ajustes::desde_json(r#"{"tema": "sepia", "oscuro": true}"#);
        assert_eq!(nuevo.tema, Tema::Sepia);
        // Tamaños fuera de rango se recortan y el JSON roto cae a los valores por defecto.
        assert_eq!(Ajustes::desde_json(r#"{"letra": 99}"#).letra, 32.0);
        assert_eq!(Ajustes::desde_json(r#"{"letra": 2}"#).letra, 13.0);
        assert_eq!(Ajustes::desde_json("no es json").tema, Tema::Menta);
    }

    #[test]
    fn restablecer_apariencia_conserva_lo_demas() {
        let mut a = Ajustes {
            letra: 30.0,
            tema: Tema::AzulNoche,
            motor: Motor::Bing,
            ancho: Ancho::Amplio,
            interlineado: Interlineado::Amplio,
            espaciado: true,
            mono: true,
            enlaces_fuertes: true,
            controles_grandes: true,
            pantalla_encendida: true,
        };
        a.restablecer_apariencia();
        assert_eq!(a.tema, Tema::Menta);
        assert_eq!(a.letra, 17.0);
        assert_eq!(a.ancho, Ancho::Medio);
        assert_eq!(a.interlineado, Interlineado::Normal);
        assert!(!a.espaciado && !a.mono && !a.enlaces_fuertes && !a.controles_grandes);
        assert_eq!(a.motor, Motor::Bing);
        assert!(a.pantalla_encendida);
    }

    #[test]
    fn anchos_de_columna_respetan_topes() {
        assert!(Ancho::Estrecho.columna(360.0) < Ancho::Medio.columna(360.0));
        assert!(Ancho::Medio.columna(360.0) < Ancho::Amplio.columna(360.0));
        assert_eq!(Ancho::Estrecho.columna(2000.0), 560.0);
        assert_eq!(Ancho::Medio.columna(2000.0), 760.0);
        assert_eq!(Ancho::Amplio.columna(2000.0), 980.0);
    }

    #[test]
    fn coincidencias_sin_distinguir_mayusculas() {
        let (r, truncada) = coincidencias_texto("Hola hola HOLA", "hola", 10);
        assert_eq!(r, vec![0..4, 5..9, 10..14]);
        assert!(!truncada);
        let (r, truncada) = coincidencias_texto("Hola hola HOLA", "hola", 2);
        assert_eq!(r, vec![0..4, 5..9]);
        assert!(truncada);
        let (r, _) = coincidencias_texto("Canción y CANCIÓN", "canción", 10);
        assert_eq!(r.len(), 2);
        let (r, _) = coincidencias_texto("aaaa", "aa", 10);
        assert_eq!(r, vec![0..2, 2..4]);
        assert!(coincidencias_texto("hola", "   ", 10).0.is_empty());
    }

    #[test]
    fn busca_en_tablas_y_definiciones() {
        let html = r#"<body><p>Un párrafo lo bastante largo como para que el artículo no se considere vacío ni dependiente de JavaScript, con varias palabras normales y corrientes y la palabra faro dentro.</p>
        <table><tr><th>Señal</th><th>Uso</th></tr><tr><td>Faro</td><td>Guía barcos</td></tr></table>
        <dl><dt>Brújula</dt><dd>Sirve para orientarse; el faro no la sustituye.</dd></dl></body>"#;
        let a = crate::html::extraer(html, "https://ejemplo.com/");
        let (c, truncada) = buscar_en_articulo(&a, "faro");
        assert!(!truncada);
        assert_eq!(c.len(), 3);
        assert!(c.iter().any(|m| matches!(m.parte, Parte::Celda { .. })));
        assert!(c.iter().any(|m| matches!(m.parte, Parte::Definicion)));
        let (c, _) = buscar_en_articulo(&a, "brújula");
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].parte, Parte::Termino);
    }

    #[test]
    fn busca_salta_el_titulo_repetido_de_la_pagina() {
        let html = r#"<html><head><title>Faro - Enciclopedia</title></head><body>
        <h1>Faro</h1>
        <p>Un párrafo lo bastante largo como para que el artículo no se considere vacío ni dependiente de JavaScript, con varias palabras normales y corrientes y un faro al final.</p>
        </body></html>"#;
        let a = crate::html::extraer(html, "https://ejemplo.com/faro");
        let (c, _) = buscar_en_articulo(&a, "faro");
        assert_eq!(c.len(), 1);
        assert!(matches!(c[0].parte, Parte::Bloque));
        assert!(matches!(a.bloques[0], Bloque::Titulo { .. }));
        assert!(bloque_omitido(&a, 0, &a.bloques[0]));
    }

    #[test]
    fn pinta_tablas_definiciones_y_busqueda_sin_panico() {
        let html = r#"<html><head><title>Faro</title></head><body>
        <h1>Faro</h1>
        <p>Un párrafo lo bastante largo como para que el artículo no se considere vacío ni dependiente de JavaScript, con la palabra faro y un <a href="/guia">enlace a la guía</a>.</p>
        <table><tr><th>Señal</th><th>Uso</th></tr><tr><td>Faro</td><td><a href="/barcos">Guía barcos</a></td></tr></table>
        <dl><dt>Faro</dt><dd>Torre con luz para orientar a los barcos.</dd></dl>
        <ul><li>Un faro <a href="/lista">en una lista</a></li></ul>
        <blockquote>Una cita con faro y <a href="/cita">enlace</a>.</blockquote>
        </body></html>"#;
        let articulo = crate::html::extraer(html, "https://ejemplo.com/faro");
        let ajustes = Ajustes {
            letra: 19.0,
            ..Default::default()
        };
        let p = ajustes.tema.paleta();
        let mut b = Busqueda {
            abierta: true,
            consulta: "faro".into(),
            ..Default::default()
        };
        let (coincidencias, _) = buscar_en_articulo(&articulo, "faro");
        assert_eq!(coincidencias.len(), 5);
        b.coincidencias = coincidencias;
        b.posiciones = vec![None; b.coincidencias.len()];
        b.pendiente = Some(0);
        let mut subir = false;
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    Vec2::new(360.0, 800.0),
                )),
                ..Default::default()
            };
            let mut salida = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let (enlace, progreso) =
                        lector_ui(ui, &articulo, &ajustes, &p, &mut subir, &mut b);
                    assert!(enlace.is_none());
                    assert!((0.0..=1.0).contains(&progreso));
                });
            });
            salida.textures_delta.clear();
        }
        assert!(b.posiciones.iter().all(|p| p.is_some()));
        assert!(b.pendiente.is_none());
        // Prueba también los ajustes de lectura extremos (mono, amplio, grande).
        let ajustes = Ajustes {
            letra: 32.0,
            ancho: Ancho::Amplio,
            interlineado: Interlineado::Amplio,
            espaciado: true,
            mono: true,
            enlaces_fuertes: true,
            controles_grandes: true,
            ..Default::default()
        };
        let p = ajustes.tema.paleta();
        let mut salida = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    Vec2::new(360.0, 740.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = lector_ui(ui, &articulo, &ajustes, &p, &mut subir, &mut b);
                });
            },
        );
        salida.textures_delta.clear();
    }
}
