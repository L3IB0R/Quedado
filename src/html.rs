//! Lector de HTML: convierte una página en bloques de texto sin imágenes,
//! sin CSS y sin JavaScript. Es el corazón de Quedado.
//!
//! No es un motor de navegador ni pretende serlo: es un limpiador honesto.
//! Entiende etiquetas de bloque, encabezados, listas, citas, enlaces y
//! `<pre>`; tira scripts, estilos, menús y pies; y si la página depende de
//! JavaScript lo dice en vez de inventarse el contenido.

use url::Url;

/// Tope de texto que guardamos de una página (evita que una web enorme
/// se coma la memoria del teléfono).
pub const MAX_CARACTERES: usize = 120_000;

/// Fragmento de texto con su estilo y, si es un enlace, su destino.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub texto: String,
    pub enlace: Option<String>,
    pub negrita: bool,
    pub cursiva: bool,
}

/// Un bloque de la página, ya limpio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bloque {
    Titulo {
        nivel: u8,
        runs: Vec<Run>,
    },
    Parrafo(Vec<Run>),
    Lista {
        ordenada: bool,
        items: Vec<Vec<Run>>,
    },
    Cita(Vec<Run>),
    /// Tabla simple: filas de celdas, cada celda con sus runs.
    Tabla {
        filas: Vec<Vec<Vec<Run>>>,
    },
    /// Término y definición de una lista `<dl>`.
    Definicion {
        termino: Vec<Run>,
        definicion: Vec<Run>,
    },
    Pre(String),
    Separador,
}

/// Página lista para pintar.
#[derive(Clone, Debug, Default)]
pub struct Articulo {
    pub titulo: String,
    pub url: String,
    pub bloques: Vec<Bloque>,
    /// La página era tan grande que cortamos el texto.
    pub truncado: bool,
    /// Casi no hay texto: probablemente necesita JavaScript.
    pub necesita_js: bool,
}

impl Articulo {
    /// Todo el texto seguido, para «copiar texto» o medir.
    pub fn texto_plano(&self) -> String {
        let mut s = String::new();
        for b in &self.bloques {
            match b {
                Bloque::Titulo { runs, .. } | Bloque::Parrafo(runs) | Bloque::Cita(runs) => {
                    s.push_str(&texto_de(runs));
                    s.push_str("\n\n");
                }
                Bloque::Lista { ordenada, items } => {
                    for (i, item) in items.iter().enumerate() {
                        if *ordenada {
                            s.push_str(&format!("{}. ", i + 1));
                        } else {
                            s.push_str("• ");
                        }
                        s.push_str(&texto_de(item));
                        s.push('\n');
                    }
                    s.push('\n');
                }
                Bloque::Tabla { filas } => {
                    for fila in filas {
                        let celdas: Vec<String> = fila.iter().map(|c| texto_de(c)).collect();
                        s.push_str(&celdas.join(" | "));
                        s.push('\n');
                    }
                    s.push('\n');
                }
                Bloque::Definicion {
                    termino,
                    definicion,
                } => {
                    s.push_str(&texto_de(termino));
                    s.push('\n');
                    s.push_str(&texto_de(definicion));
                    s.push_str("\n\n");
                }
                Bloque::Pre(t) => {
                    s.push_str(t);
                    s.push_str("\n\n");
                }
                Bloque::Separador => s.push_str("— — —\n\n"),
            }
        }
        s.trim_end().to_string()
    }

    pub fn caracteres(&self) -> usize {
        self.texto_plano().chars().count()
    }

    pub fn enlaces(&self) -> usize {
        fn contar(runs: &[Run]) -> usize {
            runs.iter().filter(|r| r.enlace.is_some()).count()
        }
        self.bloques
            .iter()
            .map(|b| match b {
                Bloque::Titulo { runs, .. } | Bloque::Parrafo(runs) | Bloque::Cita(runs) => {
                    contar(runs)
                }
                Bloque::Lista { items, .. } => items.iter().map(|i| contar(i)).sum(),
                Bloque::Tabla { filas } => {
                    filas.iter().flat_map(|f| f.iter()).map(|c| contar(c)).sum()
                }
                Bloque::Definicion {
                    termino,
                    definicion,
                } => contar(termino) + contar(definicion),
                _ => 0,
            })
            .sum()
    }
}

fn texto_de(runs: &[Run]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.texto);
    }
    s
}

// ---------------------------------------------------------------------------
// Entrada principal
// ---------------------------------------------------------------------------

/// Extrae el artículo de una página HTML.
pub fn extraer(html: &str, url: &str) -> Articulo {
    let base = Url::parse(url)
        .ok()
        .map(|u| base_de(html).and_then(|h| u.join(&h).ok()).unwrap_or(u));
    let titulo = titulo_de(html).unwrap_or_else(|| url.to_string());

    // Si la página tiene un único <article> (o un <main>), ese es el texto.
    // Si tiene varios (portada, listado), leemos la página entera.
    let articulos = contar_elemento(html, "article");
    let (trozo, recortado) = if articulos == 1 {
        match recortar_elemento(html, "article") {
            Some((a, b)) => (&html[a..b], true),
            None => (html, false),
        }
    } else if articulos == 0 && contar_elemento(html, "main") == 1 {
        match recortar_elemento(html, "main") {
            Some((a, b)) => (&html[a..b], true),
            None => (html, false),
        }
    } else {
        (html, false)
    };

    let mut articulo = parsear(trozo, base.clone(), titulo.clone(), url);
    if recortado && articulo.caracteres() < 300 {
        // El <article> era una tarjeta o un aviso: mejor la página entera.
        articulo = parsear(html, base, titulo, url);
    }
    articulo.necesita_js = detectar_js(html, &articulo);
    articulo
}

/// Convierte texto plano (un `.txt`) en un artículo.
pub fn de_texto_plano(texto: &str, url: &str) -> Articulo {
    let mut bloques = Vec::new();
    let lineas: Vec<&str> = texto.lines().collect();
    let mut i = 0;
    while i < lineas.len() {
        if lineas[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < lineas.len() && !lineas[j].trim().is_empty() {
            j += 1;
        }
        let parrafo = lineas[i..j].join("\n");
        bloques.push(Bloque::Pre(parrafo));
        i = j;
    }
    Articulo {
        titulo: url.to_string(),
        url: url.to_string(),
        bloques,
        truncado: false,
        necesita_js: false,
    }
}

// ---------------------------------------------------------------------------
// Detección de «necesita JavaScript»
// ---------------------------------------------------------------------------

fn detectar_js(html: &str, articulo: &Articulo) -> bool {
    let chars = articulo.caracteres();
    let bajo = html.to_ascii_lowercase();
    // Casi sin texto y con scripts: es una app web que se pinta en el cliente.
    if chars < 150 && bajo.contains("<script") {
        return true;
    }
    // Frases típicas de webs que no sirven nada sin JS. Solo cuentan si el
    // texto extraído es corto; si hay artículo de sobra, son avisos de relleno.
    if chars < 900 {
        for frase in [
            "enable javascript",
            "javascript is disabled",
            "activa javascript",
            "habilita javascript",
            "necesitas javascript",
            "requires javascript",
            "javascript required",
            "this site requires javascript",
            "you need to enable javascript",
        ] {
            if bajo.contains(frase) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Tokenizador y construcción de bloques
// ---------------------------------------------------------------------------

/// Etiquetas cuyo contenido no aporta texto (o es basura de interfaz).
const SALTAR: &[&str] = &[
    "script", "style", "head", "svg", "iframe", "form", "select", "button", "template", "object",
    "embed", "video", "audio", "canvas", "map", "textarea",
];

/// Etiquetas que empiezan o cierran un bloque de texto.
const BLOQUE: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "main",
    "header",
    "tr",
    "table",
    "tbody",
    "thead",
    "tfoot",
    "figure",
    "figcaption",
    "dl",
    "dt",
    "dd",
    "address",
    "details",
    "summary",
    "fieldset",
];

struct Lista {
    ordenada: bool,
    items: Vec<Vec<Run>>,
}

#[derive(Default)]
struct Tabla {
    filas: Vec<Vec<Vec<Run>>>,
    fila: Vec<Vec<Run>>,
    celda: Option<Vec<Run>>,
}

struct Parser<'a> {
    s: &'a str,
    base: Option<Url>,
    bloques: Vec<Bloque>,
    runs: Vec<Run>,
    enlaces: Vec<String>,
    negrita: u32,
    cursiva: u32,
    saltar: Option<(String, u32)>,
    nivel: u8,
    cita: u32,
    lista: Option<Lista>,
    tabla: Option<Tabla>,
    dl: u32,
    dt: bool,
    dd: bool,
    termino: Option<Vec<Run>>,
    pre: Option<String>,
    chars: usize,
    truncado: bool,
}

fn parsear(html: &str, base: Option<Url>, titulo: String, url: &str) -> Articulo {
    let mut p = Parser {
        s: html,
        base,
        bloques: Vec::new(),
        runs: Vec::new(),
        enlaces: Vec::new(),
        negrita: 0,
        cursiva: 0,
        saltar: None,
        nivel: 0,
        cita: 0,
        lista: None,
        tabla: None,
        dl: 0,
        dt: false,
        dd: false,
        termino: None,
        pre: None,
        chars: 0,
        truncado: false,
    };
    p.correr();
    let truncado = p.truncado;
    Articulo {
        titulo,
        url: url.to_string(),
        bloques: limpiar(p.bloques),
        truncado,
        necesita_js: false,
    }
}

impl<'a> Parser<'a> {
    fn correr(&mut self) {
        let mut i = 0;
        while i < self.s.len() {
            let resto = &self.s[i..];
            if resto.starts_with("<!--") {
                i += resto.find("-->").map(|p| p + 3).unwrap_or(resto.len());
                continue;
            }
            if resto.starts_with('<') {
                if let Some((fin, etiqueta)) = leer_etiqueta(resto) {
                    i += fin;
                    self.etiqueta(etiqueta);
                    continue;
                }
                i += 1;
                self.texto("<");
                continue;
            }
            let fin = resto.find('<').unwrap_or(resto.len());
            self.texto(&resto[..fin]);
            i += fin;
        }
        self.cerrar_bloque();
        if let Some(l) = self.lista.take() {
            self.empujar_lista(l);
        }
        if self.tabla.is_some() {
            self.cerrar_tabla();
        }
    }

    fn etiqueta(&mut self, etiqueta: &str) {
        let (cierre, cuerpo) = match etiqueta.strip_prefix('/') {
            Some(r) => (true, r.trim_start()),
            None => (false, etiqueta),
        };
        let (nombre, attrs) = separar(cuerpo);
        let nombre = nombre.to_ascii_lowercase();
        if nombre.is_empty() {
            return;
        }

        // Dentro de <pre> solo nos interesa su cierre; el resto se ignora.
        if self.pre.is_some() {
            if cierre && nombre == "pre" {
                let texto = self.pre.take().unwrap_or_default();
                let texto = texto.trim_matches('\n').trim_end().to_string();
                if !texto.trim().is_empty() {
                    self.bloques.push(Bloque::Pre(texto));
                }
            }
            return;
        }

        // Saltando contenido que no aporta texto.
        if let Some((tag, prof)) = self.saltar.as_mut() {
            if nombre == *tag {
                if cierre {
                    *prof -= 1;
                } else {
                    *prof += 1;
                }
            }
            if matches!(&self.saltar, Some((_, 0))) {
                self.saltar = None;
            }
            return;
        }

        if !cierre && SALTAR.contains(&nombre.as_str()) {
            // Los <script>/<style> sueltos no parten un párrafo: solo se saltan.
            self.saltar = Some((nombre, 1));
            return;
        }

        if !cierre {
            self.abrir(&nombre, attrs);
        } else {
            self.cerrar(&nombre);
        }
    }

    fn abrir(&mut self, nombre: &str, attrs: &str) {
        match nombre {
            "br" => self.cerrar_bloque(),
            "table" => self.abrir_tabla(),
            "tr" => {
                if self.tabla.is_some() {
                    self.tabla_nueva_fila();
                } else {
                    self.cerrar_bloque();
                }
            }
            "td" | "th" => {
                if self.tabla.is_some() {
                    self.tabla_nueva_celda();
                } else {
                    self.cerrar_bloque();
                }
            }
            "thead" | "tbody" | "tfoot" => {
                if self.tabla.is_none() {
                    self.cerrar_bloque();
                }
            }
            "dl" => {
                self.cerrar_bloque();
                self.dl += 1;
            }
            "dt" => {
                self.cerrar_bloque();
                if self.dl > 0 {
                    self.dd = false;
                    self.dt = true;
                } else {
                    self.nivel = 4;
                }
            }
            "dd" => {
                self.cerrar_bloque();
                if self.dl > 0 {
                    self.dt = false;
                    self.dd = true;
                } else {
                    self.cita += 1;
                }
            }
            n if BLOQUE.contains(&n) => self.cerrar_bloque(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.cerrar_bloque();
                self.nivel = nombre[1..].parse().unwrap_or(2);
            }
            "blockquote" => {
                self.cerrar_bloque();
                self.cita += 1;
            }
            "ul" | "ol" => self.abrir_lista(nombre == "ol"),
            "li" => self.abrir_item(),
            "hr" => {
                self.cerrar_bloque();
                if !self.bloques.is_empty() {
                    self.bloques.push(Bloque::Separador);
                }
            }
            "pre" => {
                self.cerrar_bloque();
                self.pre = Some(String::new());
            }
            "a" => {
                if let Some(h) = atributo(attrs, "href").and_then(|h| self.resolver(&h)) {
                    self.enlaces.push(h);
                }
            }
            "b" | "strong" => self.negrita += 1,
            "i" | "em" => self.cursiva += 1,
            _ => {}
        }
    }

    fn cerrar(&mut self, nombre: &str) {
        match nombre {
            "br" => {}
            "table" => {
                if self.tabla.is_some() {
                    self.cerrar_tabla();
                } else {
                    self.cerrar_bloque();
                }
            }
            "tr" => {
                if self.tabla.is_some() {
                    self.tabla_cerrar_fila();
                } else {
                    self.cerrar_bloque();
                }
            }
            "td" | "th" => {
                if self.tabla.is_some() {
                    self.cerrar_bloque();
                    self.tabla_cerrar_celda();
                } else {
                    self.cerrar_bloque();
                }
            }
            "thead" | "tbody" | "tfoot" => {
                if self.tabla.is_none() {
                    self.cerrar_bloque();
                }
            }
            "dl" => {
                self.cerrar_bloque();
                self.dt = false;
                self.dd = false;
                if let Some(t) = self.termino.take() {
                    self.bloques.push(Bloque::Titulo { nivel: 4, runs: t });
                }
                self.dl = self.dl.saturating_sub(1);
            }
            "dt" => {
                self.cerrar_bloque();
                self.dt = false;
                self.nivel = 0;
            }
            "dd" => {
                self.cerrar_bloque();
                if self.dl > 0 {
                    self.dd = false;
                } else {
                    self.cita = self.cita.saturating_sub(1);
                }
            }
            n if BLOQUE.contains(&n) => self.cerrar_bloque(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.cerrar_bloque();
                self.nivel = 0;
            }
            "blockquote" => {
                self.cerrar_bloque();
                self.cita = self.cita.saturating_sub(1);
            }
            "ul" | "ol" => {
                self.cerrar_bloque();
                if let Some(l) = self.lista.take() {
                    self.empujar_lista(l);
                }
            }
            "li" => self.cerrar_bloque(),
            "a" => {
                self.enlaces.pop();
            }
            "b" | "strong" => self.negrita = self.negrita.saturating_sub(1),
            "i" | "em" => self.cursiva = self.cursiva.saturating_sub(1),
            _ => {}
        }
    }

    fn abrir_lista(&mut self, ordenada: bool) {
        self.cerrar_bloque();
        // Lista dentro de lista: cerramos la de fuera y seguimos (se pierde
        // el anidado, pero el texto queda en orden y legible).
        if let Some(l) = self.lista.take() {
            self.empujar_lista(l);
        }
        self.lista = Some(Lista {
            ordenada,
            items: Vec::new(),
        });
    }

    fn abrir_item(&mut self) {
        self.cerrar_bloque();
        if let Some(l) = &mut self.lista {
            l.items.push(Vec::new());
        }
    }

    fn empujar_lista(&mut self, l: Lista) {
        let mut items = Vec::new();
        for item in l.items {
            let mut runs = item;
            limpiar_runs(&mut runs);
            if !runs.is_empty() && !es_adorno(&runs) {
                items.push(runs);
            }
        }
        if items.is_empty() {
            return;
        }
        // Una lista dentro de una celda de tabla se queda en esa celda.
        if let Some(t) = &mut self.tabla {
            if t.celda.is_none() {
                t.celda = Some(Vec::new());
            }
            if let Some(celda) = &mut t.celda {
                for item in items {
                    if !celda.is_empty() {
                        celda.push(Run {
                            texto: " · ".into(),
                            ..Default::default()
                        });
                    }
                    celda.extend(item);
                }
            }
            return;
        }
        self.bloques.push(Bloque::Lista {
            ordenada: l.ordenada,
            items,
        });
    }

    fn abrir_tabla(&mut self) {
        self.cerrar_bloque();
        if self.tabla.is_none() {
            self.tabla = Some(Tabla::default());
        }
    }

    fn tabla_nueva_fila(&mut self) {
        self.cerrar_bloque();
        self.tabla_cerrar_celda();
        if let Some(t) = &mut self.tabla
            && !t.fila.is_empty()
        {
            t.filas.push(std::mem::take(&mut t.fila));
        }
    }

    fn tabla_cerrar_fila(&mut self) {
        self.cerrar_bloque();
        self.tabla_cerrar_celda();
        if let Some(t) = &mut self.tabla
            && !t.fila.is_empty()
        {
            t.filas.push(std::mem::take(&mut t.fila));
        }
    }

    fn tabla_nueva_celda(&mut self) {
        self.cerrar_bloque();
        self.tabla_cerrar_celda();
        if let Some(t) = &mut self.tabla {
            t.celda = Some(Vec::new());
        }
    }

    fn tabla_cerrar_celda(&mut self) {
        if let Some(t) = &mut self.tabla
            && let Some(mut runs) = t.celda.take()
        {
            limpiar_runs(&mut runs);
            if !runs.is_empty() {
                t.fila.push(runs);
            }
        }
    }

    fn cerrar_tabla(&mut self) {
        self.cerrar_bloque();
        self.tabla_cerrar_celda();
        self.tabla_cerrar_fila();
        if let Some(t) = self.tabla.take()
            && !t.filas.is_empty()
        {
            self.bloques.push(Bloque::Tabla { filas: t.filas });
        }
    }

    fn cerrar_bloque(&mut self) {
        if self.runs.is_empty() {
            return;
        }
        let mut runs = std::mem::take(&mut self.runs);
        limpiar_runs(&mut runs);
        if runs.is_empty() {
            return;
        }
        if let Some(t) = &mut self.tabla {
            if t.celda.is_none() {
                t.celda = Some(Vec::new());
            }
            if let Some(celda) = &mut t.celda {
                if !celda.is_empty() {
                    celda.push(Run {
                        texto: " ".into(),
                        ..Default::default()
                    });
                }
                celda.extend(runs);
            }
            return;
        }
        if self.dt {
            self.termino = Some(runs);
            return;
        }
        if self.dd {
            self.dd = false;
            if let Some(termino) = self.termino.take() {
                self.bloques.push(Bloque::Definicion {
                    termino,
                    definicion: runs,
                });
            } else {
                self.bloques.push(Bloque::Parrafo(runs));
            }
            return;
        }
        if let Some(l) = &mut self.lista {
            match l.items.last_mut() {
                Some(ult) if !ult.is_empty() => {
                    ult.push(Run {
                        texto: " ".into(),
                        ..Default::default()
                    });
                    ult.extend(runs);
                }
                Some(ult) => *ult = runs,
                None => l.items.push(runs),
            }
            return;
        }
        if self.nivel > 0 {
            self.bloques.push(Bloque::Titulo {
                nivel: self.nivel,
                runs,
            });
        } else if self.cita > 0 {
            self.bloques.push(Bloque::Cita(runs));
        } else {
            self.bloques.push(Bloque::Parrafo(runs));
        }
    }

    fn texto(&mut self, trozo: &str) {
        if self.saltar.is_some() {
            return;
        }
        if let Some(pre) = &mut self.pre {
            let dec = decodificar(trozo);
            if self.chars < MAX_CARACTERES {
                self.chars += dec.chars().count();
                pre.push_str(&dec);
            } else {
                self.truncado = true;
            }
            return;
        }
        let decidido = decodificar(trozo);
        let mut limpio = colapsar(&decidido);
        if limpio.is_empty() {
            return;
        }
        if self.chars >= MAX_CARACTERES {
            self.truncado = true;
            return;
        }
        // El espacio con el que empieza un trozo cuenta si venimos de una
        // etiqueta (p. ej. «</a> y»), pero no duplicamos el que ya tenemos.
        let empieza_espacio = trozo
            .chars()
            .next()
            .map(|c| c.is_whitespace())
            .unwrap_or(false);
        let ya_termina_espacio = self
            .runs
            .last()
            .map(|r| r.texto.ends_with(' ') || r.texto.is_empty())
            .unwrap_or(true);
        if empieza_espacio && !ya_termina_espacio && !limpio.starts_with(' ') {
            limpio.insert(0, ' ');
        }
        if limpio.starts_with(' ') && ya_termina_espacio {
            limpio.remove(0);
        }
        if limpio.is_empty() {
            return;
        }
        self.chars += limpio.chars().count();
        let enlace = self.enlaces.last().cloned();
        let negrita = self.negrita > 0;
        let cursiva = self.cursiva > 0;
        if let Some(ult) = self.runs.last_mut()
            && ult.enlace == enlace
            && ult.negrita == negrita
            && ult.cursiva == cursiva
        {
            ult.texto.push_str(&limpio);
            return;
        }
        self.runs.push(Run {
            texto: limpio,
            enlace,
            negrita,
            cursiva,
        });
    }

    fn resolver(&self, href: &str) -> Option<String> {
        let h = decodificar(href);
        let h = h.trim();
        if h.is_empty()
            || h.starts_with('#')
            || h.starts_with("javascript:")
            || h.starts_with("data:")
        {
            return None;
        }
        let base = self.base.as_ref()?;
        let u = base.join(h).ok()?;
        if u.scheme() != "http" && u.scheme() != "https" {
            return None;
        }
        Some(u.to_string())
    }
}

// ---------------------------------------------------------------------------
// Limpieza posterior: fuera menús, duplicados y adornos
// ---------------------------------------------------------------------------

fn limpiar(bloques: Vec<Bloque>) -> Vec<Bloque> {
    let mut salida: Vec<Bloque> = Vec::new();
    let mut anterior: Option<String> = None;

    for b in bloques {
        match b {
            Bloque::Separador => {
                if !salida.is_empty() && !matches!(salida.last(), Some(Bloque::Separador)) {
                    salida.push(Bloque::Separador);
                }
            }
            Bloque::Parrafo(runs) => {
                if es_adorno(&runs) {
                    continue;
                }
                let t = texto_de(&runs);
                if anterior.as_deref() == Some(t.as_str()) {
                    continue;
                }
                anterior = Some(t);
                salida.push(Bloque::Parrafo(runs));
            }
            Bloque::Titulo { nivel, runs } => {
                let t = texto_de(&runs);
                if t.is_empty() || anterior.as_deref() == Some(t.as_str()) {
                    continue;
                }
                anterior = Some(t);
                salida.push(Bloque::Titulo { nivel, runs });
            }
            Bloque::Cita(runs) => {
                if !es_adorno(&runs) {
                    anterior = None;
                    salida.push(Bloque::Cita(runs));
                }
            }
            Bloque::Lista { ordenada, items } => {
                let mut limpios = Vec::new();
                for mut item in items {
                    limpiar_runs(&mut item);
                    if !item.is_empty() && !es_adorno(&item) {
                        limpios.push(item);
                    }
                }
                if !limpios.is_empty() {
                    anterior = None;
                    salida.push(Bloque::Lista {
                        ordenada,
                        items: limpios,
                    });
                }
            }
            Bloque::Tabla { filas } => {
                let mut limpias = Vec::new();
                for fila in filas {
                    let mut celdas = Vec::new();
                    for mut celda in fila {
                        limpiar_runs(&mut celda);
                        if !celda.is_empty() {
                            celdas.push(celda);
                        }
                    }
                    if !celdas.is_empty() {
                        limpias.push(celdas);
                    }
                }
                if !limpias.is_empty() {
                    anterior = None;
                    salida.push(Bloque::Tabla { filas: limpias });
                }
            }
            Bloque::Definicion {
                termino,
                definicion,
            } => {
                let mut termino = termino;
                let mut definicion = definicion;
                limpiar_runs(&mut termino);
                limpiar_runs(&mut definicion);
                if !termino.is_empty() && !definicion.is_empty() {
                    anterior = None;
                    salida.push(Bloque::Definicion {
                        termino,
                        definicion,
                    });
                }
            }
            Bloque::Pre(t) => {
                if !t.trim().is_empty() {
                    anterior = None;
                    salida.push(Bloque::Pre(t));
                }
            }
        }
    }
    while matches!(salida.last(), Some(Bloque::Separador)) {
        salida.pop();
    }
    salida
}

/// ¿Es un adorno de navegación (menú, migas, «compartir»…)?
fn es_adorno(runs: &[Run]) -> bool {
    let texto = texto_de(runs);
    let total = texto.chars().count();
    if total < 3 {
        return true;
    }
    let enlaces: Vec<&Run> = runs.iter().filter(|r| r.enlace.is_some()).collect();
    let chars_enlace: usize = enlaces.iter().map(|r| r.texto.chars().count()).sum();
    // Texto sin letras ni números: puro adorno («| · —»).
    if !texto.chars().any(|c| c.is_alphanumeric()) {
        return true;
    }
    // Varios enlaces cortos que ocupan casi todo el bloque: menú.
    if enlaces.len() >= 2 && total < 80 && chars_enlace * 10 >= total * 7 {
        return true;
    }
    // Un solo enlace que es todo el bloque y es corto: botón o tarjeta.
    if enlaces.len() == 1 && total < 25 && chars_enlace * 10 >= total * 9 {
        return true;
    }
    false
}

fn limpiar_runs(runs: &mut Vec<Run>) {
    for r in runs.iter_mut() {
        if r.texto.contains('\u{a0}') {
            r.texto = r.texto.replace('\u{a0}', " ");
        }
    }
    if let Some(p) = runs.first_mut() {
        p.texto = p.texto.trim_start().to_string();
    }
    if let Some(u) = runs.last_mut() {
        u.texto = u.texto.trim_end().to_string();
    }
    runs.retain(|r| !r.texto.is_empty());
}

// ---------------------------------------------------------------------------
// Utilidades de texto y HTML
// ---------------------------------------------------------------------------

/// Colapsa espacios (incluidos saltos de línea y nbsp) y quita controles.
fn colapsar(s: &str) -> String {
    let mut salida = String::with_capacity(s.len());
    let mut espacio = false;
    let mut hay_texto = false;
    for c in s.chars() {
        if c.is_whitespace() || c == '\u{200b}' || c == '\u{feff}' {
            if hay_texto {
                espacio = true;
            }
        } else if c.is_control() {
            // fuera
        } else {
            if espacio {
                salida.push(' ');
            }
            espacio = false;
            hay_texto = true;
            salida.push(c);
        }
    }
    // Conservamos un espacio final si lo había: sirve para unir con el
    // siguiente trozo de texto que llega tras una etiqueta.
    if espacio {
        salida.push(' ');
    }
    salida
}

/// Lee una etiqueta desde `resto` (que empieza por `<`).
/// Devuelve `(bytes consumidos, contenido entre < y >)`.
///
/// Respeta las comillas: los atributos con datos JSON o HTML dentro
/// (habituales en webs modernas) pueden contener `>` sin cerrar la etiqueta.
fn leer_etiqueta(resto: &str) -> Option<(usize, &str)> {
    let bytes = resto.as_bytes();
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let mut i = 1;
    let mut comilla: u8 = 0;
    let mut anterior: u8 = b'<';
    while i < bytes.len() {
        let b = bytes[i];
        if comilla != 0 {
            if b == comilla {
                comilla = 0;
            }
        } else if (b == b'"' || b == b'\'') && (anterior == b'=' || anterior.is_ascii_whitespace())
        {
            comilla = b;
        } else if b == b'>' {
            let contenido = &resto[1..i];
            if contenido.is_empty() {
                return None;
            }
            let mut chars = contenido.chars();
            let primero = chars.next()?;
            if primero == '/' {
                if !chars.next()?.is_ascii_alphabetic() {
                    return None;
                }
            } else if !primero.is_ascii_alphabetic() && primero != '!' && primero != '?' {
                return None;
            }
            return Some((i + 1, contenido));
        } else if b == b'<' {
            return None;
        }
        if i > 60_000 {
            return None;
        }
        anterior = b;
        i += 1;
    }
    None
}

/// Separa `<nombre attrs...>` en (nombre, attrs).
fn separar(cuerpo: &str) -> (&str, &str) {
    let cuerpo = cuerpo.trim_end_matches('/').trim_end();
    match cuerpo.find(|c: char| c.is_whitespace()) {
        Some(i) => (&cuerpo[..i], &cuerpo[i..]),
        None => (cuerpo, ""),
    }
}

/// Busca un atributo (`href="..."`, `href='...'` o `href=sincomillas`).
fn atributo(attrs: &str, nombre: &str) -> Option<String> {
    let bajo = attrs.to_ascii_lowercase();
    let mut desde = 0;
    while let Some(i) = bajo[desde..].find(nombre) {
        let pos = desde + i;
        // Debe empezar el atributo (espacio antes) y lo que sigue es '='.
        let antes_ok = pos == 0
            || attrs[..pos]
                .chars()
                .last()
                .map(|c| c.is_whitespace())
                .unwrap_or(false);
        let resto = attrs[pos + nombre.len()..].trim_start();
        if antes_ok && resto.starts_with('=') {
            let valor = resto[1..].trim_start();
            if let Some(comilla) = valor.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let fin = valor[1..].find(comilla)?;
                return Some(valor[1..1 + fin].to_string());
            }
            let fin = valor
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(valor.len());
            return Some(valor[..fin].to_string());
        }
        desde = pos + nombre.len();
    }
    None
}

/// Saca el `<title>` de la página.
fn titulo_de(html: &str) -> Option<String> {
    let bajo = html.to_ascii_lowercase();
    let i = bajo.find("<title")?;
    let resto = &html[i..];
    let ini = resto.find('>')? + 1;
    let fin = resto[ini..].to_ascii_lowercase().find("</title>")? + ini;
    let t = colapsar(&decodificar(&resto[ini..fin]));
    let t = t.trim().to_string();
    if t.is_empty() { None } else { Some(t) }
}

/// Busca `<base href="...">` si lo hay.
fn base_de(html: &str) -> Option<String> {
    let bajo = html.to_ascii_lowercase();
    let mut desde = 0;
    while let Some(i) = bajo[desde..].find("<base") {
        let pos = desde + i;
        let resto = &html[pos..];
        let fin = resto.find('>')?;
        let etiqueta = &resto[..fin];
        if let Some(h) = atributo(etiqueta, "href") {
            return Some(h);
        }
        desde = pos + 5;
    }
    None
}

/// Avanza por las etiquetas de `s` desde `desde` hasta encontrar una.
/// Devuelve `(inicio, fin, es_cierre, nombre)`.
fn siguiente_etiqueta(s: &str, mut i: usize) -> Option<(usize, usize, bool, String)> {
    while i < s.len() {
        let p = s[i..].find('<')? + i;
        let resto = &s[p..];
        if resto.starts_with("<!--") {
            i = p + resto.find("-->").map(|q| q + 3).unwrap_or(resto.len());
            continue;
        }
        match leer_etiqueta(resto) {
            Some((fin, etiqueta)) => {
                let (cierre, cuerpo) = match etiqueta.strip_prefix('/') {
                    Some(r) => (true, r.trim_start()),
                    None => (false, etiqueta),
                };
                let (nombre, _) = separar(cuerpo);
                if !nombre.is_empty()
                    && nombre.chars().next().map(|c| c.is_ascii_alphabetic()) == Some(true)
                {
                    return Some((p, p + fin, cierre, nombre.to_ascii_lowercase()));
                }
                i = p + fin;
            }
            None => i = p + 1,
        }
    }
    None
}

fn contar_elemento(html: &str, nombre: &str) -> usize {
    let mut n = 0;
    let mut i = 0;
    while let Some((_, fin, cierre, tag)) = siguiente_etiqueta(html, i) {
        if !cierre && tag == nombre {
            n += 1;
            if n > 1 {
                break;
            }
        }
        i = fin;
    }
    n
}

/// Devuelve el rango interior del primer elemento `nombre` bien cerrado.
fn recortar_elemento(html: &str, nombre: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    let inicio = loop {
        let (ini, fin, cierre, tag) = siguiente_etiqueta(html, i)?;
        if !cierre && tag == nombre {
            break (ini, fin);
        }
        i = fin;
    };
    let mut prof = 1;
    let mut j = inicio.1;
    while let Some((p, fin, cierre, tag)) = siguiente_etiqueta(html, j) {
        if tag == nombre {
            if cierre {
                prof -= 1;
                if prof == 0 {
                    return Some((inicio.1, p));
                }
            } else {
                prof += 1;
            }
        }
        j = fin;
    }
    None
}

// ---------------------------------------------------------------------------
// Entidades HTML
// ---------------------------------------------------------------------------

/// Decodifica las entidades HTML más comunes (nombradas y numéricas).
pub fn decodificar(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut salida = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(i) = resto.find('&') {
        salida.push_str(&resto[..i]);
        let tras = &resto[i + 1..];
        // Las entidades son cortas; si no hay ';' cerca, es un '&' normal.
        let fin = tras
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';' || *c == '&' || *c == ' ' || *c == '<')
            .and_then(|(j, c)| if c == ';' { Some(j) } else { None });
        match fin {
            Some(j) => {
                let nombre = &tras[..j];
                if let Some(c) = entidad(nombre) {
                    salida.push_str(&c);
                } else {
                    salida.push('&');
                    salida.push_str(nombre);
                    salida.push(';');
                }
                resto = &tras[j + 1..];
            }
            None => {
                salida.push('&');
                resto = tras;
            }
        }
    }
    salida.push_str(resto);
    salida
}

fn entidad(nombre: &str) -> Option<String> {
    if let Some(num) = nombre.strip_prefix('#') {
        let cod = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        let c = char::from_u32(cod).filter(|c| !c.is_control() && *c != '\u{0}')?;
        return Some(c.to_string());
    }
    let c = match nombre {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "shy" => '\u{ad}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "laquo" => '«',
        "raquo" => '»',
        "ldquo" => '“',
        "rdquo" => '”',
        "lsquo" => '‘',
        "rsquo" => '’',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "pound" => '£',
        "deg" => '°',
        "middot" => '·',
        "bull" => '•',
        "times" => '×',
        "divide" => '÷',
        "iexcl" => '¡',
        "iquest" => '¿',
        "or" => '|',
        "sect" => '§',
        "para" => '¶',
        "aacute" => 'á',
        "eacute" => 'é',
        "iacute" => 'í',
        "oacute" => 'ó',
        "uacute" => 'ú',
        "Aacute" => 'Á',
        "Eacute" => 'É',
        "Iacute" => 'Í',
        "Oacute" => 'Ó',
        "Uacute" => 'Ú',
        "agrave" => 'à',
        "egrave" => 'è',
        "igrave" => 'ì',
        "ograve" => 'ò',
        "ugrave" => 'ù',
        "ntilde" => 'ñ',
        "Ntilde" => 'Ñ',
        "uuml" => 'ü',
        "Uuml" => 'Ü',
        "auml" => 'ä',
        "euml" => 'ë',
        "iuml" => 'ï',
        "ouml" => 'ö',
        "szlig" => 'ß',
        "ccedil" => 'ç',
        "Ccedil" => 'Ç',
        "acirc" => 'â',
        "ecirc" => 'ê',
        "ocirc" => 'ô',
        "ucirc" => 'û',
        "Acirc" => 'Â',
        "ords" => 'º',
        "ordf" => 'ª',
        "frac12" => '½',
        "frac14" => '¼',
        "frac34" => '¾',
        "plusmn" => '±',
        "ne" => '≠',
        "le" => '≤',
        "ge" => '≥',
        "rarr" => '→',
        "larr" => '←',
        "uarr" => '↑',
        "darr" => '↓',
        "check" => '✓',
        _ => return None,
    };
    Some(c.to_string())
}

// ---------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_articulo_basico() {
        let html = r#"<html><head><title>Hola &amp; adiós</title><style>p{color:red}</style>
        <script>alert("no")</script></head><body>
        <nav><a href="/a">Inicio</a> <a href="/b">Noticias</a> <a href="/c">Deportes</a></nav>
        <article><h1>Un título</h1>
        <p>Primer párrafo con <a href="/enlace">un enlace</a> y <b>negrita</b>.</p>
        <p>Segundo párrafo con bastante texto de relleno para que el artículo supere el mínimo que el lector exige antes de sospechar que la página depende de JavaScript; así la prueba comprueba lo que quiere comprobar y no otra cosa.</p>
        <ul><li>Uno</li><li>Dos</li></ul>
        <pre>codigo   con   espacios</pre>
        </article><footer>Pie de página</footer></body></html>"#;
        let a = extraer(html, "https://ejemplo.com/nota");
        assert_eq!(a.titulo, "Hola & adiós");
        assert!(!a.necesita_js);
        let texto = a.texto_plano();
        assert!(texto.contains("Primer párrafo con un enlace y negrita."));
        assert!(!texto.contains("alert"));
        assert!(!texto.contains("Pie de página"));
        assert!(!texto.contains("Deportes"));
        assert!(texto.contains("1") || texto.contains("• Uno"));
        assert!(texto.contains("codigo   con   espacios"));
        assert_eq!(a.enlaces(), 1);
    }

    #[test]
    fn resuelve_enlaces_relativos() {
        let html = r##"<p>Texto suficiente para que la página no parezca vacía y no se marque como que necesita JavaScript, porque el lector exige algo de contenido real para considerarla legible. <a href="../otra?x=1">ir</a> <a href="#arriba">arriba</a> <a href="javascript:void(0)">nada</a></p>"##;
        let a = extraer(html, "https://ejemplo.com/seccion/nota.html");
        let mut enlaces = Vec::new();
        for b in &a.bloques {
            if let Bloque::Parrafo(runs) = b {
                for r in runs {
                    if let Some(e) = &r.enlace {
                        enlaces.push(e.clone());
                    }
                }
            }
        }
        assert_eq!(enlaces, vec!["https://ejemplo.com/otra?x=1".to_string()]);
    }

    #[test]
    fn detecta_pagina_solo_js() {
        let html = r#"<html><body><div id="app"></div>
        <noscript>Please enable JavaScript to view this app.</noscript>
        <script src="app.js"></script></body></html>"#;
        let a = extraer(html, "https://app.ejemplo.com/");
        assert!(a.necesita_js);
    }

    #[test]
    fn lista_ordenada_y_citas() {
        let html = r#"<body><p>Un párrafo lo bastante largo como para que el artículo no se considere vacío ni dependiente de JavaScript, con varias palabras normales y corrientes.</p>
        <ol><li>Primero</li><li>Segundo</li></ol>
        <blockquote>Cita famosa.</blockquote></body>"#;
        let a = extraer(html, "https://ejemplo.com/");
        let texto = a.texto_plano();
        assert!(texto.contains("1. Primero"));
        assert!(texto.contains("2. Segundo"));
        assert!(texto.contains("Cita famosa."));
    }

    #[test]
    fn tablas_y_definiciones() {
        let html = r#"<body><p>Un párrafo lo bastante largo como para que el artículo no se considere vacío ni dependiente de JavaScript, con varias palabras normales y corrientes.</p>
        <table><thead><tr><th>Planeta</th><th>Lunas</th></tr></thead>
        <tbody><tr><td>Marte</td><td>2</td></tr><tr><td>Júpiter</td><td><a href="/lunas">95</a></td></tr></tbody></table>
        <dl><dt>HTTP</dt><dd>Protocolo para transferir páginas web.</dd>
        <dt>HTML</dt><dd>Lenguaje de marcado para escribir esas páginas.</dd></dl>
        </body>"#;
        let a = extraer(html, "https://ejemplo.com/");
        let tabla = a.bloques.iter().find_map(|b| match b {
            Bloque::Tabla { filas } => Some(filas),
            _ => None,
        });
        let filas = tabla.expect("debe haber una tabla");
        assert_eq!(filas.len(), 3);
        assert_eq!(texto_de(&filas[0][0]), "Planeta");
        assert_eq!(texto_de(&filas[2][1]), "95");
        let definiciones = a
            .bloques
            .iter()
            .filter(|b| matches!(b, Bloque::Definicion { .. }))
            .count();
        assert_eq!(definiciones, 2);
        let texto = a.texto_plano();
        assert!(texto.contains("Marte | 2"));
        assert!(texto.contains("HTTP\nProtocolo"));
        assert!(texto.contains("HTML\nLenguaje"));
        assert_eq!(a.enlaces(), 1);
    }

    #[test]
    fn entidades_y_numericas() {
        assert_eq!(decodificar("&lt;a&gt; &amp; &#241; &#x41;"), "<a> & ñ A");
        assert_eq!(decodificar("A & B"), "A & B");
        assert_eq!(decodificar("&desconocida;"), "&desconocida;");
    }

    #[test]
    fn texto_plano_se_respeta() {
        let a = de_texto_plano("hola\nmundo\n\nadios", "https://x.com/a.txt");
        assert_eq!(a.bloques.len(), 2);
        assert_eq!(a.bloques[0], Bloque::Pre("hola\nmundo".into()));
    }
}
