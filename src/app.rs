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

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Ajustes {
    letra: f32,
    oscuro: bool,
    motor: Motor,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            letra: 17.0,
            oscuro: true,
            motor: Motor::default(),
        }
    }
}

impl Ajustes {
    fn cargar() -> Self {
        let ruta = paths::data_root().join("ajustes.json");
        std::fs::read_to_string(ruta)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .map(|a: Ajustes| Ajustes {
                letra: a.letra.clamp(13.0, 28.0),
                ..a
            })
            .unwrap_or_default()
    }

    fn guardar(&self) {
        let dir = paths::data_root();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("ajustes.json"), s);
        }
    }
}

// ---------------------------------------------------------------------------
// Paleta
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Paleta {
    fondo: Color32,
    barra: Color32,
    texto: Color32,
    tenue: Color32,
    enlace: Color32,
    linea: Color32,
}

fn paleta(oscuro: bool) -> Paleta {
    if oscuro {
        Paleta {
            fondo: Color32::from_rgb(15, 18, 17),
            barra: Color32::from_rgb(22, 28, 26),
            texto: Color32::from_rgb(230, 232, 228),
            tenue: Color32::from_rgb(140, 154, 147),
            enlace: Color32::from_rgb(110, 231, 168),
            linea: Color32::from_rgb(36, 49, 44),
        }
    } else {
        Paleta {
            fondo: Color32::from_rgb(251, 251, 247),
            barra: Color32::from_rgb(240, 242, 236),
            texto: Color32::from_rgb(23, 32, 28),
            tenue: Color32::from_rgb(91, 107, 98),
            enlace: Color32::from_rgb(15, 123, 74),
            linea: Color32::from_rgb(221, 228, 222),
        }
    }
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
    IrInicio,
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
        paleta(self.ajustes.oscuro)
    }

    fn aplicar_tema(&mut self, ctx: &egui::Context) {
        let p = self.paleta();
        let mut v = if self.ajustes.oscuro {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = p.fondo;
        v.window_fill = p.barra;
        v.window_stroke = Stroke::new(1.0, p.linea);
        v.window_corner_radius = egui::CornerRadius::same(10);
        v.extreme_bg_color = if self.ajustes.oscuro {
            Color32::from_rgb(8, 11, 10)
        } else {
            Color32::WHITE
        };
        v.override_text_color = Some(p.texto);
        v.selection.bg_fill = p.enlace.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.enlace);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.linea);
        v.widgets.inactive.fg_stroke.color = p.texto;
        v.widgets.hovered.fg_stroke.color = p.enlace;
        v.widgets.active.fg_stroke.color = p.enlace;
        ctx.set_visuals(v);
        self.tema_aplicado = true;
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
                    }
                    Pagina::Error(mensaje) => {
                        self.estado = Estado::Error {
                            url: carga.url,
                            mensaje,
                        };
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
    }
}

impl QuedadoApp {
    fn barra_superior(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.paleta();
        let marco = egui::Frame::NONE
            .fill(p.barra)
            .inner_margin(egui::Margin::symmetric(6, 6));
        let mut ir_a: Option<String> = None;
        let mut accion: Option<Accion> = None;

        egui::Panel::top("arriba").frame(marco).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                if boton(ui, "◀", self.puede_atras(), &p).clicked() {
                    self.atras();
                }
                if boton(ui, "▶", self.puede_adelante(), &p).clicked() {
                    self.adelante();
                }
                if boton(ui, "⟳", !self.campo.trim().is_empty(), &p).clicked() {
                    accion = Some(Accion::Reintentar);
                }
                let ancho_campo = (ui.available_width() - 78.0).max(80.0);
                let campo = egui::TextEdit::singleline(&mut self.campo)
                    .hint_text("Dirección o búsqueda")
                    .desired_width(ancho_campo)
                    .margin(Vec2::new(8.0, 7.0));
                let resp = ui.add(campo);
                // Al entrar en el campo seleccionamos todo: así se escribe
                // una dirección nueva encima de la anterior sin borrar a mano.
                if resp.gained_focus()
                    && !self.campo.is_empty()
                    && let Some(mut estado) =
                        egui::widgets::text_edit::TextEditState::load(ui.ctx(), resp.id)
                {
                    let fin = self.campo.chars().count();
                    estado
                        .cursor
                        .set_char_range(Some(egui::text_selection::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(fin),
                        )));
                    estado.store(ui.ctx(), resp.id);
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    ir_a = Some(self.campo.clone());
                }
                if ui
                    .add_enabled(
                        !self.campo.trim().is_empty(),
                        egui::Button::new(RichText::new("Ir").size(14.0))
                            .min_size(Vec2::new(38.0, 34.0)),
                    )
                    .clicked()
                {
                    ir_a = Some(self.campo.clone());
                    ui.ctx().memory_mut(|m| m.surrender_focus(resp.id));
                }
                let menu_texto = if self.menu { "×" } else { "☰" };
                if ui
                    .add(
                        egui::Button::new(RichText::new(menu_texto).size(18.0))
                            .frame(false)
                            .min_size(Vec2::new(34.0, 34.0)),
                    )
                    .clicked()
                {
                    self.menu = !self.menu;
                }
            });
        });

        if let Some(entrada) = ir_a {
            self.navegar(&entrada, true, &ctx);
        }
        self.ejecutar_accion(accion, &ctx);
    }

    fn barra_inferior(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = self.paleta();
        let marco = egui::Frame::NONE
            .fill(p.barra)
            .inner_margin(egui::Margin::symmetric(10, 6));
        let mut accion: Option<Accion> = None;
        let url = self.url_actual();
        let info = self.texto_pie();

        egui::Panel::bottom("abajo").frame(marco).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some((aviso, _)) = &self.aviso {
                    ui.label(RichText::new(aviso).size(12.5).color(p.enlace));
                } else {
                    ui.label(RichText::new(info).size(12.0).color(p.tenue));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if let Some(u) = &url {
                        if !u.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Abrir fuera").size(12.5).color(p.enlace),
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
                                    RichText::new("Compartir").size(12.5).color(p.enlace),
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
                format!("{}  ·  sesión {sesion}", fmt_bytes(self.pagina_bytes))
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
                    if let Some(link) = lector_ui(
                        ui,
                        articulo,
                        self.ajustes.letra,
                        &p,
                        &mut self.scroll_arriba,
                    ) {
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
        let mut cambio_letra = false;
        let mut accion: Option<Accion> = None;
        let url = self.url_actual();
        let texto_pagina = match &self.estado {
            Estado::Leyendo(a) => Some(a.texto_plano()),
            _ => None,
        };

        egui::Window::new("Menú")
            .open(&mut abierto)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(280.0);
                ui.label(RichText::new("Tamaño de letra").size(13.0).color(p.tenue));
                ui.horizontal(|ui| {
                    if ui.button("A−").clicked() {
                        self.ajustes.letra = (self.ajustes.letra - 1.0).clamp(13.0, 28.0);
                        cambio_letra = true;
                    }
                    ui.label(
                        RichText::new(format!("{:.0} pt", self.ajustes.letra))
                            .size(15.0)
                            .color(p.texto),
                    );
                    if ui.button("A+").clicked() {
                        self.ajustes.letra = (self.ajustes.letra + 1.0).clamp(13.0, 28.0);
                        cambio_letra = true;
                    }
                });
                ui.add_space(6.0);
                if ui
                    .checkbox(&mut self.ajustes.oscuro, "Tema oscuro")
                    .changed()
                {
                    cambio_tema = true;
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Buscador").size(13.0).color(p.tenue));
                for m in Motor::TODOS {
                    if ui
                        .radio_value(&mut self.ajustes.motor, m, m.nombre())
                        .changed()
                    {
                        cambio_letra = true;
                    }
                    ui.label(RichText::new(m.nota()).size(11.5).color(p.tenue));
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

        self.menu = abierto;
        if cambio_tema {
            self.aplicar_tema(ctx);
        }
        if cambio_tema || cambio_letra {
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
            Accion::IrInicio => {
                self.rx = None;
                self.menu = false;
                self.campo.clear();
                self.estado = Estado::Inicio;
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
fn boton(ui: &mut egui::Ui, texto: &str, activo: bool, p: &Paleta) -> egui::Response {
    let color = if activo {
        p.texto
    } else {
        p.tenue.gamma_multiply(0.5)
    };
    ui.add_enabled(
        activo,
        egui::Button::new(RichText::new(texto).size(16.0).color(color))
            .frame(false)
            .min_size(Vec2::new(32.0, 34.0)),
    )
}

// ---------------------------------------------------------------------------
// Lector: pintar bloques y detectar clics en enlaces
// ---------------------------------------------------------------------------

fn lector_ui(
    ui: &mut egui::Ui,
    a: &Articulo,
    letra: f32,
    p: &Paleta,
    scroll_arriba: &mut bool,
) -> Option<String> {
    let mut enlace = None;
    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if *scroll_arriba {
        scroll = scroll.scroll_offset(Vec2::ZERO);
        *scroll_arriba = false;
    }
    scroll.show(ui, |ui| {
        let disponible = ui.available_width();
        let ancho = disponible.min(760.0);
        let margen = ((disponible - ancho) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            if margen > 1.0 {
                ui.add_space(margen);
            }
            ui.vertical(|ui| {
                ui.set_max_width(ancho);

                let titulo = a.titulo.trim();
                if !titulo.is_empty() {
                    ui.label(
                        RichText::new(titulo)
                            .size((letra * 1.5).min(34.0))
                            .color(p.texto),
                    );
                    ui.add_space(3.0);
                }
                if let Ok(u) = url::Url::parse(&a.url)
                    && let Some(host) = u.host_str()
                {
                    ui.label(RichText::new(host).size(letra * 0.72).color(p.tenue));
                }
                ui.add_space(10.0);

                for (i, b) in a.bloques.iter().enumerate() {
                    // No repetimos el título de la página al principio.
                    if i == 0
                        && let Bloque::Titulo { runs, .. } = b
                        && {
                            let h = texto_de(runs);
                            let h = h.trim().to_lowercase();
                            let t = titulo.to_lowercase();
                            !h.is_empty() && (t == h || t.starts_with(&format!("{h} ")) || t.starts_with(&format!("{h} -")) || t.starts_with(&format!("{h} |")))
                        }
                    {
                        continue;
                    }
                    if let Some(link) = bloque_ui(ui, b, letra, p, ancho) {
                        enlace = Some(link);
                    }
                    ui.add_space(match b {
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
    enlace
}

fn texto_de(runs: &[Run]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.texto);
    }
    s
}

fn bloque_ui(ui: &mut egui::Ui, b: &Bloque, letra: f32, p: &Paleta, ancho: f32) -> Option<String> {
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
            let (job, rangos) = componer(runs, tam, p, "", p.texto, false, false, ancho);
            pintar_galley(ui, job, rangos, p)
        }
        Bloque::Parrafo(runs) => {
            let (job, rangos) = componer(runs, letra, p, "", p.texto, false, false, ancho);
            pintar_galley(ui, job, rangos, p)
        }
        Bloque::Cita(runs) => {
            let (job, rangos) = componer(runs, letra, p, "› ", p.tenue, true, false, ancho);
            pintar_galley(ui, job, rangos, p)
        }
        Bloque::Lista { ordenada, items } => {
            let mut enlace = None;
            for (i, item) in items.iter().enumerate() {
                let prefijo = if *ordenada {
                    format!("{}. ", i + 1)
                } else {
                    "• ".to_string()
                };
                let (job, rangos) =
                    componer(item, letra, p, &prefijo, p.texto, false, false, ancho);
                if let Some(l) = pintar_galley(ui, job, rangos, p) {
                    enlace = Some(l);
                }
                ui.add_space(letra * 0.25);
            }
            enlace
        }
        Bloque::Pre(texto) => {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = ancho;
            job.append(
                texto,
                0.0,
                egui::TextFormat {
                    font_id: FontId::monospace(letra * 0.86),
                    color: p.tenue,
                    ..Default::default()
                },
            );
            pintar_galley(ui, job, Vec::new(), p)
        }
        Bloque::Separador => {
            ui.add_space(4.0);
            ui.separator();
            None
        }
    }
}

/// Construye el texto de un bloque con enlaces coloreados y devuelve los
/// rangos de caracteres que corresponden a cada enlace.
#[allow(clippy::too_many_arguments)]
fn componer(
    runs: &[Run],
    tam: f32,
    p: &Paleta,
    prefijo: &str,
    color: Color32,
    cursiva: bool,
    mono: bool,
    ancho: f32,
) -> (egui::text::LayoutJob, Vec<(Range<usize>, String)>) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ancho;
    let mut rangos = Vec::new();
    let mut pos = 0usize;

    if !prefijo.is_empty() {
        job.append(
            prefijo,
            0.0,
            egui::TextFormat {
                font_id: if mono {
                    FontId::monospace(tam * 0.86)
                } else {
                    FontId::proportional(tam)
                },
                color: if color == p.texto { p.tenue } else { color },
                ..Default::default()
            },
        );
        pos += prefijo.chars().count();
    }

    for r in runs {
        let n = r.texto.chars().count();
        if n == 0 {
            continue;
        }
        let es_enlace = r.enlace.is_some();
        let formato = egui::TextFormat {
            font_id: if mono {
                FontId::monospace(tam * 0.86)
            } else {
                FontId::proportional(tam)
            },
            color: if es_enlace { p.enlace } else { color },
            italics: r.cursiva || cursiva,
            underline: if es_enlace {
                Stroke::new(1.0, p.enlace)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        job.append(&r.texto, 0.0, formato);
        if let Some(enlace) = &r.enlace {
            rangos.push((pos..pos + n, enlace.clone()));
        }
        pos += n;
    }
    (job, rangos)
}

/// Pinta un `LayoutJob` y devuelve la URL si se pulsó un enlace.
fn pintar_galley(
    ui: &mut egui::Ui,
    job: egui::text::LayoutJob,
    rangos: Vec<(Range<usize>, String)>,
    p: &Paleta,
) -> Option<String> {
    if job.text.trim().is_empty() {
        return None;
    }
    let galley = ui.painter().layout_job(job);
    let tam = galley.size();
    if tam.x <= 0.0 || tam.y <= 0.0 {
        return None;
    }
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter().galley(rect.min, galley.clone(), p.texto);
    }
    if rangos.is_empty() {
        return None;
    }
    let pos = if resp.clicked() {
        resp.interact_pointer_pos()
    } else {
        resp.hover_pos()
    };
    let pos = pos?;
    let idx: usize = usize::from(galley.cursor_from_pos(pos - rect.min).index);
    let enlace = rangos
        .iter()
        .find(|(r, _)| r.contains(&idx))
        .map(|(_, u)| u.clone());
    if enlace.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            return enlace;
        }
    }
    None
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
}
