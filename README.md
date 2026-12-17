<p align="center">
  <img src="assets/icono.png" width="128" alt="Icono de Quedado: una Q verde menta sobre fondo oscuro">
</p>

<h1 align="center">Quedado</h1>
<p align="center"><em>Leer con los datos justos.</em></p>

<p align="center">
  <a href="https://quedado.surge.sh"><img alt="Web" src="https://img.shields.io/badge/web-quedado.surge.sh-6ee7a8"></a>
  <a href="https://github.com/L3IB0R/Quedado/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/L3IB0R/Quedado?color=6ee7a8"></a>
  <img alt="Licencia MIT" src="https://img.shields.io/badge/licencia-MIT-6ee7a8">
</p>

Quedado es un navegador de **solo texto** para Android: baja HTML, lo limpia y lo
pinta sin imágenes, vídeo, CSS, JavaScript, fuentes web ni audio. Una pestaña,
una sola petición por página, sin cuentas, sin historial en disco y sin rastreo.

- **APK:** 4,2 MB · Android 10 o superior · arm64
- **Probado en:** un TECNO con Android 14 por USB, además de escritorio (Linux)
- **Licencia:** MIT

<p align="center">
  <img src="capturas/inicio.jpg" width="220" alt="Pantalla de inicio de Quedado">
  <img src="capturas/leyendo.jpg" width="220" alt="Quedado leyendo el artículo Arepa de Wikipedia">
  <img src="capturas/busqueda.jpg" width="220" alt="Resultados de búsqueda en texto con DuckDuckGo">
</p>

<p align="center">
  <img src="capturas/menu.jpg" width="220" alt="Menú de Quedado">
  <img src="capturas/claro.jpg" width="220" alt="Tema claro con la letra más grande">
  <img src="capturas/no-compatible.jpg" width="220" alt="Aviso de contenido no compatible con un PDF">
</p>

## Qué hace

- **Lee páginas HTML** (y texto plano): extrae título, párrafos, listas, citas,
  títulos, bloques de código, enlaces, **tablas simples** (celdas en texto) y
  **listas de definiciones**, y descarta menús, pies y relleno.
- **Enlaces tocables** dentro del texto: se ve a dónde llevan y se abren en la
  misma pestaña. Las flechas ◀ y ▶ recorren el historial de la sesión (hasta 20
  páginas, solo en memoria).
- **Barra de dirección y búsqueda**: escribe `https://…`, un dominio como
  `es.wikipedia.org` o directamente unas palabras para buscar. Con la **×** se
  limpia el campo de un toque; «Ir» o Enter navegan.
- **Buscar en la página**: barra fija sobre el lector con resaltado de todas las
  coincidencias, la actual destacada, contador `n/m`, botones ◀ ▶ (o Enter) para
  saltar entre ellas y **×** para cerrar. Todo en memoria, sin red; hasta 500
  coincidencias.
- **Progreso de lectura y volver arriba**: el pie muestra el porcentaje leído,
  una línea fina marca el avance y aparece un botón flotante **↑** cuando bajas
  lo suficiente.
- **Mantener pantalla encendida**: opción de lectura que activa
  `FLAG_KEEP_SCREEN_ON` por JNI mientras lees (y lo quita al volver al inicio o
  salir a un error).
- **Dos buscadores sin JavaScript**: DuckDuckGo (HTML) por defecto y Bing (HTML
  móvil) como alternativa. Los resultados se pintan como una página más:
  título enlazado, resumen y enlace.
- **Compartir con Quedado**: aparece en el menú «Compartir» de otras apps para
  recibir texto o enlaces (`ACTION_SEND`), y también como opción para abrir
  enlaces `http`/`https` (`ACTION_VIEW`). Del texto compartido se extrae el
  primer enlace; si no hay, se usa como búsqueda.
- **Abrir en el navegador externo** y **compartir el enlace** desde el pie o el
  menú; **copiar el texto de la página** al portapapeles.
- **Seis temas por paleta**: Menta (oscuro por defecto), Papel, Sepia, Alto
  contraste, Noche OLED y Azul noche, con muestra de cada uno y aplicación
  inmediata. Todos cumplen contraste AA (≥ 4,5:1) y el antiguo ajuste
  `oscuro: true/false` se migra solo.
- **Ajustes de lectura**: letra de 13 a 32 pt, ancho de columna (Estrecho,
  Medio, Amplio), interlineado (Compacto, Normal, Amplio), espaciado entre
  letras, **letra monoespaciada** para todo el texto, **enlaces más visibles**
  (subrayado más grueso; egui no trae negrita real), **controles grandes** y
  **Restablecer apariencia**.
- **Dirección bajo control**: × limpia el campo; en el menú, «Copiar
  dirección» copia la URL actual además de compartirla o abrirla fuera.
- **Ajustes**: tema, letra, ancho, interlineado, espaciado, monoespaciada,
  enlaces fuertes, controles grandes, pantalla encendida y buscador. Se
  recuerdan entre sesiones; nada más se guarda.
- **Mensajes claros** cuando algo no se puede leer: páginas que dependen de
  JavaScript, PDF, imágenes, vídeo, audio o errores de red/HTTP, con botón para
  abrir fuera, reintentar o volver.

## Qué no hace (a propósito)

- No descarga ni muestra **imágenes, vídeo, audio, PDF, CSS, JavaScript ni
  fuentes web**. Tampoco ejecuta scripts.
- No guarda **caché, cookies, historial ni marcadores** en disco. Lo único que
  escribe es `ajustes.json` (apariencia, lectura y buscador) en el
  almacenamiento privado de la app.
- Las mejoras de lectura no añaden peticiones, fuentes externas, imágenes ni
  animaciones: todo es texto y color sobre lo que ya se descargó.
- No hay pestañas, cuentas, inicio de sesión, descargas, formularios ni
  extensiones. Una página cada vez.
- No hay listas negras ni bloqueo selectivo: la economía de datos es por
  diseño, no por filtrar dominios.

## Cuánto gasta

- **Una sola petición HTTP por página**: solo el documento HTML. Nada de
  subrecursos.
- Cabeceras `Accept` sin imágenes ni vídeo, `Accept-Language` en español y
  `Save-Data: on`. Se pide `gzip`/`br` y se descomprime en el propio código para
  poder contar los **bytes reales de red** (no los del HTML ya inflado).
- Tope de **3 MB** de HTML descomprimido por página: una web enorme no se come
  los datos ni la memoria.
- El **pie** muestra los bytes de red de la página y el acumulado de la sesión.
- **Cifras medidas** en el TECNO con datos móviles:
  - Wikipedia «Arepa»: **90 KB** de red.
  - Wikipedia «Venezuela»: **384 KB** de red frente a **2,39 MB** de HTML sin
    comprimir.
  - Wikipedia «Colombia»: **310 KB** de red.
  - Búsqueda en DuckDuckGo: **5,1 KB**, 10 resultados.
- **RAM**: unos 120 MB PSS en reposo y 130–150 MB leyendo, de los que unos
  80 MB son buffers gráficos de OpenGL que usa la interfaz (egui). El heap
  nativo de la app ronda los 25–33 MB. El APK pesa 4,2 MB.

## Buscador

| Motor | Peso | Notas |
| --- | --- | --- |
| **DuckDuckGo (HTML)** · por defecto | ~5 KB | 10 resultados con título, resumen y enlace. Probado en el móvil; desde algunas redes (datacenter/VPN) pide captcha y lo avisa. |
| Bing (HTML móvil) · alternativa | ~150 KB | Funciona, pero a veces devuelve resultados poco relacionados. |

- **Por qué no Google**: desde clientes sencillos devuelve captcha o una página
  que exige JavaScript.
- **Por qué no el RSS de Bing**: pesa ~5 KB, pero está roto: sirve resultados
  aleatorios que no tienen que ver con la consulta. Se probó y se descartó.
- Si un motor no devuelve resultados, Quedado lo dice y sugiere cambiar de
  buscador en el menú.

## Privacidad

- Sin cuentas, sin telemetría, sin anuncios, sin rastreo.
- El cliente HTTP no guarda cookies. Cada página se pide limpia.
- Historial, páginas y texto viven **solo en memoria** mientras la app está
  abierta; al cerrarla se van.
- En disco solo queda `ajustes.json` con la apariencia, los ajustes de lectura
  y el buscador elegido.
- La app pide un único permiso: `INTERNET`.

## Limitaciones conocidas

- **Páginas que dependen de JavaScript**: Quedado no ejecuta scripts. Si el
  texto extraído es casi nada y hay scripts, o aparecen avisos típicos de «activa
  JavaScript», se muestra el aviso correspondiente y se ofrece abrir fuera.
- **Contenido no HTML** (PDF, imágenes, vídeo, audio, ZIP…): pantalla «Esto no
  es texto» con botón para abrir en el navegador del sistema.
- **Botón atrás del sistema**: no se intercepta (haría falta código Java). La
  flecha ◀ de la barra superior es la que recorre el historial; el botón atrás
  de Android cierra la app.
- **Compartir con la app ya abierta**: Quedado lee el intent al arrancar la
  actividad (`NativeActivity`). Si ya estaba en segundo plano, Android no le
  entrega el texto nuevo; ciérrala o ábrela desde el iniciador y vuelve a
  compartir.
- **Inicio de sesión y formularios**: no hay cookies ni gestión de sesión, así
  que las webs que exigen entrar no se pueden usar más allá de lo que se vea sin
  iniciar sesión.
- **Una pestaña, sin caché**: recargar vuelve a descargar; atrás/adelante usan
  las páginas guardadas en memoria (máximo 20).
- **Solo Android 10+ y arm64**. En escritorio (Linux) compila para probar y
  afinar el lector, pero la app está pensada para el teléfono.
- **Tablas y definiciones simples**: las tablas se pintan como filas de celdas
  de texto (sin anchos, colores ni celdas combinadas) y las listas `<dl>` como
  término + definición con sangría; el resto se lee en orden.
- **Buscar en la página**: solo mira el texto ya extraído de la página actual
  (no encuentra lo que había en scripts, menús descartados ni imágenes) y se
  limita a 500 coincidencias; se vacía al navegar o recargar.
- **Mantener pantalla encendida**: se activa solo mientras Quedado está leyendo
  (cargando o con un artículo abierto); al volver al inicio o salir se apaga.
- **No es un navegador completo**: es un lector de texto con lo justo para
  leer, buscar, ajustar la lectura y compartir.

## Uso

- **Arriba**: ◀ atrás · ▶ adelante · ⟳ recargar · campo de dirección/búsqueda ·
  **×** para limpiarlo · **Ir** · ☰ menú. Al tocar el campo con una dirección,
  se selecciona entera para escribir otra encima. Con «Controles grandes» la
  barra se parte en dos filas para que todo quepa en pantallas estrechas.
- **Menú ☰** (con desplazamiento si no cabe): **Tema** con muestras, tamaño de
  letra (A− / A+), **Ancho de columna**, **Interlineado**, **Espaciado entre
  letras**, **Letra monoespaciada**, **Enlaces más visibles**, **Controles
  grandes**, **Restablecer apariencia**, **Buscador**, **Buscar en la página**,
  **Mantener pantalla encendida**, compartir enlace, abrir en navegador
  externo, **Copiar dirección**, copiar el texto de la página y volver al
  inicio.
- **Pie**: bytes de red de la página, porcentaje leído y sesión (o el aviso del
  momento), y accesos rápidos a Compartir y Abrir fuera (con controles grandes,
  Abrir fuera queda en el menú).
- **Lectura**: la línea fina del borde inferior marca el progreso; al bajar
  aparece **↑** para volver arriba. Toca un enlace (subrayado más grueso si
  activas «Enlaces más visibles») para seguirlo.
- **Buscar dentro**: si abres «Buscar en la página», escribe y usa ◀ ▶ o Enter
  para recorrer las coincidencias; la actual se ve con fondo de enlace y texto
  del color de fondo, las demás con un tinte suave.
- **Compartir desde otra app**: selecciona texto o un enlace → Compartir →
  Quedado.

## Compilar

### Escritorio (Linux)

Requisitos: Rust estable (edition 2024) y las bibliotecas habituales de
ventana para egui (X11/Wayland, GL). El backend de escritorio usa wgpu.

```bash
cargo run                 # abre la interfaz
cargo test                # pruebas unitarias del lector y los buscadores
cargo run -- --selftest   # baja páginas reales y resume lo leído
cargo run -- --dump URL   # imprime el texto extraído de una página
```

### Android (APK)

Requisitos: Rust con el target `aarch64-linux-android`, Android SDK, NDK, JDK y
[`cargo-apk`](https://github.com/rust-mobile/cargo-apk).

```bash
export JAVA_HOME="$HOME/Android/jdk-21.0.13.1+2"
export ANDROID_HOME="$HOME/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.0.12077973"
export PATH="$JAVA_HOME/bin:$PATH"
BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android34-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/aarch64-linux-android34-clang"

cargo apk build --lib --release --target aarch64-linux-android
# → target/release/apk/Quedado.apk
```

La firma del APK se configura **solo en la copia local** de quien compila,
añadiendo a `Cargo.toml` un bloque como este (el keystore y su contraseña no se
versionan):

```toml
[package.metadata.android.signing.release]
path = "/ruta/a/tu-keystore.jks"
keystore_password = "tu-contraseña"
```

Gate de calidad usado en cada cambio:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build
# y en Android (con las variables de arriba):
cargo clippy --target aarch64-linux-android --lib -- -D warnings
```

Los iconos del lanzador (`res/mipmap-*/ic_launcher.png`) se generan con
`python3 assets/icono.py` (necesita Pillow).

## Estructura

| Archivo | Qué hace |
| --- | --- |
| `src/lib.rs` | Arranque de escritorio y de Android (`android_main`). |
| `src/main.rs` | Binario de escritorio; opciones `--selftest` y `--dump URL`. |
| `src/app.rs` | Interfaz egui, estados, historial en memoria, menú, ajustes. |
| `src/fetch.rs` | La única petición HTTP, compresión, tope de tamaño y errores en español. |
| `src/html.rs` | Tokenizador y lector HTML: bloques, runs, enlaces, tablas simples, definiciones, limpieza, detección de JS. |
| `src/search.rs` | Buscadores sin JS (DuckDuckGo HTML y Bing HTML) y sus resultados. |
| `src/android.rs` | Puente JNI: intent compartido, abrir fuera, compartir, portapapeles y pantalla encendida. |
| `src/paths.rs` | Rutas de datos (almacenamiento privado en Android). |
| `src/selftest.rs` | Pruebas en vivo del lector (`--selftest`, `--dump`). |
| `assets/icono.py` | Genera el icono de la app y los mipmaps. |
| `capturas/` | Capturas para el README y la web. |

Hecho con Rust y [egui/eframe](https://github.com/emilk/egui), [ureq](https://github.com/algesten/ureq),
`flate2`, `brotli-decompressor`, `url`, `serde`, `anyhow`, `jni`, `android-activity`
y `ndk-context`.

## Licencia

MIT — consulta [LICENSE](LICENSE).

© 2026 L3IB0R
