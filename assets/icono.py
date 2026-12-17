#!/usr/bin/env python3
"""Genera los iconos del lanzador de Quedado (mipmap-*).

Una «Q» verde menta sobre fondo oscuro: sobria, legible y sin imágenes.
Uso: python3 assets/icono.py
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

RAIZ = Path(__file__).resolve().parent.parent
TAM = 512
MINT = (110, 231, 168)
FONDO_ARRIBA = (24, 38, 33)
FONDO_ABAJO = (11, 15, 14)

DENSIDADES = {
    "mdpi": 48,
    "hdpi": 72,
    "xhdpi": 96,
    "xxhdpi": 144,
    "xxxhdpi": 192,
}


def fuente(tam):
    for ruta in (
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    ):
        try:
            return ImageFont.truetype(ruta, tam)
        except OSError:
            continue
    return ImageFont.load_default()


def fondo():
    """Cuadrado con degradado vertical suave."""
    img = Image.new("RGB", (TAM, TAM), FONDO_ABAJO)
    px = img.load()
    for y in range(TAM):
        t = y / (TAM - 1)
        r = int(FONDO_ARRIBA[0] * (1 - t) + FONDO_ABAJO[0] * t)
        g = int(FONDO_ARRIBA[1] * (1 - t) + FONDO_ABAJO[1] * t)
        b = int(FONDO_ARRIBA[2] * (1 - t) + FONDO_ABAJO[2] * t)
        for x in range(TAM):
            px[x, y] = (r, g, b)
    return img


def icono():
    img = fondo().convert("RGBA")
    d = ImageDraw.Draw(img)
    # Aro tenue
    d.ellipse((54, 54, TAM - 54, TAM - 54), outline=(40, 66, 56), width=10)

    f = fuente(330)
    texto = "Q"
    caja = d.textbbox((0, 0), texto, font=f)
    w = caja[2] - caja[0]
    h = caja[3] - caja[1]
    x = (TAM - w) // 2 - caja[0]
    y = (TAM - h) // 2 - caja[1] - 10
    # Sombra suave
    d.text((x + 6, y + 8), texto, font=f, fill=(0, 0, 0, 90))
    d.text((x, y), texto, font=f, fill=MINT + (255,))

    # Cola de la Q: una rayita que sale del aro hacia abajo a la derecha
    d.line((372, 372, 432, 432), fill=MINT + (255,), width=26)

    # Máscara de esquinas redondeadas (para lanzadores antiguos)
    mascara = Image.new("L", (TAM, TAM), 0)
    md = ImageDraw.Draw(mascara)
    md.rounded_rectangle((0, 0, TAM - 1, TAM - 1), radius=96, fill=255)
    salida = Image.new("RGBA", (TAM, TAM), (0, 0, 0, 0))
    salida.paste(img, (0, 0), mascara)
    return salida


def main():
    grande = icono()
    for nombre, tam in DENSIDADES.items():
        carpeta = RAIZ / "res" / f"mipmap-{nombre}"
        carpeta.mkdir(parents=True, exist_ok=True)
        grande.resize((tam, tam), Image.LANCZOS).save(carpeta / "ic_launcher.png")
        print(f"res/mipmap-{nombre}/ic_launcher.png ({tam}×{tam})")
    # Vista previa grande para el README
    (RAIZ / "assets").mkdir(exist_ok=True)
    grande.save(RAIZ / "assets" / "icono.png")


if __name__ == "__main__":
    main()
