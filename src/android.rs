//! Puente con Android vía JNI: recibir enlaces compartidos, abrir enlaces
//! en el navegador del sistema, compartir y copiar al portapapeles.
//!
//! Todo se hace desde el contexto de la actividad que `android-activity`
//! publica en `ndk-context`, así que no hace falta tocar Java.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use anyhow::{Result, anyhow, bail};
use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

/// La actividad de Android. Ojo: `ndk_context` guarda la *Application*,
/// no la actividad, así que la copiamos de `AndroidApp::activity_as_ptr()`
/// al arrancar (ver `lib.rs`). Es una referencia global de Java válida
/// mientras viva la app.
static ACTIVIDAD: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Guarda la actividad para el resto de llamadas JNI.
pub fn guardar_actividad(ptr: *mut c_void) {
    ACTIVIDAD.store(ptr, Ordering::Release);
}

/// Ejecuta `f` con un `JNIEnv` adjunto al hilo actual y la actividad.
fn con_actividad<T, F>(f: F) -> Result<T>
where
    F: FnOnce(&mut JNIEnv, &JObject) -> Result<T>,
{
    let ctx = ndk_context::android_context();
    // SAFETY: ndk-context guarda la JavaVM que android-activity registró
    // al arrancar; sigue viva mientras viva la app.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }
        .map_err(|e| anyhow!("no pude tomar la JavaVM: {e}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| anyhow!("JNI: no pude adjuntar el hilo: {e}"))?;
    let ptr = ACTIVIDAD.load(Ordering::Acquire);
    if ptr.is_null() {
        bail!("sin actividad de Android");
    }
    // SAFETY: es el jobject global que android-activity nos dio y no lo
    // liberamos (JObject no suelta referencias globales al dropearse).
    let actividad = unsafe { JObject::from_raw(ptr.cast()) };
    f(&mut env, &actividad)
}

fn jstring_a_texto(env: &mut JNIEnv, valor: JObject) -> Result<String> {
    let j: JString = valor.into();
    Ok(String::from(env.get_string(&j)?))
}

/// Lee el intent con el que se abrió la app: un enlace compartido desde
/// otra aplicación (`ACTION_SEND`) o una URL (`ACTION_VIEW`).
pub fn enlace_compartido() -> Option<String> {
    con_actividad(|env, actividad| {
        let intent = env
            .call_method(actividad, "getIntent", "()Landroid/content/Intent;", &[])?
            .l()?;
        if intent.is_null() {
            return Ok(None);
        }
        let accion_j = env
            .call_method(&intent, "getAction", "()Ljava/lang/String;", &[])?
            .l()?;
        if accion_j.is_null() {
            return Ok(None);
        }
        let accion = jstring_a_texto(env, accion_j)?;
        let texto = if accion == "android.intent.action.SEND" {
            let clave = env
                .get_static_field("android/content/Intent", "EXTRA_TEXT", "Ljava/lang/String;")?
                .l()?;
            let valor = env
                .call_method(
                    &intent,
                    "getStringExtra",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(&clave)],
                )?
                .l()?;
            if valor.is_null() {
                None
            } else {
                Some(jstring_a_texto(env, valor)?)
            }
        } else if accion == "android.intent.action.VIEW" {
            let valor = env
                .call_method(&intent, "getDataString", "()Ljava/lang/String;", &[])?
                .l()?;
            if valor.is_null() {
                None
            } else {
                Some(jstring_a_texto(env, valor)?)
            }
        } else {
            None
        };
        Ok(texto)
    })
    .map_err(|e| eprintln!("[quedado] no pude leer el intent: {e:#}"))
    .ok()
    .flatten()
}

/// Abre una URL en el navegador que el teléfono use por defecto.
pub fn abrir_enlace(url: &str) -> Result<()> {
    let url = url.to_string();
    con_actividad(move |env, actividad| {
        let accion = env.new_string("android.intent.action.VIEW")?;
        let url_j = env.new_string(&url)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&url_j)],
            )?
            .l()?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&accion), JValue::Object(&uri)],
        )?;
        // FLAG_ACTIVITY_NEW_TASK
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000)],
        )?;
        env.call_method(
            actividad,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        if env.exception_check()? {
            env.exception_clear()?;
            bail!("el teléfono no tiene un navegador para abrir ese enlace");
        }
        Ok(())
    })
}

/// Abre el menú «Compartir con…» de Android con un texto.
pub fn compartir(texto: &str) -> Result<()> {
    let texto = texto.to_string();
    con_actividad(move |env, actividad| {
        let accion = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&accion)],
        )?;
        let tipo = env.new_string("text/plain")?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&tipo)],
        )?;
        let clave = env.new_string("android.intent.extra.TEXT")?;
        let valor = env.new_string(&texto)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&clave), JValue::Object(&valor)],
        )?;
        let titulo = env.new_string("Compartir con…")?;
        let selector = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&intent), JValue::Object(&titulo)],
            )?
            .l()?;
        env.call_method(
            actividad,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&selector)],
        )?;
        if env.exception_check()? {
            env.exception_clear()?;
            bail!("no pude abrir el menú de compartir");
        }
        Ok(())
    })
}

/// Copia un texto al portapapeles del teléfono.
pub fn copiar(texto: &str) -> Result<()> {
    let texto = texto.to_string();
    con_actividad(move |env, actividad| {
        let servicio = env.new_string("clipboard")?;
        let gestor = env
            .call_method(
                actividad,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&servicio)],
            )?
            .l()?;
        if gestor.is_null() {
            bail!("sin portapapeles");
        }
        let etiqueta = env.new_string("Quedado")?;
        let valor = env.new_string(&texto)?;
        let clip = env
            .call_static_method(
                "android/content/ClipData",
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JValue::Object(&etiqueta), JValue::Object(&valor)],
            )?
            .l()?;
        env.call_method(
            &gestor,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip)],
        )?;
        if env.exception_check()? {
            env.exception_clear()?;
            bail!("no pude copiar al portapapeles");
        }
        Ok(())
    })
}
